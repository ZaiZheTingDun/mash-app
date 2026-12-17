//! Automation IPC commands and startup plumbing.
//!
//! Battle and enhancement automation share the same startup shape: connect ADB,
//! start or reuse the CV sidecar, validate stream resolution, normalize touch
//! coordinates, and then hand control to the appropriate runner. This module
//! keeps that orchestration out of the Tauri builder module while preserving the
//! existing command names and event payloads.

use crate::adb;
use crate::battle_statistics::BattleRunRecorder;
use crate::commands::catalog::load_enhancement_target;
use crate::commands::debug;
use crate::commands::projects::{
    read_config_snapshot_from_root, read_desktop_snapshot_from_root, ConfigExportEntry,
    ProjectStoreLock, RunSettingsPatch,
};
use crate::commands::rank_up_quest::{resolve_rank_up_quest_workflow, RankUpQuestCaptureState};
use crate::commands::runtime::{
    resolve_ce_assets_dir, resolve_mystic_code_assets_dir, resolve_scrcpy_jar,
    resolve_servant_assets_dir,
};
use crate::commands::settings::{AdbDeviceSettings, DebugSettings, RecognitionSettings};
use crate::craft_essence_enhancement_runner::{
    lifecycle_transition as ce_lifecycle_transition, server_supported as ce_server_supported,
    CraftEssenceEnhancementAutomationEvent, CraftEssenceEnhancementMode,
    CraftEssenceEnhancementRunner, CraftEssenceEnhancementRunnerHandle,
    CraftEssenceEnhancementRunnerState, LifecycleEvent as CeLifecycleEvent,
    EVENT_NAME as CE_EVENT_NAME,
};
use crate::device_operation::{AutomationKind, DeviceOperation, DeviceOperationCoordinator};
use crate::enhancement_runner::{
    enhancement_lifecycle_transition, server_supported as enhancement_server_supported,
    EnhancementAutomationEvent, EnhancementConfig, EnhancementLifecycleEvent, EnhancementRunner,
    EnhancementRunnerHandle, EnhancementRunnerState,
};
use crate::friend_point_summon_runner::{
    lifecycle_transition as friend_point_summon_lifecycle_transition,
    server_supported as friend_point_summon_server_supported, FriendPointSummonAutomationEvent,
    FriendPointSummonRunner, FriendPointSummonRunnerHandle, FriendPointSummonRunnerState,
    LifecycleEvent as FriendPointSummonLifecycleEvent,
    EVENT_NAME as FRIEND_POINT_SUMMON_EVENT_NAME,
};
use crate::models::ProjectRecognitionSettings;
use crate::operation_log::{self, DebugSource};
use crate::runner::{
    build_team_check_targets, grand_strategy, AutomationEvent, BattlePlan, BattleResources,
    BattleRunHandle, LogLevel, RankUpQuestStartRequest, RankUpQuestWorkflowConfig, RunConfig,
    Runner, RunnerHandle, RunnerLifecycleEvent, RunnerState, TeamCheckPlan,
    TeamVerificationControl, TeamVerificationDecision, TeamVerificationReport,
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
    app: &crate::ProfileApp,
    shared_sidecar: &debug::DebugSidecar,
    server: Server,
) -> Result<screen::SidecarClient, String> {
    if let Some(client) = shared_sidecar.0.lock().unwrap().take() {
        if client.is_healthy() {
            eprintln!("[mash-cv] reusing cached sidecar");
            return Ok(client);
        }
        eprintln!("[mash-cv] discarding sidecar after template load failure");
    }
    spawn_configured_sidecar(app, server)
}

fn input_size_for_taps(adb_size: Option<(u32, u32)>, stream_size: (u32, u32)) -> (u32, u32) {
    let Some((adb_w, adb_h)) = adb_size else {
        return stream_size;
    };
    let (stream_w, stream_h) = stream_size;
    let adb_landscape = adb_w >= adb_h;
    let stream_landscape = stream_w >= stream_h;
    if adb_landscape == stream_landscape {
        (adb_w, adb_h)
    } else {
        (adb_h, adb_w)
    }
}

fn stream_mapping_debug_message(
    scope: &str,
    input_size: (u32, u32),
    stream_size: (u32, u32),
) -> Option<String> {
    (input_size != stream_size).then(|| {
        format!(
            "[{scope}] using adb input size {}x{} with stream frame {}x{}",
            input_size.0, input_size.1, stream_size.0, stream_size.1
        )
    })
}

fn emit_stream_mapping_debug(
    app: &crate::ProfileApp,
    scope: &str,
    input_size: (u32, u32),
    stream_size: (u32, u32),
) {
    let Some(message) = stream_mapping_debug_message(scope, input_size, stream_size) else {
        return;
    };
    eprintln!("{message}");
    operation_log::emit_debug(app, DebugSource::App, message);
}

fn mystic_code_item_templates(assets_dir: &Path, id: u32) -> Vec<PathBuf> {
    let code_dir = assets_dir.join(id.to_string());
    ["item-female.png", "item-male.png"]
        .into_iter()
        .map(|name| code_dir.join(name))
        .filter(|path| path.is_file())
        .collect()
}

const ADB_RESET_USER_MESSAGE: &str =
    "ADB 设备离线，请点击状态栏的游戏连接按钮，并选择「重置 ADB」后重试。";

fn scrcpy_stream_start_user_message(error: &str) -> Option<&'static str> {
    if error.contains("device offline") || error.contains("failed to get feature set") {
        Some(ADB_RESET_USER_MESSAGE)
    } else {
        None
    }
}

fn emit_automation_status(
    app: &crate::ProfileApp,
    state: &Mutex<RunnerState>,
    screen: &str,
    message: &str,
) {
    emit_automation_status_with_level(app, state, screen, message, LogLevel::Info);
}

fn emit_automation_status_with_level(
    app: &crate::ProfileApp,
    state: &Mutex<RunnerState>,
    screen: &str,
    message: &str,
    level: LogLevel,
) {
    let (state_str, status) = {
        let s = state.lock().unwrap();
        (format!("{:?}", *s), s.status())
    };
    crate::recognition_diagnostics::logs::record(app, screen, message);
    let _ = app.emit(
        "automation-status",
        AutomationEvent {
            state: state_str,
            status,
            current_screen: screen.into(),
            message: message.into(),
            level,
            attack: None,
            action: None,
        },
    );
}

fn fail_automation_start(run: &BattleRunHandle, message: String, emit: impl FnOnce(&str)) {
    run.transition_lifecycle(RunnerLifecycleEvent::Failed {
        message: message.clone(),
    });
    emit(&format!("启动失败: {message}"));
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
) -> Result<(), String> {
    start_desktop_battle(&app, project_id, overrides, DesktopWorkflow::Battle)
}

#[tauri::command]
pub(crate) fn start_rank_up_quest_automation(
    app: crate::ProfileApp,
    project_id: String,
    overrides: RunSettingsPatch,
    workflow: RankUpQuestStartRequest,
    capture_state: crate::ProfileState<RankUpQuestCaptureState>,
) -> Result<(), String> {
    let server = *app.state::<Mutex<Server>>().lock().unwrap();
    let workflow = resolve_rank_up_quest_workflow(workflow, &capture_state, server)?;
    start_desktop_battle(
        &app,
        project_id,
        overrides,
        DesktopWorkflow::RankUpQuest(workflow),
    )
}

pub(crate) enum DesktopWorkflow {
    Battle,
    RankUpQuest(RankUpQuestWorkflowConfig),
}

pub(crate) enum BattleStart {
    Desktop {
        project_id: String,
        overrides: RunSettingsPatch,
        workflow: DesktopWorkflow,
    },
    Interlude {
        config: RunConfig,
        project: crate::models::Project,
    },
    Mcp {
        project_id: String,
    },
}

fn start_desktop_battle(
    app: &crate::ProfileApp,
    project_id: String,
    overrides: RunSettingsPatch,
    workflow: DesktopWorkflow,
) -> Result<(), String> {
    start_battle(
        app,
        BattleStart::Desktop {
            project_id,
            overrides,
            workflow,
        },
    )
    .map(|_| ())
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
    let (mut config, snapshot, workflow) = match start {
        BattleStart::Desktop {
            project_id,
            overrides,
            workflow,
        } => {
            let mut snapshot = read_desktop_snapshot_from_root(root, &project_id)?;
            // This run sees the launch-time inputs even if their writes have
            // not completed. Never write these overrides back to the store.
            overrides.apply_to(&mut snapshot.project);
            let mut config = RunConfig::from_project(&snapshot.project);
            if snapshot.project.advanced_mode {
                validate_grand_lineup(&mut config)?;
            }
            (config, snapshot, workflow)
        }
        BattleStart::Mcp { project_id } => {
            let snapshot = read_config_snapshot_from_root(root, &project_id)?;
            let mut config = RunConfig::from_project(&snapshot.project);
            if snapshot.project.advanced_mode {
                validate_grand_lineup(&mut config)?;
            }
            (config, snapshot, DesktopWorkflow::Battle)
        }
        BattleStart::Interlude { config, project } => (
            config,
            ConfigExportEntry {
                project,
                battle_scenes: Vec::new(),
                advanced_battle_scenes: Vec::new(),
            },
            DesktopWorkflow::Battle,
        ),
    };
    if !matches!(workflow, DesktopWorkflow::Battle) {
        config.repeat_mission = false;
        config.max_mission_runs = None;
    }
    match workflow {
        DesktopWorkflow::Battle => {}
        DesktopWorkflow::RankUpQuest(rank) => config.rank_up_quest = Some(rank),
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
    if config.interlude_quest.is_some() {
        // The interlude flow always uses auto-battle takeover, ignores
        // settlement stop conditions, and never reads a team layout.
        config.auto_battle_takeover = true;
        config.stop_on_five_star_ce_drop = false;
        config.stop_on_bond_level_up = false;
        config.stop_on_bond_max_level = false;
        config.party_order = None;
        config.servant_selections.clear();
        config.mystic_code_id = None;
        config.support_class_filter_mode = crate::SupportClassFilterMode::CorrespondingClass;
        config.enable_extra_class_filter = false;
        config.skip_team_verification = true;
    }
    Ok((config, snapshot))
}

pub(crate) fn start_battle(app: &crate::ProfileApp, start: BattleStart) -> Result<String, String> {
    let automation_lease = app
        .state::<DeviceOperationCoordinator>()
        .reserve(DeviceOperation::Automation(AutomationKind::Battle))?;

    let asset_reader = crate::storage_management::retain_assets_for_battle(app)?;
    let started_by_mcp = matches!(start, BattleStart::Mcp { .. });
    let account_settings = *app.state::<Mutex<RecognitionSettings>>().lock().unwrap();
    let (
        mut config,
        ConfigExportEntry {
            project,
            battle_scenes: scenes,
            advanced_battle_scenes: advanced_scenes,
        },
    ) = {
        let store = app.state::<ProjectStoreLock>();
        let _guard = store.lock()?;
        prepare_battle_start(
            &crate::paths::profile_data_dir(app),
            start,
            account_settings,
        )?
    };
    let selected_adb_serial = app
        .state::<Mutex<AdbDeviceSettings>>()
        .lock()
        .unwrap()
        .selected_adb_serial
        .clone();
    let advanced_mode = project.advanced_mode;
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
    let team_check_targets = if config.interlude_quest.is_some() {
        // The interlude flow never reads a team layout, so it skips the
        // normal team verification targets entirely.
        TeamCheckPlan::empty()
    } else {
        build_team_check_targets(
            &project,
            assets_dir.as_deref(),
            ce_assets_dir.as_deref(),
            server,
        )?
    };
    let mystic_code = config.mystic_code_id.and_then(|id| {
        crate::commands::catalog::get_mystic_codes(app.clone())
            .ok()?
            .into_iter()
            .find(|code| code.id == id)
    });
    let mystic_code_name = mystic_code.as_ref().map(|code| code.name.clone());
    config.mystic_code_skill_icons = mystic_code
        .as_ref()
        .map(|code| {
            code.skills
                .iter()
                .map(|skill| skill.icon_key.clone().unwrap_or_default())
                .collect()
        })
        .unwrap_or_default();
    let auto_battle = crate::commands::auto_battle::resolve_auto_battle_strategy(
        app,
        config.auto_battle_takeover,
        config.auto_battle_profile_id.as_deref(),
    )?;
    let task_name = battle_notification::task_name(
        &project.name,
        config.rank_up_quest.as_ref(),
        config.interlude_quest.as_ref(),
    );
    let run_id = uuid::Uuid::new_v4();
    let run = Arc::new(BattleRunHandle::new(
        run_id,
        RunnerState::Starting,
        config.max_mission_runs,
    ));
    if config.skip_team_verification {
        *run.team_verification.lock().unwrap() = TeamVerificationControl::skipped();
    }
    let app = app.clone();
    let run_recorder = match BattleRunRecorder::start(&app, config.max_mission_runs, run_id) {
        Ok(recorder) => Some(recorder),
        Err(err) => {
            eprintln!("[battle-statistics] {err}");
            None
        }
    };

    app.state::<Mutex<RunnerHandle>>()
        .lock()
        .unwrap()
        .replace_current(run.clone(), started_by_mcp);

    if started_by_mcp {
        let _ = app.emit("mcp-battle-started", config.max_mission_runs);
    }
    let debug_sidecar = app.state::<debug::DebugSidecar>().0.clone();
    std::thread::spawn(move || {
        let _asset_reader = asset_reader;
        let automation_lease = automation_lease;
        let notification_app = app.global().clone();
        let _finish = battle_notification::BattleFinish {
            run: run.clone(),
            recorder: run_recorder.clone(),
            notify: move |body| battle_notification::show(&notification_app, &task_name, body),
        };
        let emit = |message: &str| emit_automation_status(&app, &run.state, "", message);
        let Some(session) = prepare_automation_session(
            &app,
            server,
            selected_adb_serial,
            &automation_lease,
            &debug::DebugSidecar(debug_sidecar.clone()),
            &run.cancel,
            StartupFeedback {
                scope: "runner",
                progress: &emit,
                failed: &|message| fail_automation_start(&run, message, emit),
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
        else {
            return;
        };
        let plan = BattlePlan {
            config,
            scenes,
            advanced_mode,
            advanced_scenes,
            server,
            auto_battle,
            #[cfg(dev)]
            run_id,
        };
        let resources = BattleResources {
            assets_dir,
            ce_assets_dir,
            mystic_code_item_templates,
            team_check_targets,
            mystic_code_name,
        };
        let runner = Runner::new(
            session, plan, resources, app, run, debug_sidecar, run_recorder,
        );
        runner.run();
    });

    Ok(run_id.to_string())
}

#[tauri::command]
pub(crate) fn get_team_verification(
    handle_state: crate::ProfileState<Mutex<RunnerHandle>>,
) -> Result<Option<TeamVerificationReport>, String> {
    let handle = handle_state.lock().unwrap();
    let run = &handle.current;
    let report = run.team_verification.lock().unwrap().report.clone();
    Ok(report)
}

#[tauri::command]
pub(crate) fn resolve_team_verification(
    run_id: String,
    check_id: u64,
    decision: TeamVerificationDecision,
    handle_state: crate::ProfileState<Mutex<RunnerHandle>>,
) -> Result<(), String> {
    let handle = handle_state.lock().unwrap();
    let run = &handle.current;
    if run.cancel.load(Ordering::Relaxed) || *run.state.lock().unwrap() != RunnerState::Paused {
        return Err("当前没有待处理的编队检查".into());
    }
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
    handle.current.request_stop();
    Ok(())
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
    let run = &handle.current;
    run.stop_after_current.store(true, Ordering::Relaxed);
    Ok(())
}

#[tauri::command]
pub(crate) fn get_automation_status(
    handle_state: crate::ProfileState<Mutex<RunnerHandle>>,
) -> RunnerState {
    let handle = handle_state.lock().unwrap();
    let run = &handle.current;
    let state = run.state.lock().unwrap().clone();
    state
}

mod battle_notification;
mod craft_essence;
mod enhancement;
mod friend_point;
mod lottery_draw;
mod servant_enhancement;
mod startup;
pub(crate) use craft_essence::*;
pub(crate) use enhancement::*;
pub(crate) use friend_point::*;
pub(crate) use lottery_draw::*;
pub(crate) use servant_enhancement::*;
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
            assert_eq!(load_recognition_settings(root).unwrap().support_ce_threshold, art);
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
    fn input_size_for_taps_uses_stream_when_adb_size_missing() {
        assert_eq!(input_size_for_taps(None, (1920, 1080)), (1920, 1080));
    }

    #[test]
    fn input_size_for_taps_prefers_adb_size_with_matching_orientation() {
        assert_eq!(
            input_size_for_taps(Some((2560, 1440)), (1920, 1080)),
            (2560, 1440)
        );
    }

    #[test]
    fn input_size_for_taps_swaps_adb_size_to_match_stream_orientation() {
        let (w, h) = input_size_for_taps(Some((900, 1600)), (1600, 896));
        assert_eq!(
            crate::screen::Point::new(0.5, 0.5).to_physical(w, h),
            (800, 450)
        );
        assert_eq!(
            input_size_for_taps(Some((1080, 1920)), (1920, 1080)),
            (1920, 1080)
        );
    }

    #[test]
    fn stream_mapping_debug_message_reports_mismatched_dimensions() {
        assert_eq!(
            stream_mapping_debug_message("runner", (2560, 1440), (1920, 1080)),
            Some("[runner] using adb input size 2560x1440 with stream frame 1920x1080".to_string())
        );
        assert_eq!(
            stream_mapping_debug_message("runner", (1920, 1080), (1920, 1080)),
            None
        );
    }

    #[test]
    fn scrcpy_stream_start_user_message_recommends_adb_reset_for_offline_device() {
        let error = concat!(
            "start_stream failed: failed to start stream: adb -s 127.0.0.1:5555 push ",
            "/tmp/scrcpy-server.jar /data/local/tmp/scrcpy-server.jar failed (1): ",
            "adb: error: failed to get feature set: device offline"
        );

        assert_eq!(
            scrcpy_stream_start_user_message(error),
            Some(ADB_RESET_USER_MESSAGE)
        );
        assert_eq!(scrcpy_stream_start_user_message("decoder stopped"), None);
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
