//! Apply explicit UI edits to the current account's latest project under the
//! store lock. Formation and recognition threshold mutations have separate APIs.

use super::*;
use crate::runner::ApRecoveryItem;
use serde::{Deserialize, Deserializer};

// Missing fields use the outer Option's default. An explicit null is an edit
// (unlimited, clear, or inherit), not an omitted field.
fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

fn assign<T>(target: &mut T, edit: Option<T>) {
    if let Some(value) = edit {
        *target = value;
    }
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct RunSettingsPatch {
    repeat_mode: Option<ProjectRepeatMode>,
    #[serde(deserialize_with = "present")]
    repeat_count: Option<Option<u32>>,
    ap_recovery_items: Option<Vec<ApRecoveryItem>>,
    ap_recovery_order: Option<crate::runner::ApRecoveryOrder>,
    ap_recovery_limits: HashMap<ApRecoveryItem, Option<u32>>,
}

impl RunSettingsPatch {
    pub(crate) fn apply_to(self, project: &mut Project) {
        if let Some(mode) = self.repeat_mode {
            project.repeat_mode = Some(mode);
        }
        assign(&mut project.repeat_count, self.repeat_count);
        assign(&mut project.ap_recovery_order, self.ap_recovery_order);
        if let Some(mut items) = self.ap_recovery_items {
            let mut selected = std::collections::HashSet::new();
            items.retain(|item| selected.insert(*item));
            project.ap_recovery_items = items;
        }
        let limits = &mut project.ap_recovery_limits;
        for (item, limit) in self.ap_recovery_limits {
            let field = match item {
                ApRecoveryItem::Gold => &mut limits.gold,
                ApRecoveryItem::Silver => &mut limits.silver,
                ApRecoveryItem::Bronze => &mut limits.bronze,
                ApRecoveryItem::Copper => &mut limits.copper,
                ApRecoveryItem::Rainbow => &mut limits.rainbow,
            };
            *field = limit;
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
struct RecognitionPatch {
    #[serde(deserialize_with = "present")]
    verify_skill_activation: Option<Option<bool>>,
    support_class_filter_mode: Option<SupportClassFilterMode>,
    #[serde(deserialize_with = "present")]
    max_support_scrolls: Option<Option<u32>>,
    enable_extra_class_filter: Option<bool>,
    stop_on_five_star_ce_drop: Option<bool>,
    five_star_ce_drop_target_count: Option<u32>,
}

impl RecognitionPatch {
    fn apply_to(self, project: &mut Project) {
        let mut settings = project.recognition_settings.unwrap_or_default();
        assign(
            &mut settings.verify_skill_activation,
            self.verify_skill_activation,
        );
        if let Some(mode) = self.support_class_filter_mode {
            settings.support_class_filter_mode = Some(mode);
        }
        assign(&mut settings.max_support_scrolls, self.max_support_scrolls);
        if let Some(enabled) = self.enable_extra_class_filter {
            settings.enable_extra_class_filter = Some(enabled);
        }
        if let Some(enabled) = self.stop_on_five_star_ce_drop {
            settings.stop_on_five_star_ce_drop = Some(enabled);
        }
        if let Some(count) = self.five_star_ce_drop_target_count {
            settings.five_star_ce_drop_target_count = Some(count);
        }
        project.recognition_settings =
            (settings != ProjectRecognitionSettings::default()).then_some(settings);
    }
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ProjectPatch {
    #[serde(flatten)]
    run: RunSettingsPatch,
    name: Option<String>,
    #[serde(deserialize_with = "present")]
    mystic_code_id: Option<Option<u32>>,
    grand_servants: Option<Vec<GrandServantConfig>>,
    disable_auto_skill_target_recognition: Option<bool>,
    prefer_higher_critical_chance: Option<bool>,
    recognition_settings: Option<RecognitionPatch>,
    support_grand_mode: Option<bool>,
    support_grand_craft_essence_ids: Option<[Option<u32>; 3]>,
    support_grand_craft_essence_id_lists: Option<[Vec<u32>; 3]>,
    support_grand_craft_essence_mlb_required: Option<[bool; 3]>,
    support_grand_bond_ce_mode: Option<SupportGrandBondCeMode>,
    #[serde(deserialize_with = "present")]
    support_servant_level_min: Option<Option<u32>>,
    #[serde(deserialize_with = "present")]
    support_noble_phantasm_level_min: Option<Option<u32>>,
    #[serde(deserialize_with = "present")]
    support_star_map_score_min: Option<Option<u32>>,
    #[serde(deserialize_with = "present")]
    support_grand_star_map_score_min: Option<Option<u32>>,
    support_skill_level_mins: Option<[Option<u32>; 3]>,
    support_append_skill_level_mins: Option<[Option<u32>; 5]>,
}

impl ProjectPatch {
    fn apply_to(self, project: &mut Project) {
        self.run.apply_to(project);
        assign(&mut project.name, self.name);
        assign(&mut project.mystic_code_id, self.mystic_code_id);
        assign(&mut project.grand_servants, self.grand_servants);
        assign(
            &mut project.disable_auto_skill_target_recognition,
            self.disable_auto_skill_target_recognition,
        );
        assign(
            &mut project.prefer_higher_critical_chance,
            self.prefer_higher_critical_chance,
        );
        if let Some(settings) = self.recognition_settings {
            settings.apply_to(project);
        }
        assign(&mut project.support_grand_mode, self.support_grand_mode);
        assign(
            &mut project.support_grand_craft_essence_ids,
            self.support_grand_craft_essence_ids,
        );
        assign(
            &mut project.support_grand_craft_essence_id_lists,
            self.support_grand_craft_essence_id_lists,
        );
        assign(
            &mut project.support_grand_craft_essence_mlb_required,
            self.support_grand_craft_essence_mlb_required,
        );
        assign(
            &mut project.support_grand_bond_ce_mode,
            self.support_grand_bond_ce_mode,
        );
        assign(
            &mut project.support_servant_level_min,
            self.support_servant_level_min,
        );
        assign(
            &mut project.support_noble_phantasm_level_min,
            self.support_noble_phantasm_level_min,
        );
        assign(
            &mut project.support_star_map_score_min,
            self.support_star_map_score_min,
        );
        assign(
            &mut project.support_grand_star_map_score_min,
            self.support_grand_star_map_score_min,
        );
        assign(
            &mut project.support_skill_level_mins,
            self.support_skill_level_mins,
        );
        assign(
            &mut project.support_append_skill_level_mins,
            self.support_append_skill_level_mins,
        );
    }
}

fn save_patch(
    path: &Path,
    project_id: &str,
    patch: ProjectPatch,
    check_bond: impl FnOnce(&mut Project) -> Result<(), String>,
) -> Result<Project, String> {
    let mut projects = read_projects_from_path(path)?;
    let project = projects
        .iter_mut()
        .find(|project| project.id == project_id)
        .ok_or_else(|| format!("project not found: {project_id}"))?;
    let old_bond = project.support_grand_craft_essence_ids[1];
    patch.apply_to(project);
    let mut saved = normalize_project(project.clone());
    if saved.support_grand_craft_essence_ids[1] != old_bond {
        check_bond(&mut saved)?;
    }
    *project = saved.clone();
    write_projects_to_path(path, &projects)?;
    Ok(saved)
}

#[tauri::command]
pub(crate) fn patch_project(
    app: crate::ProfileApp,
    project_id: String,
    patch: ProjectPatch,
) -> Result<Project, String> {
    let _guard = app.state::<ProjectStoreLock>().inner().lock()?;
    save_patch(&projects_file_path(&app), &project_id, patch, |project| {
        check_grand_bond_selection(&app, project)
    })
}

#[cfg(test)]
mod tests;
