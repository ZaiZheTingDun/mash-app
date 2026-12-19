//! Servant-skill catalog commands.
//!
//! This module owns skill-form resolution, targeting metadata, selection
//! options, and the associated asset lookups.

use super::data::{catalog_json, ServerCatalogCache};
use crate::commands::runtime::resolve_servant_assets_dir;
use crate::paths::app_assets_dir;
use crate::server::Server;
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

mod selection;
use selection::skill_selection_entry;
pub(crate) use selection::SkillSelectionEntry;
#[cfg(test)]
pub(crate) use selection::SkillSelectionOption;

fn variants_raw_data(server: Server) -> Result<Arc<HashMap<u32, Vec<serde_json::Value>>>, String> {
    static VARIANTS: ServerCatalogCache<HashMap<u32, Vec<serde_json::Value>>> =
        ServerCatalogCache::new();
    VARIANTS.for_server(server).get_or_try_init(|| {
        let name = match server {
            Server::Jp => "servants_variants.json",
            Server::Cn => "servants_variants_cn.json",
            Server::Tw => "servants_variants_tw.json",
        };
        let raw: Vec<serde_json::Value> = catalog_json(name)?;
        Ok(raw
            .into_iter()
            .filter_map(|entry| {
                let id = entry.get("id")?.as_u64()? as u32;
                let variants = entry.get("variants")?.as_array()?.clone();
                Some((id, variants))
            })
            .collect())
    })
}

#[derive(serde::Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SkillIconEntry {
    pub(crate) path: Option<String>,
    pub(crate) name: String,
}

#[derive(serde::Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SkillTargetingEntry {
    pub(crate) servant_collection_no: u32,
    pub(crate) skill_id: u32,
    pub(crate) skill_num: u32,
    pub(crate) func_target_types: Vec<String>,
    pub(crate) targeting_mode: SkillTargetingMode,
}

#[derive(serde::Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) enum SkillTargetingMode {
    NeedsTarget,
    NoTarget,
    Mixed,
    Unknown,
}

struct ServantSkillMaps {
    icon_map: HashMap<u32, String>,
    name_map: HashMap<u32, String>,
    targeting_map: HashMap<u32, SkillTargetingInfo>,
    selection_map: HashMap<u32, SkillSelectionEntry>,
}

#[derive(Clone)]
struct SkillTargetingInfo {
    func_target_types: Vec<String>,
    needs_target: bool,
}

fn skill_targeting_info(skill: &serde_json::Value) -> SkillTargetingInfo {
    let mut values = skill
        .get("functions")
        .and_then(|v| v.as_array())
        .map(|functions| {
            functions
                .iter()
                .filter_map(|func| func.get("funcTargetType").and_then(|v| v.as_str()))
                .filter(|value| matches!(*value, "ptOne" | "ptOneOther"))
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    values.sort();
    values.dedup();

    let needs_target = match skill.get("targetingMode").and_then(|value| value.as_str()) {
        Some("singleAlly" | "singleAllyExceptSelf" | "singleAllyIncludingSelf" | "mixed") => true,
        Some("Other") => false,
        _ => {
            // Older assets may omit targetingMode. Branch skills can require
            // selecting an ally even when their top-level functions are empty.
            let mut self_target = false;
            let mut other_target = false;
            if let Some(branches) = skill
                .pointer("/script/condBranchSkillInfo")
                .and_then(|value| value.as_array())
            {
                for branch in branches {
                    if branch.get("condType").and_then(|value| value.as_str())
                        != Some("isSelfTarget")
                    {
                        continue;
                    }
                    if let Some(conditions) = branch.get("condValue").and_then(|v| v.as_array()) {
                        self_target |= conditions.iter().any(|value| value.as_u64() == Some(1));
                        other_target |= conditions.iter().any(|value| value.as_u64() == Some(0));
                    }
                }
            }
            !values.is_empty() || (self_target && other_target)
        }
    };

    SkillTargetingInfo {
        func_target_types: values,
        needs_target,
    }
}

fn parse_servant_skill_maps(
    primary: &serde_json::Value,
    localized: Option<&serde_json::Value>,
) -> ServantSkillMaps {
    let skills = primary.get("skills").and_then(|v| v.as_array());

    let icon_map: HashMap<u32, String> = skills
        .map(|skills| {
            skills
                .iter()
                .filter_map(|skill| {
                    let id = skill.get("id")?.as_u64()? as u32;
                    let icon_url = skill.get("icon")?.as_str()?;
                    let filename = icon_url.split('/').next_back()?.to_string();
                    Some((id, filename))
                })
                .collect()
        })
        .unwrap_or_default();

    let mut name_map: HashMap<u32, String> = skills
        .map(|skills| {
            skills
                .iter()
                .filter_map(|skill| {
                    let id = skill.get("id")?.as_u64()? as u32;
                    let name = skill.get("name")?.as_str()?.to_string();
                    Some((id, name))
                })
                .collect()
        })
        .unwrap_or_default();

    let targeting_map: HashMap<u32, SkillTargetingInfo> = skills
        .map(|skills| {
            skills
                .iter()
                .filter_map(|skill| {
                    let id = skill.get("id")?.as_u64()? as u32;
                    Some((id, skill_targeting_info(skill)))
                })
                .collect()
        })
        .unwrap_or_default();

    let mut selection_map: HashMap<u32, SkillSelectionEntry> = skills
        .map(|skills| {
            skills
                .iter()
                .filter_map(|skill| {
                    let id = skill.get("id")?.as_u64()? as u32;
                    skill_selection_entry(0, id, 0, skill).map(|entry| (id, entry))
                })
                .collect()
        })
        .unwrap_or_default();

    // Translations may supply labels, never a different server's skill forms or dialogs.
    if let Some(translations) = localized.and_then(|doc| doc.get("skills")?.as_array()) {
        for skill in translations {
            let Some(id) = skill.get("id").and_then(|v| v.as_u64()).map(|n| n as u32) else {
                continue;
            };
            if let (Some(name), Some(label)) = (
                name_map.get_mut(&id),
                skill.get("name").and_then(|v| v.as_str()),
            ) {
                *name = label.to_string();
            }
            let Some(entry) = selection_map.get_mut(&id) else {
                continue;
            };
            let Some(translation) = skill_selection_entry(0, id, 0, skill) else {
                continue;
            };
            if entry.selection_type == translation.selection_type
                && entry.options.len() == translation.options.len()
            {
                entry.options = translation.options;
            }
        }
    }

    ServantSkillMaps {
        icon_map,
        name_map,
        targeting_map,
        selection_map,
    }
}

fn servant_variant<'a>(
    variants_by_id: &'a HashMap<u32, Vec<serde_json::Value>>,
    servant_id: u32,
    variant_key: &str,
) -> Option<&'a serde_json::Value> {
    let variant_index = variant_key
        .split(':')
        .nth(1)
        .and_then(|value| value.parse::<usize>().ok())
        .map(|value| value.saturating_sub(1))
        .unwrap_or(0);

    variants_by_id.get(&servant_id)?.get(variant_index)
}

fn variant_skill_ids(
    variants_by_id: &HashMap<u32, Vec<serde_json::Value>>,
    servant_id: u32,
    variant_key: &str,
) -> Option<[Option<u32>; 3]> {
    servant_variant(variants_by_id, servant_id, variant_key).map(|variant| {
        ["1", "2", "3"].map(|slot| {
            variant
                .get("skills")
                .and_then(|skills| skills.get(slot))
                .and_then(|entries| entries.as_array())
                .and_then(|entries| {
                    entries.iter().rev().find(|entry| {
                        entry.get("runtime").and_then(|value| value.as_bool()) != Some(true)
                    })
                })
                .and_then(|entry| entry.get("id"))
                .and_then(|id| id.as_u64())
                .map(|id| id as u32)
        })
    })
}

fn variant_skill_form_ids(
    variants_by_id: &HashMap<u32, Vec<serde_json::Value>>,
    servant_id: u32,
    variant_key: &str,
) -> Option<[Vec<u32>; 3]> {
    servant_variant(variants_by_id, servant_id, variant_key).map(|variant| {
        ["1", "2", "3"].map(|slot| {
            variant
                .get("skills")
                .and_then(|skills| skills.get(slot))
                .and_then(|entries| entries.as_array())
                .map(|entries| {
                    entries
                        .iter()
                        .filter_map(|entry| entry.get("id").and_then(|id| id.as_u64()))
                        .map(|id| id as u32)
                        .fold(Vec::new(), |mut ids, id| {
                            if !ids.contains(&id) {
                                ids.push(id);
                            }
                            ids
                        })
                })
                .unwrap_or_default()
        })
    })
}

fn skill_targeting_from_asset(
    skills_dir: &Path,
    skill_id: u32,
    server: Server,
) -> Option<SkillTargetingInfo> {
    let file = match server {
        Server::Jp => "skill.json",
        Server::Cn => "skill_cn.json",
        Server::Tw => "skill_tw.json",
    };
    let raw = fs::read_to_string(skills_dir.join(skill_id.to_string()).join(file)).ok()?;
    let skill: serde_json::Value = serde_json::from_str(&raw).ok()?;
    (skill.get("id").and_then(|id| id.as_u64()) == Some(skill_id as u64))
        .then(|| skill_targeting_info(&skill))
}

fn resolve_skill_targeting_entry(
    servant_id: u32,
    skill_num: u32,
    skill_ids: &[u32],
    maps: &ServantSkillMaps,
    skills_dir: &Path,
    server: Server,
) -> Option<SkillTargetingEntry> {
    let skill_id = *skill_ids.last()?;
    let mut func_target_types = Vec::new();
    let mut has_targeted_form = false;
    let mut has_untargeted_form = false;
    let mut has_unresolved_form = false;

    for skill_id in skill_ids {
        let targeting = maps
            .targeting_map
            .get(skill_id)
            .cloned()
            .or_else(|| skill_targeting_from_asset(skills_dir, *skill_id, server));
        let Some(targeting) = targeting else {
            has_unresolved_form = true;
            continue;
        };
        if targeting.needs_target {
            has_targeted_form = true;
        } else {
            has_untargeted_form = true;
        }
        func_target_types.extend(targeting.func_target_types);
    }
    func_target_types.sort();
    func_target_types.dedup();

    let targeting_mode = if has_unresolved_form {
        SkillTargetingMode::Unknown
    } else if has_targeted_form && has_untargeted_form {
        SkillTargetingMode::Mixed
    } else if has_targeted_form {
        SkillTargetingMode::NeedsTarget
    } else {
        SkillTargetingMode::NoTarget
    };

    Some(SkillTargetingEntry {
        servant_collection_no: servant_id,
        skill_id,
        skill_num,
        func_target_types,
        targeting_mode,
    })
}

fn servant_skill_maps(
    app: &crate::ProfileApp,
    servant_id: u32,
    server: Server,
) -> Option<Arc<ServantSkillMaps>> {
    static CACHE: ServerCatalogCache<Mutex<HashMap<u32, Arc<ServantSkillMaps>>>> =
        ServerCatalogCache::new();
    let cache = CACHE
        .for_server(server)
        .get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(cached) = cache.lock().ok()?.get(&servant_id) {
        return Some(Arc::clone(cached));
    }
    let dir = resolve_servant_assets_dir(app)?.join(servant_id.to_string());
    let maps = Arc::new(load_skill_maps(&dir, server)?);
    cache.lock().ok()?.insert(servant_id, Arc::clone(&maps));
    Some(maps)
}

fn load_skill_maps(dir: &Path, server: Server) -> Option<ServantSkillMaps> {
    // JP uses the Chinese UI translation when present. IDs, icons and targets
    // always come from the selected server's detail file.
    let (detail, translation) = match server {
        Server::Jp => ("servant.json", Some("servant-cn.json")),
        Server::Cn => ("servant-cn.json", None),
        Server::Tw => ("servant-tw.json", None),
    };
    let read = |file: &str| serde_json::from_slice(&fs::read(dir.join(file)).ok()?).ok();
    Some(parse_servant_skill_maps(
        &read(detail)?,
        translation.and_then(read).as_ref(),
    ))
}

/// Returns icon path and localized name for the three skill slots of a given servant variant.
/// Path is `None` when the local asset file is absent (UI falls back to text label).
/// Skill maps are scoped to the current resource generation, server and servant.
#[tauri::command]
pub(crate) fn get_skill_icon_paths(
    app: crate::ProfileApp,
    servant_id: u32,
    variant_key: String,
) -> Result<[SkillIconEntry; 3], String> {
    let empty = || {
        [
            SkillIconEntry {
                path: None,
                name: String::new(),
            },
            SkillIconEntry {
                path: None,
                name: String::new(),
            },
            SkillIconEntry {
                path: None,
                name: String::new(),
            },
        ]
    };

    let server = *app.state::<Mutex<Server>>().lock().unwrap();
    let Some(skill_ids) = variant_skill_ids(&*variants_raw_data(server)?, servant_id, &variant_key)
    else {
        return Ok(empty());
    };
    let Some(maps) = servant_skill_maps(&app, servant_id, server) else {
        return Ok(empty());
    };

    let icons_dir = app_assets_dir(&app)?.join("icons");
    Ok(skill_ids.map(|maybe_id| {
        let path = maybe_id
            .and_then(|id| maps.icon_map.get(&id))
            .map(|filename| icons_dir.join(filename.as_str()))
            .filter(|p| p.is_file())
            .map(|p| p.to_string_lossy().into_owned());
        let name = maybe_id
            .and_then(|id| maps.name_map.get(&id))
            .cloned()
            .unwrap_or_default();
        SkillIconEntry { path, name }
    }))
}

#[tauri::command]
pub(crate) fn get_servant_skill_targeting(
    app: crate::ProfileApp,
    servant_id: u32,
    variant_key: String,
) -> Result<Vec<SkillTargetingEntry>, String> {
    let server = *app.state::<Mutex<Server>>().lock().unwrap();
    let skill_ids = variant_skill_form_ids(&*variants_raw_data(server)?, servant_id, &variant_key)
        .ok_or_else(|| format!("未找到从者技能配置: {servant_id} ({variant_key})"))?;
    let maps = servant_skill_maps(&app, servant_id, server)
        .ok_or_else(|| format!("未找到从者资源: {servant_id}"))?;
    let skills_dir = resolve_servant_assets_dir(&app)
        .and_then(|servants_dir| {
            servants_dir
                .parent()
                .map(|assets_dir| assets_dir.join("skills"))
        })
        .map_or_else(|| app_assets_dir(&app).map(|path| path.join("skills")), Ok)?;

    Ok(skill_ids
        .iter()
        .enumerate()
        .filter_map(|(index, ids)| {
            resolve_skill_targeting_entry(
                servant_id,
                index as u32 + 1,
                ids,
                &maps,
                &skills_dir,
                server,
            )
        })
        .collect())
}

#[tauri::command]
pub(crate) fn get_servant_skill_selection(
    app: crate::ProfileApp,
    servant_id: u32,
    variant_key: String,
) -> Result<Vec<SkillSelectionEntry>, String> {
    let server = *app.state::<Mutex<Server>>().lock().unwrap();
    let skill_ids = variant_skill_ids(&*variants_raw_data(server)?, servant_id, &variant_key)
        .ok_or_else(|| format!("未找到从者技能配置: {servant_id} ({variant_key})"))?;
    let maps = servant_skill_maps(&app, servant_id, server)
        .ok_or_else(|| format!("未找到从者资源: {servant_id}"))?;

    Ok(skill_ids
        .into_iter()
        .enumerate()
        .filter_map(|(index, maybe_id)| {
            let skill_id = maybe_id?;
            let mut entry = maps.selection_map.get(&skill_id)?.clone();
            entry.servant_collection_no = servant_id;
            entry.skill_num = index as u32 + 1;
            Some(entry)
        })
        .collect())
}

#[cfg(test)]
mod tests;
