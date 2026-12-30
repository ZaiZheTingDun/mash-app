//! MCP tool contracts. Each handler calls a shared Mash domain operation.

use super::{formation, BattleRunPermission};
use crate::commands::automation::{start_battle, BattleStart};
use crate::commands::{catalog, projects};
use crate::runner::{RunnerHandle, RunnerState};
use crate::ProfileApp;
use crate::Server;
use rmcp::handler::server::tool::schema_for_type;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
    ToolAnnotations,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler};
use schemars::JsonSchema;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub(super) struct McpTools {
    app: ProfileApp,
    battle_permission: Arc<BattleRunPermission>,
}

impl McpTools {
    pub(super) fn new(app: ProfileApp, battle_permission: Arc<BattleRunPermission>) -> Self {
        Self {
            app,
            battle_permission,
        }
    }
}

impl ServerHandler for McpTools {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("mash", env!("CARGO_PKG_VERSION")))
            .with_instructions(
                "Build a Mash formation and run a saved project through Mash's battle automation.",
            )
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(Self::list()))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let tools = self.clone();
        let result = tauri::async_runtime::spawn_blocking(move || {
            tools.call(
                &request.name,
                Value::Object(request.arguments.unwrap_or_default()),
            )
        })
        .await
        .map_err(|_| ErrorData::internal_error("Mash tool execution failed", None))?;
        match result {
            Some(Ok(value)) => Ok(CallToolResult::structured(value).into()),
            Some(Err(message)) => {
                Ok(CallToolResult::error(vec![ContentBlock::text(message)]).into())
            }
            None => Err(ErrorData::invalid_params("Unknown Mash tool", None)),
        }
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CatalogQuery {
    kind: CatalogKind,
    /// Names can be searched in Chinese, Japanese or English where available.
    query: Option<String>,
    id: Option<u32>,
    /// Catalog server. Defaults to the active profile's server.
    server: Option<CatalogServer>,
    #[serde(default)]
    offset: usize,
    /// Results per page (default 20; maximum 100).
    limit: Option<usize>,
}

#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
enum CatalogKind {
    Servant,
    CraftEssence,
    MysticCode,
}

#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "UPPERCASE")]
enum CatalogServer {
    Jp,
    Cn,
    Tw,
}

impl From<CatalogServer> for Server {
    fn from(server: CatalogServer) -> Self {
        match server {
            CatalogServer::Jp => Self::Jp,
            CatalogServer::Cn => Self::Cn,
            CatalogServer::Tw => Self::Tw,
        }
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ServantSkillQuery {
    servant_id: u32,
    variant_key: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct NoArguments {}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProjectQuery {
    project_id: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RunQuery {
    run_id: String,
}

impl McpTools {
    fn search_catalog(&self, args: CatalogQuery) -> Result<Value, String> {
        Self::search_catalog_using(
            args,
            || *self.app.state::<Mutex<Server>>().lock().unwrap(),
            |server| catalog::mystic_codes_for_server(&self.app, server),
        )
    }

    fn search_catalog_using(
        args: CatalogQuery,
        profile_server: impl FnOnce() -> Server,
        mystic_codes: impl FnOnce(Server) -> Result<Vec<catalog::MysticCodeInfo>, String>,
    ) -> Result<Value, String> {
        let server = args.server.map(Server::from).unwrap_or_else(profile_server);
        let query = args
            .query
            .as_deref()
            .unwrap_or_default()
            .trim()
            .to_lowercase();
        let matches = |id: u32, names: &[&str]| {
            args.id.is_none_or(|desired| desired == id)
                && (query.is_empty()
                    || query == id.to_string()
                    || names
                        .iter()
                        .any(|name| name.to_lowercase().contains(&query)))
        };
        let limit = args.limit.unwrap_or(20).clamp(1, 100);
        let filter_map = |items: &mut dyn Iterator<Item = Value>| {
            let mut page = items.skip(args.offset).take(limit + 1).collect::<Vec<_>>();
            let next_offset = if page.len() > limit {
                page.pop();
                Some(args.offset.saturating_add(limit))
            } else {
                None
            };
            json!({ "server": server, "items": page, "nextOffset": next_offset })
        };

        Ok(match args.kind {
            CatalogKind::Servant => {
                let entries = catalog::selectable_servants_for_server(server)?;
                filter_map(&mut entries.iter().filter_map(|entry| {
                    let names = [
                        entry.name_cn.as_str(), entry.name_cn_server.as_deref().unwrap_or_default(),
                        entry.name_jp.as_str(), entry.name_en.as_str(),
                        entry.name_tw.as_deref().unwrap_or_default(),
                        entry.name_other.as_deref().unwrap_or_default(), entry.variant_key.as_str()
                    ];
                    matches(entry.id, &names).then(|| {
                        let name = entry.display_name(server);
                        json!({
                            "id": entry.id, "variantKey": entry.variant_key, "name": name,
                            "nameCn": entry.name_cn, "nameJp": entry.name_jp, "nameEn": entry.name_en,
                            "class": entry.class, "rarity": entry.rarity,
                            "noblePhantasmCard": entry.noble_phantasm_card,
                        })
                    })
                }))
            }
            CatalogKind::CraftEssence => {
                let entries = catalog::craft_essences_for_server(server)?;
                filter_map(&mut entries.iter().filter_map(|entry| {
                    matches(entry.id, &[&entry.name]).then(|| {
                        json!({
                            "id": entry.id, "name": entry.name, "rarity": entry.rarity,
                            "category": entry.category,
                        })
                    })
                }))
            }
            CatalogKind::MysticCode => {
                let entries = mystic_codes(server)?;
                filter_map(&mut entries.iter().filter_map(|entry| {
                    matches(entry.id, &[&entry.name]).then(|| {
                        json!({
                            "id": entry.id, "name": entry.name,
                            "skills": entry.skills.iter().map(|skill| json!({
                                "id": skill.id, "slot": skill.slot, "name": skill.name,
                                "targetingMode": skill.targeting_mode,
                            })).collect::<Vec<_>>(),
                        })
                    })
                }))
            }
        })
    }

    fn get_servant_skills(&self, args: ServantSkillQuery) -> Result<Value, String> {
        let targeting = catalog::get_servant_skill_targeting(
            self.app.clone(),
            args.servant_id,
            args.variant_key.clone(),
        );
        let selections = catalog::get_servant_skill_selection(
            self.app.clone(),
            args.servant_id,
            args.variant_key,
        );
        let targeting = targeting?;
        let (selections, warning) = match selections {
            Ok(entries) => (entries, None),
            Err(_) => (Vec::new(), Some("技能选项资料不可用")),
        };
        Ok(json!({ "targeting": targeting, "selections": selections, "warning": warning }))
    }

    fn list_projects(&self, _: NoArguments) -> Result<Value, String> {
        let projects = projects::list_projects(self.app.clone())?;
        Ok(
            json!({ "projects": projects.into_iter().map(|project| json!({
            "projectId": project.id, "name": project.name, "advancedMode": project.advanced_mode,
        })).collect::<Vec<_>>() }),
        )
    }

    fn get_project(&self, args: ProjectQuery) -> Result<Value, String> {
        encode(projects::read_config_snapshot(&self.app, &args.project_id)?)
    }

    fn validate_formation(&self, draft: formation::FormationDraft) -> Result<Value, String> {
        encode(formation::validate(&self.app, draft)?)
    }

    fn create_formation(&self, draft: formation::FormationDraft) -> Result<Value, String> {
        let validated = formation::validate(&self.app, draft)?;
        let project = projects::save_new_config(&self.app, validated.config)?;
        Ok(json!({ "projectId": project.id, "name": project.name, "warnings": validated.warnings }))
    }

    fn start_battle_run(&self, args: ProjectQuery) -> Result<Value, String> {
        let run_id = self.battle_permission.start(|| {
            start_battle(
                &self.app,
                BattleStart::Mcp {
                    project_id: args.project_id,
                },
            )
        })?;
        Ok(json!({ "runId": run_id, "status": "starting" }))
    }

    fn get_battle_run(&self, args: RunQuery) -> Result<Value, String> {
        let state = self.app.state::<Mutex<RunnerHandle>>();
        let handle = state.lock().map_err(|error| error.to_string())?;
        run_snapshot(&handle, &args.run_id, false)
    }

    fn stop_battle_run(&self, args: RunQuery) -> Result<Value, String> {
        let state = self.app.state::<Mutex<RunnerHandle>>();
        let handle = state.lock().map_err(|error| error.to_string())?;
        run_snapshot(&handle, &args.run_id, true)
    }
}

fn run_snapshot(handle: &RunnerHandle, run_id: &str, stop: bool) -> Result<Value, String> {
    let not_found = || "未找到此 MCP 战斗任务".to_string();
    let run = handle.latest_mcp.as_ref().ok_or_else(not_found)?;
    if stop
        && !handle
            .current
            .as_ref()
            .is_some_and(|current| Arc::ptr_eq(run, current))
    {
        return Err(not_found());
    }
    let verification = run
        .team_verification
        .lock()
        .map_err(|error| error.to_string())?;
    if verification.run_id() != run_id {
        return Err(not_found());
    }
    let check = verification.report.clone();
    drop(verification);
    let state = run.state.lock().map_err(|error| error.to_string())?;
    let progress = run.progress.lock().map_err(|error| error.to_string())?;
    let active = state.is_active();
    if stop && active {
        // The snapshot already holds the state lock used by worker_started.
        run.control.request_stop();
    }
    let status = if *state == RunnerState::Idle {
        "stopped"
    } else {
        state.status()
    };
    let error = match &*state {
        RunnerState::Error { message } => Some(message),
        _ => None,
    };
    Ok(json!({
        "runId": run_id, "status": status, "progress": *progress, "error": error,
        "stopRequested": active && run.control.is_cancelled(),
        "teamVerification": if state.awaiting_decision() { check } else { None },
    }))
}

fn encode(value: impl Serialize) -> Result<Value, String> {
    serde_json::to_value(value).map_err(|error| error.to_string())
}

fn definition<T: JsonSchema + 'static>(
    name: &'static str,
    description: &'static str,
    read_only: bool,
    destructive: bool,
) -> Tool {
    Tool::new(name, description, schema_for_type::<T>()).with_annotations(
        ToolAnnotations::new()
            .read_only(read_only)
            .destructive(destructive)
            .open_world(false),
    )
}

fn decode<T: DeserializeOwned>(arguments: Value) -> Result<T, String> {
    serde_json::from_value(arguments).map_err(|error| format!("无效的工具参数：{error}"))
}

macro_rules! register_tools {
    ($( $handler:ident ($args:ty, $read_only:literal, $destructive:literal) => $description:literal ),+ $(,)?) => {
        impl McpTools {
            fn list() -> Vec<Tool> {
                vec![$(definition::<$args>(
                    stringify!($handler), $description, $read_only, $destructive,
                )),+]
            }

            fn call(&self, name: &str, arguments: Value) -> Option<Result<Value, String>> {
                match name {
                    $(
                        stringify!($handler) => {
                            Some(decode::<$args>(arguments).and_then(|args| self.$handler(args)))
                        }
                    )+
                    _ => None,
                }
            }
        }
    };
}

register_tools! {
    search_catalog(CatalogQuery, true, false) =>
        "Search the installed Mash servant, craft essence or Mystic Code catalogs by name or ID. Localized catalog entries do not establish ownership or release availability.",
    get_servant_skills(ServantSkillQuery, true, false) =>
        "Read skill slot targeting requirements and selection options for a specific servant variant returned by search_catalog.",
    list_projects(NoArguments, true, false) =>
        "List the saved Mash formations and distinguish ordinary and advanced configurations.",
    get_project(ProjectQuery, true, false) =>
        "Read a saved formation and its wave/turn commands without modifying it.",
    validate_formation(formation::FormationDraft, true, false) =>
        "Preview and validate a new ordinary formation and its ordered turns without saving. Slots and skills are one-based. Skill selection indices are zero-based.",
    create_formation(formation::FormationDraft, false, false) =>
        "Validate and save a new ordinary Mash formation and its commands. Returns its new project ID.",
    start_battle_run(ProjectQuery, false, true) =>
        "Run a saved ordinary or Grand battle project using Mash's current device connection. Requires the local run permission to be enabled when called. Uses the current in-game quest and follows the saved repeat, AP recovery (including Saint Quartz if configured), and stop settings. Returns a run ID before device setup completes.",
    get_battle_run(RunQuery, true, false) =>
        "Read the status, result, progress or pending lineup verification for the latest MCP-started battle, even after starting a desktop battle. The result is retained for the Mash app session.",
    stop_battle_run(RunQuery, false, true) =>
        "Request cancellation of the current MCP-started battle by run ID. Poll get_battle_run for the final status.",
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner::{BattleRunHandle, BattleSource};

    #[test]
    fn tw_query_resolves_untranslated_forms_without_changing_the_profile() {
        let query = json!({"kind":"servant","server":"TW","id":444});
        let result = McpTools::search_catalog_using(
            serde_json::from_value(query).unwrap(),
            || Server::Jp,
            |_| unreachable!(),
        ).unwrap();
        assert_eq!(result["server"], "TW");
        assert_eq!(result["items"][1]["variantKey"], "444:2");
        assert_eq!(result["items"][1]["name"], "奥尔加玛丽·阿尼姆斯菲亚");
    }

    #[test]
    fn mystic_code_search_uses_the_same_server_for_loading_and_labelling() {
        for (profile, requested, server, name) in [
            (Server::Jp, Some("TW"), "TW", "繁体字服禮裝"),
            (Server::Tw, Some("JP"), "JP", "日本の礼装"),
            (Server::Tw, None, "TW", "繁体字服禮裝"),
        ] {
            let mut query = json!({ "kind": "mysticCode", "id": 470 });
            if let Some(requested) = requested {
                query["server"] = json!(requested);
            }
            let result = McpTools::search_catalog_using(
                serde_json::from_value(query).unwrap(),
                || profile,
                |server| {
                    let name = match server {
                        Server::Jp => "日本の礼装",
                        Server::Cn => "国服礼装",
                        Server::Tw => "繁体字服禮裝",
                    };
                    Ok(vec![catalog::MysticCodeInfo {
                        id: 470,
                        name: name.into(),
                        item_male_path: None,
                        item_female_path: None,
                        master_figure_male_path: None,
                        master_figure_female_path: None,
                        master_face_male_path: None,
                        master_face_female_path: None,
                        skills: vec![],
                    }])
                },
            )
            .unwrap();
            assert_eq!(result["server"], server);
            assert_eq!(result["items"][0]["name"], name);
        }
    }

    #[test]
    fn mcp_stop_during_startup_prevents_the_worker_from_entering_running() {
        let id = uuid::Uuid::new_v4();
        let run = Arc::new(BattleRunHandle::for_test(id, RunnerState::Starting, None));
        let mut handle = RunnerHandle::new_idle();
        handle.replace_current(run.clone(), BattleSource::Mcp);

        std::thread::scope(|scope| {
            // Hold the snapshot after it locks the starting state, before it sets cancel.
            let progress = run.progress.lock().unwrap();
            let stop = scope.spawn(|| run_snapshot(&handle, &id.to_string(), true).unwrap());
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while run.state.try_lock().is_ok() {
                assert!(std::time::Instant::now() < deadline);
                std::thread::yield_now();
            }
            let worker = scope.spawn(|| run.worker_started());
            drop(progress);
            let snapshot = stop.join().unwrap();
            assert_eq!(snapshot["status"], "starting");
            assert_eq!(snapshot["stopRequested"], true);
            assert!(!worker.join().unwrap());
            assert_eq!(*run.state.lock().unwrap(), RunnerState::Idle);
        });
    }

    #[test]
    fn mcp_can_stop_its_desktop_paused_run_without_resuming_it() {
        use crate::automation_control::{ControlError, WaitEvent};
        use crate::automation_protocol::{ControlPublisher, ErrorCode, Phase};
        use crate::device_operation::AutomationKind;
        use crate::runner::RunnerLifecycleEvent;

        let id = uuid::Uuid::new_v4();
        let run = Arc::new(BattleRunHandle::for_test(id, RunnerState::Running, None));
        let mut handle = RunnerHandle::new_idle();
        handle.replace_current(run.clone(), BattleSource::Mcp);
        let publisher = ControlPublisher::default();
        let _guard = publisher.register(AutomationKind::Battle, id, &run.control);
        let target = publisher.snapshot().active.unwrap();
        let mut changes = publisher.take_receiver().unwrap();
        let sample = |paused| {
            let state = run.state.lock().unwrap();
            publisher
                .sample(&target, id, state.control_lifecycle(), &run.control, paused)
                .map(|snapshot| snapshot.active.unwrap().phase)
        };
        run.set_paused(true).unwrap();
        let id = id.to_string();
        let result = run
            .control
            .wait_observed(std::time::Duration::ZERO, |event| {
                assert_eq!(event, WaitEvent::Paused);
                assert!(
                    run.transition_lifecycle(RunnerLifecycleEvent::PauseEntered)
                        .accepted
                );
                assert_eq!(sample(None), Ok(Phase::Paused));
                changes.try_recv().unwrap(); // Only observe the MCP stop below.
                let snapshot = run_snapshot(&handle, &id, true).unwrap();
                assert_eq!(changes.try_recv(), Ok(()));
                assert_eq!(sample(None), Ok(Phase::Stopping));
                assert_eq!(sample(Some(false)), Err(ErrorCode::Stopping));
                assert_eq!(snapshot["status"], "paused");
                assert_eq!(snapshot["stopRequested"], true);
                assert!(snapshot["teamVerification"].is_null());
                None
            });
        assert_eq!(result, Err(ControlError::Cancelled));
        assert!(
            run.transition_lifecycle(RunnerLifecycleEvent::StopRequested)
                .accepted
        );
        let stopped = run_snapshot(&handle, &id, false).unwrap();
        assert_eq!(stopped["status"], "stopped");
        assert_eq!(stopped["stopRequested"], false);
    }

    #[test]
    fn stale_or_desktop_runs_cannot_be_cancelled_from_mcp() {
        let mut runner = RunnerHandle::new_idle();
        assert!(run_snapshot(&runner, "no-task", false).is_err());
        assert!(run_snapshot(&runner, "no-task", true).is_err());
        let run_id = uuid::Uuid::new_v4();
        let run = Arc::new(BattleRunHandle::for_test(
            run_id,
            RunnerState::Running,
            None,
        ));
        let run_id = run_id.to_string();
        runner.replace_current(run.clone(), BattleSource::Battle);
        assert!(run_snapshot(&runner, &run_id, true).is_err());

        runner.replace_current(run.clone(), BattleSource::Mcp);
        assert!(run_snapshot(&runner, "another-run", true).is_err());
        assert!(!run.control.is_cancelled());

        let stopping = run_snapshot(&runner, &run_id, true).unwrap();
        assert_eq!(stopping["status"], "running");
        assert_eq!(stopping["stopRequested"], true);
        *run.state.lock().unwrap() = RunnerState::Idle;
        let stopped = run_snapshot(&runner, &run_id, false).unwrap();
        assert_eq!(stopped["status"], "stopped");
        assert_eq!(stopped["stopRequested"], false);
    }

    #[test]
    fn desktop_runs_preserve_the_latest_mcp_result_until_another_mcp_start() {
        let mut runner = RunnerHandle::new_idle();
        let mcp_id = uuid::Uuid::new_v4();
        let mcp_run = Arc::new(BattleRunHandle::for_test(
            mcp_id,
            RunnerState::Starting,
            Some(3),
        ));
        runner.replace_current(mcp_run.clone(), BattleSource::Mcp);

        *mcp_run.state.lock().unwrap() = RunnerState::Error {
            message: "任务中止".into(),
        };
        mcp_run.progress.lock().unwrap().completed_runs = 2;
        let expected = run_snapshot(&runner, &mcp_id.to_string(), false).unwrap();
        assert_eq!(expected["status"], "error");
        assert_eq!(expected["error"], "任务中止");
        assert_eq!(
            expected["progress"],
            json!({
                "completedRuns": 2, "maxRuns": 3,
                "apRecoveryUsage": { "gold": 0, "silver": 0, "bronze": 0, "copper": 0, "rainbow": 0 }
            })
        );
        assert!(expected.get("battleRevision").is_none());
        assert!(expected.get("source").is_none());

        let desktop_id = uuid::Uuid::new_v4();
        let desktop = Arc::new(BattleRunHandle::for_test(
            desktop_id,
            RunnerState::Running,
            None,
        ));
        runner.replace_current(desktop.clone(), BattleSource::Battle);
        assert_eq!(
            run_snapshot(&runner, &mcp_id.to_string(), false).unwrap(),
            expected
        );
        assert!(run_snapshot(&runner, &mcp_id.to_string(), true).is_err());
        assert!(run_snapshot(&runner, &desktop_id.to_string(), false).is_err());
        assert!(run_snapshot(&runner, &desktop_id.to_string(), true).is_err());
        assert!(!desktop.control.is_cancelled());

        let next_id = uuid::Uuid::new_v4();
        runner.replace_current(
            Arc::new(BattleRunHandle::for_test(
                next_id,
                RunnerState::Starting,
                None,
            )),
            BattleSource::Mcp,
        );
        assert!(run_snapshot(&runner, &mcp_id.to_string(), false).is_err());
        let next = run_snapshot(&runner, &next_id.to_string(), false).unwrap();
        assert_eq!(next["status"], "starting");
        assert_eq!(next["progress"].get("maxRuns"), Some(&Value::Null));
    }
}
