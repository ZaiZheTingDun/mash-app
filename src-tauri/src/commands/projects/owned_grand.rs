use super::*;

#[derive(serde::Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum OwnedGrandSlotChange {
    Mode { enabled: bool },
    BondCraftEssence { craft_essence_id: Option<u32> },
    GrandCraftEssence { craft_essence_id: Option<u32> },
}

#[tauri::command]
pub(crate) fn update_owned_grand_slot(
    app: crate::ProfileApp,
    project_id: String,
    slot_id: String,
    servant_id: u32,
    change: OwnedGrandSlotChange,
) -> Result<Project, String> {
    let store = app.state::<ProjectStoreLock>();
    let _guard = store.lock()?;
    let mut projects = read_projects(&app)?;
    let index = projects
        .iter()
        .position(|project| project.id == project_id)
        .ok_or("未找到编队项目")?;
    apply_owned_grand_slot_change(&mut projects[index], &slot_id, servant_id, change)?;
    write_projects(&app, &projects)?;
    Ok(projects[index].clone())
}

fn apply_owned_grand_slot_change(
    project: &mut Project,
    slot_id: &str,
    servant_id: u32,
    change: OwnedGrandSlotChange,
) -> Result<(), String> {
    let slot = project
        .slots
        .iter_mut()
        .find(|slot| {
            slot.id == slot_id && slot.kind == "servant" && slot.servant_id == Some(servant_id)
        })
        .ok_or("从者已更换，请重新打开编队设置")?;
    match change {
        OwnedGrandSlotChange::Mode { enabled } => slot.owned_grand_mode = enabled,
        OwnedGrandSlotChange::BondCraftEssence { craft_essence_id } => {
            slot.owned_grand_bond_craft_essence_id = craft_essence_id;
        }
        OwnedGrandSlotChange::GrandCraftEssence { craft_essence_id } => {
            if slot.owned_grand_craft_essence_id != craft_essence_id || craft_essence_id.is_none() {
                slot.owned_grand_craft_essence_mlb = None;
            }
            slot.owned_grand_craft_essence_id = craft_essence_id;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owned_grand_settings_follow_the_member_and_survive_switching_off() {
        let mut project = new_project("队伍".into(), false, GrandClass::Saber);
        project.slots[0].servant_id = Some(1);
        project.slots[0].craft_essence_id = Some(10);
        let slot_id = project.slots[0].id.clone();
        let stale = project.clone();
        for change in [
            OwnedGrandSlotChange::Mode { enabled: true },
            OwnedGrandSlotChange::BondCraftEssence {
                craft_essence_id: Some(20),
            },
            OwnedGrandSlotChange::GrandCraftEssence {
                craft_essence_id: Some(30),
            },
            OwnedGrandSlotChange::Mode { enabled: false },
        ] {
            apply_owned_grand_slot_change(&mut project, &slot_id, 1, change).unwrap();
        }
        project.slots[0].owned_grand_craft_essence_mlb = Some(true);
        let mut reordered = stale;
        reordered.slots.swap(0, 1);
        let mut project = update_preserving_slot_equipment(&project, reordered);
        let owned = &project.slots[1];
        assert_eq!(owned.id, slot_id);
        assert!(!owned.owned_grand_mode);
        assert_eq!(owned.craft_essence_id, Some(10));
        assert_eq!(owned.owned_grand_bond_craft_essence_id, Some(20));
        assert_eq!(owned.owned_grand_craft_essence_id, Some(30));
        assert_eq!(owned.owned_grand_craft_essence_mlb, Some(true));

        apply_owned_grand_slot_change(
            &mut project,
            &slot_id,
            1,
            OwnedGrandSlotChange::Mode { enabled: true },
        )
        .unwrap();
        let mut replacement = project.clone();
        replacement.slots[1].servant_id = Some(2);
        let mut replacement = update_preserving_slot_equipment(&project, replacement);
        let owned = &replacement.slots[1];
        assert!(!owned.owned_grand_mode);
        assert_eq!(owned.owned_grand_bond_craft_essence_id, None);
        assert_eq!(owned.owned_grand_craft_essence_id, None);
        assert_eq!(owned.craft_essence_id, Some(10));
        assert!(apply_owned_grand_slot_change(
            &mut replacement,
            &slot_id,
            1,
            OwnedGrandSlotChange::Mode { enabled: true }
        )
        .is_err());

        apply_owned_grand_slot_change(
            &mut project,
            &slot_id,
            1,
            OwnedGrandSlotChange::GrandCraftEssence {
                craft_essence_id: Some(31),
            },
        )
        .unwrap();
        assert_eq!(project.slots[1].owned_grand_craft_essence_mlb, None);

        clear_project_slot_servant(&mut project, &slot_id).unwrap();
        let owned = &project.slots[1];
        assert!(owned.servant_id.is_none());
        assert!(!owned.owned_grand_mode);
        assert_eq!(owned.owned_grand_bond_craft_essence_id, None);
        assert_eq!(owned.owned_grand_craft_essence_id, None);
    }
}
