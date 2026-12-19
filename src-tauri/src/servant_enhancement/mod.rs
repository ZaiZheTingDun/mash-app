//! Multi-servant enhancement queue for the CN client.
//!
//! The queue is persisted under `app_data_dir()/servant_enhancement_queue.json`
//! and owns its own runner. The older single-target JP runner in
//! `crate::enhancement_runner` is intentionally left untouched so the two
//! server-specific flows can evolve independently.

pub mod runner;

pub(crate) use runner::ServantEnhancementRunner;

#[cfg(test)]
mod tests;

use crate::runner::LogLevel;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use tauri::Manager;

pub(crate) const EVENT_NAME: &str = "servant-enhancement-automation-status";
const QUEUE_FILE_SCHEMA_VERSION: u32 = 1;
const DEFAULT_CONFIG_NAME: &str = "默认配置";

/// One persisted queue entry. Fields are authoritative copies of catalog data
/// so the UI can render a saved queue without re-reading the catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServantEnhancementEntry {
    pub id: String,
    pub servant_id: u32,
    pub variant_key: String,
    pub name_cn: String,
    pub class_name: String,
    pub rarity: u32,
    pub target_level: u32,
    #[serde(default)]
    pub two_exp: bool,
    #[serde(default)]
    pub face_key: Option<String>,
    /// Disabled entries stay in the queue (materials are known to be missing)
    /// but the runner skips them for this run.
    #[serde(default = "default_true")]
    pub enabled: bool,
}

pub(crate) fn default_true() -> bool {
    true
}

/// Input accepted from the queue editor. The backend resolves servant metadata
/// and ids; the frontend only chooses variant keys and per-entry options.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServantEnhancementEntryInput {
    #[serde(default)]
    pub id: Option<String>,
    pub variant_key: String,
    #[serde(default)]
    pub target_level: Option<u32>,
    #[serde(default)]
    pub two_exp: bool,
    #[serde(default)]
    pub face_key: Option<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

/// Which part of the enhancement task a debug flow-test run executes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ServantEnhancementFlowStage {
    /// Normal queue behaviour: every enabled entry runs to its target level.
    #[default]
    Full,
    /// Stop once the target servant is selected on the enhancement screen.
    SelectServant,
    /// Stop once the servant reached its current level cap.
    EnhanceToCap,
    /// Perform one ascension / grail and stop.
    AscensionOrGrail,
}

impl ServantEnhancementFlowStage {
    pub fn label(self) -> &'static str {
        match self {
            Self::Full => "强化任务全流程",
            Self::SelectServant => "选择从者",
            Self::EnhanceToCap => "强化到满级",
            Self::AscensionOrGrail => "灵基再临/圣杯降临",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EntryStatus {
    Pending,
    Running,
    Completed,
    Skipped,
    Failed,
}

impl EntryStatus {
    pub(crate) fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Completed | Self::Skipped | Self::Failed
        )
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServantEnhancementEntryState {
    pub id: String,
    pub servant_id: u32,
    pub variant_key: String,
    pub name_cn: String,
    pub class_name: String,
    pub rarity: u32,
    pub target_level: u32,
    pub two_exp: bool,
    pub face_key: Option<String>,
    pub enabled: bool,
    pub status: EntryStatus,
    pub current_level: Option<u32>,
    pub max_level: Option<u32>,
    pub message: String,
}

impl ServantEnhancementEntryState {
    pub(crate) fn from_entry(entry: &ServantEnhancementEntry) -> Self {
        Self {
            id: entry.id.clone(),
            servant_id: entry.servant_id,
            variant_key: entry.variant_key.clone(),
            name_cn: entry.name_cn.clone(),
            class_name: entry.class_name.clone(),
            rarity: entry.rarity,
            target_level: entry.target_level,
            two_exp: entry.two_exp,
            face_key: entry.face_key.clone(),
            enabled: entry.enabled,
            status: EntryStatus::Pending,
            current_level: None,
            max_level: None,
            message: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServantEnhancementAutomationEvent {
    pub state: String,
    pub status: &'static str,
    pub current_screen: String,
    pub message: String,
    pub level: LogLevel,
    pub entries: Vec<ServantEnhancementEntryState>,
    pub current_entry_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServantEnhancementStatePayload {
    pub status: &'static str,
    pub entries: Vec<ServantEnhancementEntryState>,
    pub current_entry_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum ServantEnhancementRunnerState {
    Idle,
    Starting,
    Running,
    Finished,
    Error { message: String },
}

impl ServantEnhancementRunnerState {
    pub(crate) fn status(&self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Starting => "starting",
            Self::Running => "running",
            Self::Finished => "finished",
            Self::Error { .. } => "error",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ServantEnhancementLifecycleEvent {
    WorkerStarted,
    StopRequested,
    Finished,
    Failed { message: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ServantEnhancementLifecycleTransition {
    pub(crate) next: ServantEnhancementRunnerState,
    pub(crate) accepted: bool,
}

pub(crate) fn servant_enhancement_lifecycle_transition(
    state: ServantEnhancementRunnerState,
    event: ServantEnhancementLifecycleEvent,
) -> ServantEnhancementLifecycleTransition {
    let next = match (&state, &event) {
        (ServantEnhancementRunnerState::Starting, ServantEnhancementLifecycleEvent::WorkerStarted) => {
            Some(ServantEnhancementRunnerState::Running)
        }
        (
            ServantEnhancementRunnerState::Starting | ServantEnhancementRunnerState::Running,
            ServantEnhancementLifecycleEvent::StopRequested,
        ) => Some(ServantEnhancementRunnerState::Finished),
        (ServantEnhancementRunnerState::Running, ServantEnhancementLifecycleEvent::Finished) => {
            Some(ServantEnhancementRunnerState::Finished)
        }
        (_, ServantEnhancementLifecycleEvent::Failed { message }) => {
            Some(ServantEnhancementRunnerState::Error {
                message: message.clone(),
            })
        }
        _ => None,
    };

    let accepted = next.is_some();
    ServantEnhancementLifecycleTransition {
        next: next.unwrap_or(state),
        accepted,
    }
}

pub struct ServantEnhancementRunnerHandle {
    pub state: Arc<Mutex<ServantEnhancementRunnerState>>,
    pub entries: Arc<Mutex<Vec<ServantEnhancementEntryState>>>,
    pub current_entry_id: Arc<Mutex<Option<String>>>,
    pub cancel: Arc<AtomicBool>,
}

impl ServantEnhancementRunnerHandle {
    pub fn new_idle() -> Self {
        Self {
            state: Arc::new(Mutex::new(ServantEnhancementRunnerState::Idle)),
            entries: Arc::new(Mutex::new(Vec::new())),
            current_entry_id: Arc::new(Mutex::new(None)),
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServantEnhancementQueueConfig {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub entries: Vec<ServantEnhancementEntry>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServantEnhancementQueueConfigSummary {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServantEnhancementQueueState {
    pub configs: Vec<ServantEnhancementQueueConfigSummary>,
    pub active_config_id: String,
    pub entries: Vec<ServantEnhancementEntry>,
    pub auto_disable_on_skip: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ServantEnhancementQueueFile {
    #[serde(default)]
    schema_version: u32,
    #[serde(default)]
    active_config_id: Option<String>,
    #[serde(default = "default_true")]
    auto_disable_on_skip: bool,
    #[serde(default)]
    configs: Vec<ServantEnhancementQueueConfig>,
}

#[derive(Debug)]
pub struct ServantEnhancementQueueStore {
    configs: Vec<ServantEnhancementQueueConfig>,
    active_config_id: String,
    auto_disable_on_skip: bool,
}

impl Default for ServantEnhancementQueueStore {
    fn default() -> Self {
        Self::with_default_config(true)
    }
}

impl ServantEnhancementQueueStore {
    fn with_default_config(auto_disable_on_skip: bool) -> Self {
        let id = uuid::Uuid::new_v4().to_string();
        Self {
            configs: vec![ServantEnhancementQueueConfig {
                id: id.clone(),
                name: DEFAULT_CONFIG_NAME.into(),
                entries: Vec::new(),
            }],
            active_config_id: id,
            auto_disable_on_skip,
        }
    }

    pub fn load(app: &tauri::AppHandle) -> Self {
        let path = crate::paths::servant_enhancement_queue_path(app);
        let Ok(raw) = fs::read_to_string(&path) else {
            return Self::default();
        };
        Self::from_json(&raw).unwrap_or_else(|err| {
            eprintln!(
                "[servant-enhancement] failed to parse {}: {err}",
                path.display()
            );
            Self::default()
        })
    }

    fn from_json(raw: &str) -> Result<Self, String> {
        if let Ok(entries) = serde_json::from_str::<Vec<ServantEnhancementEntry>>(raw) {
            let mut store = Self::with_default_config(true);
            *store.entries_mut() = entries;
            return Ok(store);
        }
        let file: ServantEnhancementQueueFile =
            serde_json::from_str(raw).map_err(|err| format!("强化队列格式错误: {err}"))?;
        Ok(Self::from_file(file))
    }

    fn from_file(file: ServantEnhancementQueueFile) -> Self {
        let mut configs = file.configs;
        let mut seen_ids = HashSet::new();
        for config in &mut configs {
            if config.id.trim().is_empty() {
                config.id = uuid::Uuid::new_v4().to_string();
            }
            while !seen_ids.insert(config.id.clone()) {
                config.id = uuid::Uuid::new_v4().to_string();
            }
            let name = config.name.trim();
            config.name = if name.is_empty() {
                DEFAULT_CONFIG_NAME.into()
            } else {
                name.to_string()
            };
        }
        if configs.is_empty() {
            return Self::with_default_config(file.auto_disable_on_skip);
        }
        let active_config_id = file
            .active_config_id
            .filter(|id| configs.iter().any(|config| &config.id == id))
            .unwrap_or_else(|| configs[0].id.clone());
        Self {
            configs,
            active_config_id,
            auto_disable_on_skip: file.auto_disable_on_skip,
        }
    }

    fn to_file(&self) -> ServantEnhancementQueueFile {
        ServantEnhancementQueueFile {
            schema_version: QUEUE_FILE_SCHEMA_VERSION,
            active_config_id: Some(self.active_config_id.clone()),
            auto_disable_on_skip: self.auto_disable_on_skip,
            configs: self.configs.clone(),
        }
    }

    pub fn save(&self, app: &tauri::AppHandle) -> Result<(), String> {
        let path: PathBuf = crate::paths::servant_enhancement_queue_path(app);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("创建队列目录失败: {e}"))?;
        }
        crate::storage::write_json_atomic(&path, &self.to_file(), "强化队列")
    }

    /// Persist the queue through the managed state.
    pub fn save_managed(app: &tauri::AppHandle) -> Result<(), String> {
        let state = app.state::<Mutex<ServantEnhancementQueueStore>>();
        let guard = state.lock().unwrap();
        guard.save(app)
    }

    pub(crate) fn state(&self) -> ServantEnhancementQueueState {
        ServantEnhancementQueueState {
            configs: self
                .configs
                .iter()
                .map(|config| ServantEnhancementQueueConfigSummary {
                    id: config.id.clone(),
                    name: config.name.clone(),
                })
                .collect(),
            active_config_id: self.active_config_id.clone(),
            entries: self.entries().to_vec(),
            auto_disable_on_skip: self.auto_disable_on_skip,
        }
    }

    pub(crate) fn entries(&self) -> &[ServantEnhancementEntry] {
        &self.active_config().entries
    }

    pub(crate) fn entries_mut(&mut self) -> &mut Vec<ServantEnhancementEntry> {
        &mut self.active_config_mut().entries
    }

    pub(crate) fn auto_disable_on_skip(&self) -> bool {
        self.auto_disable_on_skip
    }

    pub(crate) fn set_auto_disable_on_skip(&mut self, enabled: bool) {
        self.auto_disable_on_skip = enabled;
    }

    pub(crate) fn create_config(&mut self, name: String) -> Result<(), String> {
        let name = normalized_config_name(name)?;
        if self.configs.iter().any(|config| config.name == name) {
            return Err("已存在同名强化配置".into());
        }
        let config = ServantEnhancementQueueConfig {
            id: uuid::Uuid::new_v4().to_string(),
            name,
            entries: Vec::new(),
        };
        self.active_config_id = config.id.clone();
        self.configs.push(config);
        Ok(())
    }

    pub(crate) fn rename_config(&mut self, id: &str, name: String) -> Result<(), String> {
        let name = normalized_config_name(name)?;
        if self
            .configs
            .iter()
            .any(|config| config.id != id && config.name == name)
        {
            return Err("已存在同名强化配置".into());
        }
        let config = self
            .configs
            .iter_mut()
            .find(|config| config.id == id)
            .ok_or_else(|| "找不到该强化配置".to_string())?;
        config.name = name;
        Ok(())
    }

    pub(crate) fn select_config(&mut self, id: &str) -> Result<(), String> {
        if !self.configs.iter().any(|config| config.id == id) {
            return Err("找不到该强化配置".into());
        }
        self.active_config_id = id.to_string();
        Ok(())
    }

    pub(crate) fn delete_config(&mut self, id: &str) -> Result<(), String> {
        if self.configs.len() <= 1 {
            return Err("至少保留一个强化配置".into());
        }
        let Some(index) = self.configs.iter().position(|config| config.id == id) else {
            return Err("找不到该强化配置".into());
        };
        let was_active = self.active_config_id == id;
        self.configs.remove(index);
        if was_active {
            let next_index = index.min(self.configs.len() - 1);
            self.active_config_id = self.configs[next_index].id.clone();
        }
        Ok(())
    }

    pub(crate) fn auto_disable_skipped_entry(&mut self, entry_id: &str) -> bool {
        if !self.auto_disable_on_skip {
            return false;
        }
        for config in &mut self.configs {
            if let Some(entry) = config.entries.iter_mut().find(|entry| entry.id == entry_id) {
                if !entry.enabled {
                    return false;
                }
                entry.enabled = false;
                return true;
            }
        }
        false
    }

    pub(crate) fn remove_entry(&mut self, entry_id: &str) {
        for config in &mut self.configs {
            config.entries.retain(|entry| entry.id != entry_id);
        }
    }

    fn active_config(&self) -> &ServantEnhancementQueueConfig {
        self.configs
            .iter()
            .find(|config| config.id == self.active_config_id)
            .unwrap_or(&self.configs[0])
    }

    fn active_config_mut(&mut self) -> &mut ServantEnhancementQueueConfig {
        let index = self
            .configs
            .iter()
            .position(|config| config.id == self.active_config_id)
            .unwrap_or(0);
        &mut self.configs[index]
    }
}

fn normalized_config_name(name: String) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("请输入强化配置名称".into());
    }
    Ok(name.to_string())
}

pub(crate) fn natural_max_for_rarity(rarity: u32) -> u32 {
    match rarity {
        5 => 90,
        4 => 80,
        3 => 70,
        2 => 65,
        _ => 60,
    }
}

pub(crate) fn normalize_level(value: u32) -> u32 {
    value.clamp(1, 120)
}

/// A target resolved against the servant catalog and the installed face assets.
#[derive(Debug, Clone)]
pub struct ServantEnhancementTarget {
    pub entry_id: String,
    pub servant_id: u32,
    pub variant_key: String,
    pub name_cn: String,
    pub class_name: String,
    pub rarity: u32,
    pub target_level: u32,
    pub two_exp: bool,
    pub face_key: Option<String>,
    pub face_template_paths: Vec<(String, PathBuf)>,
}
