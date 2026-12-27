//! Slot edits are based on the latest saved lineup, independent of the visible catalog.

mod relocate;

use super::*;
use crate::storage::stage_bytes;
use tempfile::NamedTempFile;

// This is an input rejection before any write, not a persistence error.
// The frontend may still share the unchanged, saved formation.
const DUPLICATE_OWNED_SERVANT: &str = "duplicateOwnedServant";
const INVALID_CE_SWAP: &str = "礼装位置已变化，请重新拖动";

#[derive(serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CraftEssenceEndpoint {
    slot_id: String,
    position: CraftEssencePosition,
}

// The second Grand position is always the servant's own bond CE.
#[derive(serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
enum CraftEssencePosition {
    First,
    Third,
}

#[derive(serde::Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum FormationChange {
    Reorder {
        slot_ids: Vec<String>,
    },
    SetEmptyGrandMode {
        slot_id: String,
        mode: EmptyGrandMode,
    },
    SetServant {
        slot_id: String,
        servant_id: u32,
        servant_variant_key: Option<String>,
    },
    SetCraftEssences {
        slot_id: String,
        craft_essence_ids: Vec<u32>,
    },
    SwapCraftEssences {
        from: CraftEssenceEndpoint,
        to: CraftEssenceEndpoint,
    },
    SetMlbRequired {
        slot_id: String,
        required: bool,
    },
    /// Carries the servant the user saw, because this setting spends items.
    SetBondLimitTarget {
        slot_id: String,
        servant_id: u32,
        target: Option<u32>,
    },
    // The existing delete command keeps its response shape.
    #[serde(skip)]
    ClearServant {
        slot_id: String,
    },
}

#[tauri::command]
pub(crate) async fn mutate_formation(
    app: crate::ProfileApp,
    project_id: String,
    change: FormationChange,
) -> Result<Project, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let store = app.state::<ProjectStoreLock>();
        let _guard = store.lock()?;
        mutate_formation_at(
            &profile_data_dir(&app),
            &project_id,
            change,
            |project| check_grand_bond_selection(&app, project),
            publish,
        )
    })
    .await
    .map_err(|error| error.to_string())?
}

fn slot_mut<'a>(project: &'a mut Project, id: &str) -> Result<&'a mut ProjectSlot, String> {
    project
        .slots
        .iter_mut()
        .find(|slot| slot.id == id)
        .ok_or_else(|| format!("未找到编队位置：{id}"))
}

impl CraftEssencePosition {
    fn read_owned(&self, slot: &ProjectSlot) -> Result<(Option<u32>, Option<bool>), String> {
        match self {
            Self::First if slot.servant_id.is_some() || slot.craft_essence_id.is_some() => {
                Ok((slot.craft_essence_id, slot.owned_craft_essence_mlb))
            }
            Self::Third if slot.owned_grand_mode => Ok((
                slot.owned_grand_craft_essence_id,
                slot.owned_grand_craft_essence_mlb,
            )),
            _ => Err(INVALID_CE_SWAP.into()),
        }
    }

    fn write_owned(&self, slot: &mut ProjectSlot, (id, mlb): (Option<u32>, Option<bool>)) {
        match self {
            Self::First => {
                slot.craft_essence_id = id;
                slot.craft_essence_ids = id.into_iter().collect();
                slot.craft_essence_multi_select = false;
                slot.owned_craft_essence_mlb = mlb;
            }
            Self::Third => {
                slot.owned_grand_craft_essence_id = id;
                slot.owned_grand_craft_essence_mlb = mlb;
            }
        }
    }
}

fn swap_craft_essences(
    project: &mut Project,
    from: CraftEssenceEndpoint,
    to: CraftEssenceEndpoint,
) -> Result<(), String> {
    if from == to {
        return Err(INVALID_CE_SWAP.into());
    }
    let index = |id: &str| {
        project
            .slots
            .iter()
            .position(|slot| slot.id == id)
            .ok_or(INVALID_CE_SWAP)
    };
    let a = index(&from.slot_id)?;
    let b = index(&to.slot_id)?;
    match (
        project.slots[a].kind.as_str(),
        project.slots[b].kind.as_str(),
    ) {
        ("servant", "servant") => {
            // Both positions can belong to the same member.
            let source = from.position.read_owned(&project.slots[a])?;
            let target = to.position.read_owned(&project.slots[b])?;
            from.position.write_owned(&mut project.slots[a], target);
            to.position.write_owned(&mut project.slots[b], source);
        }
        ("support", "support") if a == b && project.support_grand_mode => {
            project.support_grand_craft_essence_id_lists.swap(0, 2);
            project.support_grand_craft_essence_ids.swap(0, 2);
            project.support_grand_craft_essence_mlb_required.swap(0, 2);
        }
        _ => return Err(INVALID_CE_SWAP.into()),
    }
    Ok(())
}

fn apply_change(
    previous: &Project,
    change: FormationChange,
    check_bond: impl FnOnce(&mut Project) -> Result<(), String>,
) -> Result<Project, String> {
    let mut next = previous.clone();
    match change {
        FormationChange::Reorder { slot_ids } => {
            let mut remaining = previous
                .slots
                .iter()
                .map(|slot| (slot.id.as_str(), slot))
                .collect::<HashMap<_, _>>();
            // A reorder can only permute existing instances. A missing or
            // duplicate ID would otherwise remove a member and its equipment.
            let error = "编队位置已变化，请重新排列";
            if slot_ids.len() != previous.slots.len() {
                return Err(error.into());
            }
            for (slot, id) in next.slots.iter_mut().zip(slot_ids) {
                *slot = remaining.remove(id.as_str()).ok_or(error)?.clone();
            }
        }
        FormationChange::SetEmptyGrandMode { slot_id, mode } => {
            let slot = slot_mut(&mut next, &slot_id)?;
            if slot.kind != "servant" || slot.servant_id.is_some() {
                return Err("位置已变化，请重新选择自有空槽".into());
            }
            slot.empty_grand_mode = mode;
        }
        FormationChange::SetServant {
            slot_id,
            servant_id,
            servant_variant_key,
        } => {
            let slot = slot_mut(&mut next, &slot_id)?;
            if slot.kind == "support" {
                next.support_servant_id = Some(servant_id);
                next.support_servant_variant_key = servant_variant_key;
                if previous.support_servant_id != Some(servant_id)
                    && next.support_grand_craft_essence_ids[1].is_some()
                {
                    check_bond(&mut next)?;
                }
            } else {
                // A second picker can open while the first edit is in flight.
                // Recheck the latest owned slots under the project store lock.
                if slot.servant_id != Some(servant_id)
                    && previous.slots.iter().any(|other| {
                        other.kind == "servant"
                            && other.id != slot_id
                            && other.servant_id == Some(servant_id)
                    })
                {
                    return Err(DUPLICATE_OWNED_SERVANT.into());
                }
                slot.servant_id = Some(servant_id);
                slot.servant_variant_key = servant_variant_key;
            }
        }
        FormationChange::ClearServant { slot_id } => {
            clear_project_slot_servant(&mut next, &slot_id)?
        }
        FormationChange::SetCraftEssences {
            slot_id,
            craft_essence_ids,
        } => {
            let slot = slot_mut(&mut next, &slot_id)?;
            slot.craft_essence_id = craft_essence_ids.first().copied();
            slot.craft_essence_multi_select = slot.kind == "support" && craft_essence_ids.len() > 1;
            slot.craft_essence_ids = craft_essence_ids;
        }
        FormationChange::SwapCraftEssences { from, to } => {
            // The saved project is already normalized. Restoring equipment by
            // member below would undo the exchange and lose the assigned tiers.
            swap_craft_essences(&mut next, from, to)?;
            return Ok(next);
        }
        FormationChange::SetMlbRequired { slot_id, required } => {
            slot_mut(&mut next, &slot_id)?.craft_essence_mlb_required = required;
        }
        FormationChange::SetBondLimitTarget {
            slot_id,
            servant_id,
            target,
        } => {
            let slot = slot_mut(&mut next, &slot_id)?;
            if slot.kind != "servant" || slot.servant_id != Some(servant_id) {
                return Err("从者已更换，请重新设置梦火".into());
            }
            if target.is_some_and(|target| !BOND_LIMIT_TARGETS.contains(&target)) {
                return Err("梦火目标等级必须在 11 到 15 之间".into());
            }
            slot.bond_limit_target = target;
        }
    }
    Ok(update_preserving_slot_equipment(previous, next))
}

fn publish(path: &Path, file: NamedTempFile) -> Result<(), String> {
    file.persist(path)
        .map(|_| ())
        .map_err(|error| format!("保存编队失败（{}）：{}", path.display(), error.error))
}

fn mutate_formation_at(
    root: &Path,
    project_id: &str,
    change: FormationChange,
    check_bond: impl FnOnce(&mut Project) -> Result<(), String>,
    publish_file: impl Fn(&Path, NamedTempFile) -> Result<(), String>,
) -> Result<Project, String> {
    let path = root.join("projects.json");
    let mut projects = read_projects_from_path(&path)?;
    let project = projects
        .iter_mut()
        .find(|p| p.id == project_id)
        .ok_or("未找到编队项目")?;
    let next = apply_change(project, change, check_bond)?;
    let lineup_changed = project.support_servant_id != next.support_servant_id
        || project
            .slots
            .iter()
            .zip(&next.slots)
            .any(|(old, new)| old.id != new.id || old.servant_id != new.servant_id);
    let mut files = if lineup_changed {
        related_scenes(root, project, &next)?
    } else {
        Vec::new()
    };
    *project = next.clone();
    files.push((
        path,
        serde_json::to_vec_pretty(&projects).map_err(|err| err.to_string())?,
    ));
    commit(files, publish_file)?;
    Ok(next)
}

type Replacement = (PathBuf, Vec<u8>);

fn related_scenes(
    root: &Path,
    previous: &Project,
    next: &Project,
) -> Result<Vec<Replacement>, String> {
    let mut files = Vec::new();
    // Reading a snapshot avoids moving turns.json before the transaction.
    // The usual load path can migrate it on the next successful open.
    let (normal, legacy) = config_transfer::read_battle_scenes_snapshot(root, &next.id)?;
    if !normal.is_empty() {
        let mut scenes = relocate::scenes(&normal, previous, next)?;
        relocate::refresh_priorities(&mut scenes, next);
        let path = legacy.unwrap_or_else(|| project_battle_scenes_path_in_root(root, &next.id));
        add_changed(&mut files, path, &normal, &scenes)?;
    }
    let advanced = load_advanced_battle_scenes_from_root(root, &next.id)?;
    if !advanced.is_empty() {
        let scenes = relocate::scenes(&advanced, previous, next)?;
        let path = project_advanced_battle_scenes_path_in_root(root, &next.id);
        add_changed(&mut files, path, &advanced, &scenes)?;
    }
    Ok(files)
}

fn add_changed<T: serde::Serialize>(
    files: &mut Vec<Replacement>,
    path: PathBuf,
    old: &[T],
    new: &[T],
) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(new).map_err(|error| error.to_string())?;
    if bytes != serde_json::to_vec_pretty(old).map_err(|error| error.to_string())? {
        files.push((path, bytes));
    }
    Ok(())
}

fn commit(
    files: Vec<Replacement>,
    publish_file: impl Fn(&Path, NamedTempFile) -> Result<(), String>,
) -> Result<(), String> {
    // All these files already exist. Back up exact bytes before replacing any
    // scene, so a failed publication doesn't require more disk space to undo.
    // The project list is always last and never needs to be restored.
    let mut staged = Vec::new();
    let scene_count = files.len() - 1;
    for (index, (path, data)) in files.into_iter().enumerate() {
        let original = if index < scene_count {
            let bytes = fs::read(&path).map_err(|error| format!("读取原指令失败：{error}"))?;
            Some(stage_bytes(&path, &bytes, "原指令")?)
        } else {
            None
        };
        let file = stage_bytes(&path, &data, "编队配置")?;
        staged.push((path, file, original));
    }
    let mut published = Vec::<(PathBuf, NamedTempFile)>::new();
    for (path, file, original) in staged {
        if let Err(mut error) = publish_file(&path, file) {
            for (target, backup) in published.into_iter().rev() {
                if let Err(restore) = publish(&target, backup) {
                    error.push_str(&format!("；恢复原指令失败：{restore}"));
                }
            }
            return Err(error);
        }
        if let Some(backup) = original {
            published.push((path, backup));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
