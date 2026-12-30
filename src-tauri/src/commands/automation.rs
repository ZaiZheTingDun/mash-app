//! Automation IPC commands and startup plumbing.
//!
//! Battle and enhancement automation share the same startup shape: connect ADB,
//! start or reuse the CV sidecar, validate stream resolution, normalize touch
//! coordinates, and then hand control to the appropriate runner. This module
//! keeps that orchestration out of the Tauri builder module while preserving the
//! existing command names.

use crate::automation_control::run::AutomationRun;
use crate::automation_protocol::{ControlPublisher, Registration};
use crate::battle_statistics::BattleRunRecorder;
use crate::commands::catalog::load_enhancement_target;
use crate::commands::debug;
use crate::commands::projects::{
    read_config_snapshot_from_root, read_desktop_snapshot_from_root, ConfigExportEntry,
    ProjectStoreLock, RunSettingsPatch,
};
use crate::commands::rank_up_quest::{resolve_rank_up_quest_workflow, RankUpQuestCaptureState};
use crate::commands::runtime::{
    resolve_ce_assets_dir, resolve_mystic_code_assets_dir, resolve_servant_assets_dir,
};
use crate::commands::settings::{DebugSettings, RecognitionSettings};
use crate::device_operation::{AutomationKind, DeviceOperation, DeviceOperationCoordinator};
use crate::enhancement_runner::{
    enhancement_lifecycle_transition, server_supported as enhancement_server_supported,
    EnhancementAutomationEvent, EnhancementConfig, EnhancementLifecycleEvent, EnhancementRunner,
    EnhancementRunnerHandle, EnhancementRunnerState,
};
use crate::models::ProjectRecognitionSettings;

use crate::runner::{
    build_team_check_targets, grand_strategy, BattlePlan, BattleResources, BattleRunHandle,
    BattleSnapshot, BattleSource, BattleStatus, InterludeWorkflowConfig, LogLevel,
    PinnedSupportDecision, PinnedSupportPause, RankUpQuestMode, RankUpQuestStartRequest,
    RankUpQuestWorkflowConfig, RunConfig, Runner, RunnerHandle, RunnerLifecycleEvent, RunnerState,
    TeamVerificationDecision, TeamVerificationReport,
};
use crate::screen;
use crate::server::Server;
use crate::{resolve_cv_config_paths, resolve_template_dirs};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

pub(crate) fn spawn_configured_sidecar(
    app: &crate::ProfileApp,
    server: Server,
) -> Result<screen::SidecarClient, String> {
    let template_dirs = resolve_template_dirs(app, server);
    let cv_configs = resolve_cv_config_paths(app, server);
    screen::SidecarClient::spawn(app, &template_dirs, &cv_configs, server)
}

fn take_or_spawn_sidecar(
    shared_sidecar: &debug::DebugSidecar,
    server: Server,
    spawn: impl FnOnce(Server) -> Result<screen::SidecarClient, String>,
) -> Result<screen::SidecarClient, String> {
    if let Some(client) = shared_sidecar.0.lock().unwrap().take() {
        if client.is_healthy() {
            eprintln!("[mash-cv] reusing cached sidecar");
            return Ok(client);
        }
        eprintln!("[mash-cv] discarding sidecar after template load failure");
    }
    spawn(server)
}

fn mystic_code_item_templates(assets_dir: &Path, id: u32) -> Vec<PathBuf> {
    let code_dir = assets_dir.join(id.to_string());
    ["item-female.png", "item-male.png"]
        .into_iter()
        .map(|name| code_dir.join(name))
        .filter(|path| path.is_file())
        .collect()
}

fn fail_automation_start(run: &BattleRunHandle, message: String, emit: impl FnOnce(&str)) {
    run.transition_lifecycle(RunnerLifecycleEvent::Failed {
        message: message.clone(),
    });
    emit(&format!("启动失败: {message}"));
}

struct BattleStartup {
    run: Arc<BattleRunHandle>,
    recorder: Option<BattleRunRecorder>,
    // Fields drop in declaration order: release the lease before unregistering.
    automation: AutomationRun,
    _registration: Registration,
}

impl BattleStartup {
    fn register(
        handles: &Mutex<RunnerHandle>,
        controls: &ControlPublisher,
        source: BattleSource,
        run: Arc<BattleRunHandle>,
        automation: AutomationRun,
        recorder: Option<BattleRunRecorder>,
    ) -> (Self, BattleSnapshot) {
        let mut handle = handles.lock().unwrap();
        let started = handle.replace_current(run.clone(), source);
        let registration = controls.register(AutomationKind::Battle, run.run_id, &run.control);
        (
            Self {
                run,
                recorder,
                automation,
                _registration: registration,
            },
            started,
        )
    }

    fn spawn(
        self,
        spawn: impl FnOnce(Arc<Self>) -> std::io::Result<()>,
        emit_failure: impl FnOnce(&str),
    ) -> Result<String, String> {
        // A rejected spawn drops its closure before returning Err. Keep the
        // same execution alive here until we finish in place of BattleFinish.
        let startup = Arc::new(self);
        spawn(startup.clone()).map_err(|error| {
            let message = format!("无法启动战斗任务：{error}");
            fail_automation_start(&startup.run, message.clone(), emit_failure);
            if let Some(recorder) = &startup.recorder {
                let state = startup.run.state.lock().unwrap().clone();
                recorder.finish(&state);
            }
            message
        })?;
        Ok(startup.run.run_id.to_string())
    }

    fn into_worker<T>(
        self: Arc<Self>,
        prepare: impl FnOnce(&Self) -> Option<startup::Prepared<T>>,
        execute: impl FnOnce(&Self, T),
        notify: impl Fn(String) -> tauri_plugin_notification::Result<()>,
    ) -> impl FnOnce() {
        // A rejected thread must never prepare the device or send a notification.
        move || {
            let _finish = battle_notification::BattleFinish {
                run: self.run.clone(),
                recorder: self.recorder.clone(),
                notify,
            };
            // Only the session moves into the runner. Its subscription ends
            // after execution and before the recorder and notification run.
            let Some(prepared) = prepare(&self) else {
                return;
            };
            execute(&self, prepared.session);
        }
    }
}

pub(crate) fn effective_recognition_settings(
    global: RecognitionSettings,
    project: Option<ProjectRecognitionSettings>,
) -> RecognitionSettings {
    let project_verify_skill_activation =
        project.and_then(|settings| settings.verify_skill_activation);
    let project_enable_extra_class_filter =
        project.and_then(|settings| settings.enable_extra_class_filter);
    RecognitionSettings {
        command_code_mode: global.command_code_mode,
        noble_phantasm_detection_mode: global.noble_phantasm_detection_mode,
        support_ce_threshold: project
            .and_then(|settings| settings.support_ce_threshold)
            .unwrap_or(global.support_ce_threshold),
        support_ce_full_gate_threshold: project
            .and_then(|settings| settings.support_ce_full_gate_threshold)
            .unwrap_or(global.support_ce_full_gate_threshold),
        support_mlb_icon_threshold: project
            .and_then(|settings| settings.support_mlb_icon_threshold)
            .unwrap_or(global.support_mlb_icon_threshold),
        support_bond_icon_threshold: project
            .and_then(|settings| settings.support_bond_icon_threshold)
            .unwrap_or(global.support_bond_icon_threshold),
        stop_on_bond_level_up: global.stop_on_bond_level_up && !global.stop_on_bond_max_level,
        stop_on_bond_max_level: global.stop_on_bond_max_level,
        auto_capture_bond_level_up: global.auto_capture_bond_level_up,
        verify_skill_activation: project_verify_skill_activation
            .unwrap_or(global.verify_skill_activation),
        enable_extra_class_filter: project_enable_extra_class_filter
            .unwrap_or(global.enable_extra_class_filter),
        support_full_list_ocr_fallback: global.support_full_list_ocr_fallback,
        unknown_screen_timeout_count: global.unknown_screen_timeout_count,
        ap_recovery_confirm_wait_ms: global.ap_recovery_confirm_wait_ms,
        auto_friend_request: global.auto_friend_request,
    }
}

#[tauri::command]
pub(crate) fn start_automation(
    app: crate::ProfileApp,
    project_id: String,
    overrides: RunSettingsPatch,
) -> Result<String, String> {
    start_desktop_battle(&app, project_id, overrides, DesktopWorkflow::Battle)
}

#[tauri::command]
pub(crate) fn start_rank_up_quest_automation(
    app: crate::ProfileApp,
    project_id: String,
    overrides: RunSettingsPatch,
    workflow: RankUpQuestStartRequest,
    capture_state: crate::ProfileState<RankUpQuestCaptureState>,
) -> Result<String, String> {
    let server = *app.state::<Mutex<Server>>().lock().unwrap();
    let workflow = resolve_rank_up_quest_workflow(workflow, &capture_state, server)?;
    start_desktop_battle(
        &app,
        project_id,
        overrides,
        DesktopWorkflow::RankUpQuest(workflow),
    )
}

#[tauri::command]
pub(crate) fn start_interlude_automation(
    app: crate::ProfileApp,
    project_id: String,
    overrides: RunSettingsPatch,
    workflow: RankUpQuestStartRequest,
    capture_state: crate::ProfileState<super::interlude::InterludeCaptureState>,
) -> Result<String, String> {
    let server = *app.state::<Mutex<Server>>().lock().unwrap();
    let workflow = super::interlude::resolve_interlude_workflow(workflow, &capture_state, server)?;
    start_desktop_battle(
        &app,
        project_id,
        overrides,
        DesktopWorkflow::Interlude(workflow),
    )
}

pub(crate) enum DesktopWorkflow {
    Battle,
    RankUpQuest(RankUpQuestWorkflowConfig),
    Interlude(InterludeWorkflowConfig),
}

pub(crate) enum BattleStart {
    Desktop {
        project_id: String,
        overrides: RunSettingsPatch,
        workflow: DesktopWorkflow,
    },
    Mcp {
        project_id: String,
    },
}

impl BattleStart {
    fn source(&self) -> BattleSource {
        let Self::Desktop { workflow, .. } = self else {
            return BattleSource::Mcp;
        };
        match workflow {
            DesktopWorkflow::Battle => BattleSource::Battle,
            DesktopWorkflow::RankUpQuest(config) => BattleSource::RankUpQuest { mode: config.mode },
            DesktopWorkflow::Interlude(config) => BattleSource::Interlude {
                mode: match config {
                    InterludeWorkflowConfig::All => RankUpQuestMode::All,
                    InterludeWorkflowConfig::Single(_) => RankUpQuestMode::Single,
                },
            },
        }
    }
}

fn start_desktop_battle(
    app: &crate::ProfileApp,
    project_id: String,
    overrides: RunSettingsPatch,
    workflow: DesktopWorkflow,
) -> Result<String, String> {
    start_battle(
        app,
        BattleStart::Desktop {
            project_id,
            overrides,
            workflow,
        },
    )
}

fn validate_grand_lineup(config: &mut RunConfig) -> Result<(), String> {
    let strategy = grand_strategy(config.grand_class);
    strategy.normalize_servants(&mut config.grand_servants);
    strategy.validate_servants(&config.grand_servants)
}

fn prepare_battle_start(
    root: &Path,
    start: BattleStart,
    account_settings: RecognitionSettings,
) -> Result<(RunConfig, ConfigExportEntry), String> {
    let (snapshot, workflow) = match start {
        BattleStart::Desktop {
            project_id,
            overrides,
            workflow,
        } => {
            let mut snapshot = read_desktop_snapshot_from_root(root, &project_id)?;
            // This run sees the launch-time inputs even if their writes have
            // not completed. Never write these overrides back to the store.
            overrides.apply_to(&mut snapshot.project);
            (snapshot, workflow)
        }
        BattleStart::Mcp { project_id } => (
            read_config_snapshot_from_root(root, &project_id)?,
            DesktopWorkflow::Battle,
        ),
    };
    let mut config = RunConfig::from_project(&snapshot.project);
    if snapshot.project.advanced_mode {
        validate_grand_lineup(&mut config)?;
    }
    if !matches!(workflow, DesktopWorkflow::Battle) {
        config.repeat_mission = false;
        config.max_mission_runs = None;
    }
    match workflow {
        DesktopWorkflow::Battle => {}
        DesktopWorkflow::RankUpQuest(rank) => config.rank_up_quest = Some(rank),
        DesktopWorkflow::Interlude(interlude) => config.interlude = Some(interlude),
    }
    let project = &snapshot.project;
    let recognition_settings =
        effective_recognition_settings(account_settings, project.recognition_settings);
    config.prefer_higher_critical_chance = project.prefer_higher_critical_chance;
    config.support_ce_threshold = recognition_settings.support_ce_threshold;
    config.support_ce_full_gate_threshold = recognition_settings.support_ce_full_gate_threshold;
    config.support_mlb_icon_threshold = recognition_settings.support_mlb_icon_threshold;
    config.support_bond_icon_threshold = recognition_settings.support_bond_icon_threshold;
    config.command_code_mode = recognition_settings.command_code_mode;
    config.noble_phantasm_detection_mode = recognition_settings.noble_phantasm_detection_mode;
    config.stop_on_bond_level_up = recognition_settings.stop_on_bond_level_up;
    config.stop_on_bond_max_level = recognition_settings.stop_on_bond_max_level;
    config.auto_capture_bond_level_up = recognition_settings.auto_capture_bond_level_up;
    config.verify_skill_activation = recognition_settings.verify_skill_activation;
    config.enable_extra_class_filter = recognition_settings.enable_extra_class_filter;
    config.support_class_filter_mode = project
        .recognition_settings
        .and_then(|settings| settings.support_class_filter_mode)
        .unwrap_or_default();
    config.support_full_list_ocr_fallback = recognition_settings.support_full_list_ocr_fallback;
    config.unknown_screen_timeout_count = recognition_settings.unknown_screen_timeout_count;
    config.ap_recovery_confirm_wait_ms = recognition_settings.ap_recovery_confirm_wait_ms;
    config.auto_friend_request = recognition_settings.auto_friend_request;
    Ok((config, snapshot))
}

// All entry points bind the pin to the requested project once, before the
// worker starts. Skill actions, party identities and verification still come
// from the unchanged project snapshot.
fn battle_plan(
    config: RunConfig,
    snapshot: ConfigExportEntry,
    server: Server,
    #[cfg(dev)] run_id: uuid::Uuid,
    lookup: impl FnOnce(&str, Server) -> Option<Arc<crate::pinned_support::PinnedSupport>>,
) -> BattlePlan {
    BattlePlan {
        pinned_support: lookup(&config.project_id, server),
        config,
        scenes: snapshot.battle_scenes,
        advanced_mode: snapshot.project.advanced_mode,
        advanced_scenes: snapshot.advanced_battle_scenes,
        server,
        #[cfg(dev)]
        run_id,
    }
}

pub(crate) fn start_battle(app: &crate::ProfileApp, start: BattleStart) -> Result<String, String> {
    let automation = AutomationRun::new(
        app.state::<DeviceOperationCoordinator>()
            .reserve(DeviceOperation::Automation(AutomationKind::Battle))?,
    );

    let asset_reader = crate::storage_management::retain_assets_for_battle(app)?;
    let source = start.source();
    let account_settings = *app.state::<Mutex<RecognitionSettings>>().lock().unwrap();
    let (mut config, snapshot) = {
        let store = app.state::<ProjectStoreLock>();
        let _guard = store.lock()?;
        prepare_battle_start(
            &crate::paths::profile_data_dir(app),
            start,
            account_settings,
        )?
    };
    let device_target = crate::device::DeviceTarget::current(&app)?;
    let server = *app.state::<Mutex<Server>>().lock().unwrap();
    let debug_settings = *app.state::<Mutex<DebugSettings>>().lock().unwrap();
    config.auto_capture_battle_before_attack = debug_settings.auto_capture_battle_before_attack;
    config.auto_capture_battle_result_loot = debug_settings.auto_capture_battle_result_loot;
    config.auto_capture_skill_use_probe = debug_settings.auto_capture_skill_use_probe;
    config.auto_capture_unrecognized_critical_chance =
        debug_settings.auto_capture_unrecognized_critical_chance;
    let mystic_code_item_templates = config
        .mystic_code_id
        .and_then(|id| {
            resolve_mystic_code_assets_dir(app).map(|dir| mystic_code_item_templates(&dir, id))
        })
        .unwrap_or_default();

    let assets_dir = resolve_servant_assets_dir(app);
    let ce_assets_dir = resolve_ce_assets_dir(app);
    let team_check_targets = build_team_check_targets(
        &snapshot.project,
        assets_dir.as_deref(),
        ce_assets_dir.as_deref(),
        server,
    )?;
    let mystic_code_name = config.mystic_code_id.and_then(|id| {
        crate::commands::catalog::get_mystic_codes(app.clone())
            .ok()?
            .into_iter()
            .find(|code| code.id == id)
            .map(|code| code.name)
    });
    let task_name = battle_notification::task_name(
        &snapshot.project.name,
        config.rank_up_quest.as_ref(),
        config.interlude,
    );
    let run_id = uuid::Uuid::new_v4();
    let run = Arc::new(BattleRunHandle::new(
        run_id,
        RunnerState::Starting,
        config.max_mission_runs,
        automation.control(),
    ));
    let app = app.clone();
    let run_recorder = match BattleRunRecorder::start(&app, config.max_mission_runs, run_id) {
        Ok(recorder) => Some(recorder),
        Err(err) => {
            eprintln!("[battle-statistics] {err}");
            None
        }
    };

    let plan = battle_plan(
        config,
        snapshot,
        server,
        #[cfg(dev)]
        run_id,
        |id, server| crate::pinned_support::for_battle(&app, id, server),
    );
    let (startup, started) = BattleStartup::register(
        &app.state::<Mutex<RunnerHandle>>(),
        app.automation_controls(),
        source,
        run.clone(),
        automation,
        run_recorder,
    );
    let _ = app.emit("battle-run-started", started);
    let debug_sidecar = app.state::<debug::DebugSidecar>().0.clone();
    let startup_app = app.clone();
    let notification_app = app.global().clone();
    let notify = move |body| {
        // Keep the asset read lock through the worker's final notification.
        let _asset_reader = &asset_reader;
        battle_notification::show(&notification_app, &task_name, body)
    };
    let prepare_app = app.clone();
    let prepare_sidecar = debug::DebugSidecar(debug_sidecar.clone());
    let prepare = move |startup: &BattleStartup| {
        let run = &startup.run;
        let emit = |message: &str| {
            Runner::emit_status(run, &prepare_app, "", message, LogLevel::Info, None, None)
        };
        prepare_automation_session(
            &prepare_app,
            server,
            device_target,
            &startup.automation,
            &prepare_sidecar,
            &|| run.control.is_cancelled(),
            StartupFeedback {
                scope: "runner",
                progress: &emit,
                failed: &|message| fail_automation_start(run, message, emit),
                cancelled: &|| {
                    run.transition_lifecycle(RunnerLifecycleEvent::StopRequested);
                    emit("自动化已停止");
                },
            },
            |sidecar| {
                sidecar
                    .set_digit_recognition_mode(
                        debug_settings
                            .image_recognition_debug_mode
                            .as_sidecar_value(),
                    )
                    .map_err(|error| format!("配置图像识别调试模式失败: {error}"))?;
                sidecar
                    .set_sequence_recognition_mode(
                        debug_settings
                            .sequence_recognition_debug_mode
                            .as_sidecar_value(),
                    )
                    .map_err(|error| format!("配置序列识别调试模式失败: {error}"))
            },
        )
    };
    let execute = move |startup: &BattleStartup, session| {
        let resources = BattleResources {
            assets_dir,
            ce_assets_dir,
            mystic_code_item_templates,
            team_check_targets,
            mystic_code_name,
        };
        let runner = Runner::new(
            session,
            plan,
            resources,
            app,
            startup.run.clone(),
            debug_sidecar,
            startup.recorder.clone(),
        );
        runner.run();
    };
    startup.spawn(
        |startup| {
            std::thread::Builder::new()
                .spawn(startup.into_worker(prepare, execute, notify))
                .map(drop)
        },
        |text| Runner::emit_status(&run, &startup_app, "", text, LogLevel::Info, None, None),
    )
}

#[tauri::command]
pub(crate) fn get_pinned_support_pause(
    handle_state: crate::ProfileState<Mutex<RunnerHandle>>,
) -> Option<PinnedSupportPause> {
    handle_state
        .lock()
        .unwrap()
        .current
        .as_ref()
        .and_then(|run| run.pinned_support_pause())
}

#[tauri::command]
pub(crate) fn resolve_pinned_support_pause(
    run_id: String,
    check_id: u64,
    decision: PinnedSupportDecision,
    handle_state: crate::ProfileState<Mutex<RunnerHandle>>,
) -> Result<(), String> {
    handle_state
        .lock()
        .unwrap()
        .current
        .as_ref()
        .ok_or("固定助战查找已更新或处理，请等待当前结果")?
        .resolve_pinned_support_pause(&run_id, check_id, decision)
}

#[tauri::command]
pub(crate) fn get_team_verification(
    handle_state: crate::ProfileState<Mutex<RunnerHandle>>,
) -> Result<Option<TeamVerificationReport>, String> {
    let handle = handle_state.lock().unwrap();
    Ok(handle
        .current
        .as_ref()
        .and_then(|run| run.team_verification.lock().unwrap().report.clone()))
}

#[tauri::command]
pub(crate) fn resolve_team_verification(
    run_id: String,
    check_id: u64,
    decision: TeamVerificationDecision,
    handle_state: crate::ProfileState<Mutex<RunnerHandle>>,
) -> Result<(), String> {
    let handle = handle_state.lock().unwrap();
    let run = handle
        .current
        .as_ref()
        .filter(|run| !run.control.is_cancelled() && run.state.lock().unwrap().awaiting_decision())
        .ok_or("当前没有待处理的编队检查")?;
    let result = run
        .team_verification
        .lock()
        .unwrap()
        .resolve(&run_id, check_id, decision);
    result
}

#[tauri::command]
pub(crate) fn stop_automation(
    handle_state: crate::ProfileState<Mutex<RunnerHandle>>,
) -> Result<(), String> {
    let handle = handle_state.lock().unwrap();
    if let Some(run) = &handle.current {
        run.request_stop();
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn set_automation_paused(
    paused: bool,
    handle_state: crate::ProfileState<Mutex<RunnerHandle>>,
) -> Result<(), String> {
    let run = handle_state.lock().unwrap().current.clone();
    match run {
        Some(run) => run.set_paused(paused),
        None if paused => Err("当前没有可以暂停的任务".into()),
        None => Ok(()),
    }
}

pub(crate) fn stop_all_for_profile(app: &crate::ProfileApp) {
    let _ = stop_automation(app.command_state());
    let _ = stop_enhancement_automation(app.command_state());
    let _ = stop_craft_essence_enhancement_automation(app.command_state());
    let _ = stop_friend_point_summon_automation(app.command_state());
    let _ = stop_lottery_draw(app.clone(), app.command_state());
}

#[tauri::command]
pub(crate) fn stop_automation_after_current(
    handle_state: crate::ProfileState<Mutex<RunnerHandle>>,
) -> Result<(), String> {
    let handle = handle_state.lock().unwrap();
    if let Some(run) = &handle.current {
        run.stop_after_current.store(true, Ordering::Relaxed);
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn get_automation_status(
    handle_state: crate::ProfileState<Mutex<RunnerHandle>>,
) -> BattleStatus {
    handle_state.lock().unwrap().battle_status()
}

pub(crate) mod availability;
mod battle_notification;
pub(crate) mod control;
mod craft_essence;
mod enhancement;
mod friend_point;
mod lottery_draw;
mod startup;
pub(crate) use battle_notification::notify_missing_pinned_support;
pub(crate) use craft_essence::*;
pub(crate) use enhancement::*;
pub(crate) use friend_point::*;
pub(crate) use lottery_draw::*;
pub(crate) use startup::AutomationSession;
use startup::{prepare_automation_session, StartupFeedback};

#[cfg(test)]
mod project_start_tests;
#[cfg(test)]
mod recent_battle_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_and_mcp_start_with_the_active_accounts_command_code_mode() {
        use crate::commands::projects::{new_project, write_projects_to_path};
        use crate::commands::settings::{load_recognition_settings, CommandCodeMode};
        use crate::models::GrandClass;

        let project = new_project("纹章".into(), false, GrandClass::Saber);
        for expected in [CommandCodeMode::Prefer, CommandCodeMode::Strict] {
            let profile = tempfile::tempdir().unwrap();
            let root = profile.path();
            write_projects_to_path(&root.join("projects.json"), std::slice::from_ref(&project))
                .unwrap();
            if expected == CommandCodeMode::Prefer {
                std::fs::write(
                    root.join("recognition_settings.json"),
                    r#"{"commandCodeMode":"prefer"}"#,
                )
                .unwrap();
            }
            let settings = load_recognition_settings(root).unwrap();
            for start in [
                BattleStart::Desktop {
                    project_id: project.id.clone(),
                    overrides: Default::default(),
                    workflow: DesktopWorkflow::Battle,
                },
                BattleStart::Mcp {
                    project_id: project.id.clone(),
                },
            ] {
                let (config, _) = prepare_battle_start(root, start, settings).unwrap();
                assert_eq!(config.command_code_mode, expected);
            }
        }
    }

    #[test]
    fn support_ce_project_overrides_apply_to_both_starts_without_changing_account_settings() {
        use crate::commands::projects::{new_project, write_projects_to_path};
        use crate::commands::settings::load_recognition_settings;
        use crate::models::GrandClass;

        let mut project = new_project("助战礼装".into(), false, GrandClass::Saber);
        project.recognition_settings = Some(ProjectRecognitionSettings {
            support_ce_threshold: Some(0.66),
            support_ce_full_gate_threshold: Some(0.58),
            support_mlb_icon_threshold: Some(0.78),
            ..Default::default()
        });
        for (art, bond) in [(0.70, 0.73), (0.80, 0.81)] {
            let profile = tempfile::tempdir().unwrap();
            let root = profile.path();
            write_projects_to_path(&root.join("projects.json"), std::slice::from_ref(&project))
                .unwrap();
            let settings_path = root.join("recognition_settings.json");
            std::fs::write(
                &settings_path,
                serde_json::json!({"supportCeThreshold": art, "supportBondIconThreshold": bond})
                    .to_string(),
            )
            .unwrap();
            let account = load_recognition_settings(root).unwrap();
            for start in [
                BattleStart::Desktop {
                    project_id: project.id.clone(),
                    overrides: Default::default(),
                    workflow: DesktopWorkflow::Battle,
                },
                BattleStart::Mcp {
                    project_id: project.id.clone(),
                },
            ] {
                let (config, _) = prepare_battle_start(root, start, account).unwrap();
                assert_eq!(config.support_ce_threshold, 0.66);
                assert_eq!(config.support_ce_full_gate_threshold, 0.58);
                assert_eq!(config.support_mlb_icon_threshold, 0.78);
                assert_eq!(config.support_bond_icon_threshold, bond);
            }
            assert_eq!(
                load_recognition_settings(root)
                    .unwrap()
                    .support_ce_threshold,
                art
            );
        }
    }

    #[test]
    fn selects_available_outfit_icons_for_both_genders_of_the_configured_mystic_code() {
        let assets = tempfile::tempdir().unwrap();
        let selected = assets.path().join("10");
        let other = assets.path().join("20");
        std::fs::create_dir(&selected).unwrap();
        std::fs::create_dir(&other).unwrap();
        std::fs::write(other.join("item-female.png"), []).unwrap();
        assert!(mystic_code_item_templates(assets.path(), 10).is_empty());

        let male = selected.join("item-male.png");
        let female = selected.join("item-female.png");
        std::fs::write(&male, []).unwrap();
        assert_eq!(
            mystic_code_item_templates(assets.path(), 10),
            vec![male.clone()]
        );

        std::fs::write(&female, []).unwrap();
        assert_eq!(
            mystic_code_item_templates(assets.path(), 10),
            vec![female, male]
        );
    }

    #[test]
    fn effective_recognition_settings_inherit_global_skill_activation_verification() {
        let global = RecognitionSettings {
            verify_skill_activation: true,
            ..RecognitionSettings::default()
        };

        let effective = effective_recognition_settings(global, None);

        assert!(effective.verify_skill_activation);
    }

    #[test]
    fn effective_recognition_settings_project_overrides_skill_activation_verification() {
        let global = RecognitionSettings {
            verify_skill_activation: true,
            ..RecognitionSettings::default()
        };
        let project = ProjectRecognitionSettings {
            verify_skill_activation: Some(false),
            ..ProjectRecognitionSettings::default()
        };

        let effective = effective_recognition_settings(global, Some(project));

        assert!(!effective.verify_skill_activation);
    }
}
