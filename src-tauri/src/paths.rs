//! App data and resource path resolution.
//! All persisted user data must be rooted under Tauri's app_data_dir.

use crate::platform::copy_symlink;
use std::fs;
use std::path::{Path, PathBuf};
use tauri::Manager;

pub(crate) fn app_data_dir(app: &tauri::AppHandle) -> PathBuf {
    let dir = app
        .path()
        .app_data_dir()
        .expect("failed to resolve app data dir");
    fs::create_dir_all(&dir).ok();
    dir
}

pub(crate) fn profile_data_dir(app: &crate::ProfileApp) -> PathBuf {
    app.data_root().to_path_buf()
}

fn dir_has_data(path: &Path, ignored_entries: &[&str]) -> bool {
    let Ok(entries) = fs::read_dir(path) else {
        return false;
    };
    for entry in entries.flatten() {
        if ignored_entries.iter().any(|name| entry.file_name() == *name) {
            continue;
        }
        let entry_path = entry.path();
        let Ok(metadata) = fs::symlink_metadata(&entry_path) else {
            continue;
        };
        if metadata.is_file() || metadata.file_type().is_symlink() {
            return true;
        }
        if metadata.is_dir() && dir_has_data(&entry_path, &[]) {
            return true;
        }
    }
    false
}

pub(crate) fn legacy_app_data_candidates(current: &Path) -> Vec<PathBuf> {
    let Some(parent) = current.parent() else {
        return Vec::new();
    };
    ["com.mash.app", "mash"]
        .into_iter()
        .map(|name| parent.join(name))
        .filter(|path| path != current)
        .collect()
}

pub(crate) fn copy_dir_contents_preserving_links(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("create destination dir failed: {e}"))?;
    for entry in fs::read_dir(src).map_err(|e| format!("read source dir failed: {e}"))? {
        let entry = entry.map_err(|e| format!("read source entry failed: {e}"))?;
        let entry_src = entry.path();
        let entry_dst = dst.join(entry.file_name());
        let metadata = fs::symlink_metadata(&entry_src)
            .map_err(|e| format!("read source metadata failed: {e}"))?;
        if metadata.file_type().is_symlink() {
            copy_symlink(&entry_src, &entry_dst)?;
        } else if metadata.is_dir() {
            copy_dir_contents_preserving_links(&entry_src, &entry_dst)?;
        } else if metadata.is_file() {
            if let Some(parent) = entry_dst.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("create destination dir failed: {e}"))?;
            }
            fs::copy(&entry_src, &entry_dst).map_err(|e| format!("copy file failed: {e}"))?;
            fs::set_permissions(&entry_dst, metadata.permissions())
                .map_err(|e| format!("set file permissions failed: {e}"))?;
        }
    }
    Ok(())
}

pub(crate) fn migrate_legacy_app_data_dir(
    current: &Path,
    candidates: &[PathBuf],
) -> Result<Option<PathBuf>, String> {
    fs::create_dir_all(current).map_err(|e| format!("create app data dir failed: {e}"))?;
    if dir_has_data(current, &[crate::profiles::STARTUP_LOCK_FILE, crate::profiles::instance::APPLICATION_INSTANCE_DIR]) {
        return Ok(None);
    }

    let Some(source) = candidates
        .iter()
        .find(|path| path.is_dir() && dir_has_data(path, &[]))
    else {
        return Ok(None);
    };

    copy_dir_contents_preserving_links(source, current)?;
    fs::write(
        current.join("identifier-migration.json"),
        serde_json::json!({
            "from": source.to_string_lossy(),
            "to": current.to_string_lossy(),
        })
        .to_string(),
    )
    .map_err(|e| format!("write migration marker failed: {e}"))?;
    Ok(Some(source.clone()))
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StartupMigrationStatus {
    pub(crate) migrated: bool,
    pub(crate) from: Option<String>,
    pub(crate) to: String,
}

pub(crate) fn migrate_legacy_app_data(current: &Path) -> Result<StartupMigrationStatus, String> {
    let source = migrate_legacy_app_data_dir(current, &legacy_app_data_candidates(current))?;
    if let Some(source) = &source {
        eprintln!(
            "[app-data-migration] migrated legacy app data from {} to {}",
            source.display(),
            current.display()
        );
    }
    Ok(StartupMigrationStatus {
        migrated: source.is_some(),
        from: source.map(|path| path.to_string_lossy().into_owned()),
        to: current.to_string_lossy().into_owned(),
    })
}

pub(crate) fn app_assets_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    crate::storage_management::checked_assets_path(&app_data_dir(app))
}

pub(crate) fn projects_file_path(app: &crate::ProfileApp) -> PathBuf {
    profile_data_dir(app).join("projects.json")
}

pub(crate) fn project_catalog_path(app: &crate::ProfileApp) -> PathBuf {
    profile_data_dir(app).join("project_catalog.json")
}

pub(crate) fn app_ui_settings_path(app: &crate::ProfileApp) -> PathBuf {
    profile_data_dir(app).join("app_ui_settings.json")
}

pub(crate) fn battle_statistics_path(app: &crate::ProfileApp) -> PathBuf {
    profile_data_dir(app).join("battle_statistics.sqlite3")
}

pub(crate) fn servant_enhancement_queue_path(app: &tauri::AppHandle) -> PathBuf {
    app_data_dir(app).join("servant_enhancement_queue.json")
}

pub(crate) fn interlude_task_config_path(app: &crate::ProfileApp) -> PathBuf {
    profile_data_dir(app).join("interlude_task.json")
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AppUiSettings {
    #[serde(default)]
    pub(crate) active_project_id: Option<String>,
    #[serde(default)]
    pub(crate) recent_battle_project_ids: Vec<String>,
    #[serde(default)]
    pub(crate) recent_battle_project_limit: Option<usize>,
    #[serde(default)]
    pub(crate) theme: Option<String>,
    #[serde(default)]
    pub(crate) color_theme: AppColorTheme,
    #[serde(default, deserialize_with = "read_font_scale")]
    pub(crate) font_scale: AppFontScale,
    #[serde(default)]
    pub(crate) battle_start_panel: BattleStartPanel,
    #[serde(default)]
    pub(crate) skill_editor_layout: SkillEditorLayout,
    #[serde(default)]
    pub(crate) servant_picker: ServantPickerSettings,
    /// Global portrait selections keyed by `variantKey`. When present, the
    /// chosen portrait id overrides the default first portrait for
    /// every team that includes that variant.
    #[serde(default)]
    pub(crate) servant_portrait_selections: std::collections::HashMap<String, u32>,
    #[serde(default)]
    pub(crate) mystic_code_gender: MysticCodeGender,
    #[serde(default)]
    pub(crate) home_master_figure_id: Option<u32>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) enum AppColorTheme {
    Blue,
    #[default]
    Violet,
    Gold,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(try_from = "u8")]
pub(crate) struct AppFontScale(u8);

impl Default for AppFontScale {
    fn default() -> Self {
        Self(100)
    }
}

impl TryFrom<u8> for AppFontScale {
    type Error = String;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            100 | 110 | 125 | 150 => Ok(Self(value)),
            _ => Err(format!("不支持的字号比例：{value}%")),
        }
    }
}

// Only persisted preferences recover from an invalid value. IPC stays strict.
fn read_font_scale<'de, D: serde::Deserializer<'de>>(d: D) -> Result<AppFontScale, D::Error> {
    let value = <serde_json::Value as serde::Deserialize>::deserialize(d)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) enum MysticCodeGender {
    #[default]
    Female,
    Male,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) enum BattleStartPanel {
    #[default]
    OperationLog,
    RunStatus,
    None,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) enum SkillEditorLayout {
    #[default]
    Guided,
    Simple,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ServantPickerSettings {
    #[serde(default)]
    pub(crate) layout: ServantPickerLayout,
    #[serde(default)]
    pub(crate) grid_size: ServantPickerGridSize,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ServantPickerLayout {
    #[default]
    List,
    Grid,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ServantPickerGridSize {
    Small,
    #[default]
    Medium,
    Large,
}

#[derive(serde::Deserialize, Clone, Copy, Debug)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ServantPickerAction {
    ToggleLayout,
    CycleGridSize,
}

impl ServantPickerSettings {
    pub(crate) fn apply(&mut self, action: ServantPickerAction) {
        match action {
            ServantPickerAction::ToggleLayout => {
                self.layout = match self.layout {
                    ServantPickerLayout::List => ServantPickerLayout::Grid,
                    ServantPickerLayout::Grid => ServantPickerLayout::List,
                };
            }
            ServantPickerAction::CycleGridSize => {
                self.grid_size = match self.grid_size {
                    ServantPickerGridSize::Small => ServantPickerGridSize::Medium,
                    ServantPickerGridSize::Medium => ServantPickerGridSize::Large,
                    ServantPickerGridSize::Large => ServantPickerGridSize::Small,
                };
            }
        }
    }
}

pub(crate) fn project_battle_scenes_path(app: &crate::ProfileApp, project_id: &str) -> PathBuf {
    let dir = profile_data_dir(app).join("projects").join(project_id);
    fs::create_dir_all(&dir).ok();
    dir.join("battle_scenes.json")
}

pub(crate) fn project_advanced_battle_scenes_path(
    app: &crate::ProfileApp,
    project_id: &str,
) -> PathBuf {
    let dir = profile_data_dir(app).join("projects").join(project_id);
    fs::create_dir_all(&dir).ok();
    dir.join("advanced_battle_scenes.json")
}

pub(crate) fn project_battle_scenes_path_in_root(root: &Path, project_id: &str) -> PathBuf {
    root.join("projects")
        .join(project_id)
        .join("battle_scenes.json")
}

pub(crate) fn project_advanced_battle_scenes_path_in_root(
    root: &Path,
    project_id: &str,
) -> PathBuf {
    root.join("projects")
        .join(project_id)
        .join("advanced_battle_scenes.json")
}
