use super::*;
use std::collections::HashSet;

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RecentBattleProjects {
    limit: usize,
    project_ids: Vec<String>,
}

impl AppUiSettings {
    fn recent_limit(&self) -> usize {
        self.recent_battle_project_limit.unwrap_or(5)
    }

    fn forget_battle_project(&mut self, id: &str) {
        self.recent_battle_project_ids.retain(|entry| entry != id);
    }

    fn record_battle_project(&mut self, id: &str) {
        self.forget_battle_project(id);
        self.recent_battle_project_ids.insert(0, id.to_owned());
    }

    fn recent_projects(&self, mut available: HashSet<String>) -> RecentBattleProjects {
        let limit = self.recent_limit();
        let project_ids = self
            .recent_battle_project_ids
            .iter()
            .filter(|id| available.remove(*id))
            .take(limit)
            .cloned()
            .collect();
        RecentBattleProjects { limit, project_ids }
    }
}

pub(crate) fn record_recent_battle_project(app: &crate::ProfileApp, id: &str) {
    record_recent_battle_project_at(
        &app_ui_settings_path(app),
        app.state::<Mutex<AppUiSettings>>().inner(),
        id,
    );
}

pub(crate) fn record_recent_battle_project_at(path: &Path, state: &Mutex<AppUiSettings>, id: &str) {
    if let Err(error) =
        save_recent_battle_project(state, id, |next| write_app_ui_settings_to_path(path, next))
    {
        eprintln!("[recent-battle] {error}");
    }
}

fn save_recent_battle_project(
    state: &Mutex<AppUiSettings>,
    id: &str,
    write: impl FnOnce(&AppUiSettings) -> Result<(), String>,
) -> Result<(), String> {
    update_app_ui_settings_if(
        state,
        |before, next| {
            next.record_battle_project(id);
            before.recent_battle_project_ids != next.recent_battle_project_ids
        },
        write,
    )?;
    Ok(())
}

pub(super) fn remove_recent_battle_project(app: &crate::ProfileApp, id: &str) {
    let state = app.state::<Mutex<AppUiSettings>>();
    if let Err(error) = update_app_ui_settings(app, state.inner(), |s| s.forget_battle_project(id))
    {
        eprintln!("[recent-battle] {error}");
    }
}

#[tauri::command]
pub(crate) fn get_recent_battle_projects(
    state: crate::ProfileState<Mutex<AppUiSettings>>,
    available_project_ids: HashSet<String>,
) -> Result<RecentBattleProjects, String> {
    let settings = state.lock().map_err(|error| error.to_string())?;
    Ok(settings.recent_projects(available_project_ids))
}

#[tauri::command]
pub(crate) async fn set_recent_battle_project_limit(
    app: crate::ProfileApp,
    state: crate::ProfileState<Mutex<AppUiSettings>>,
    limit: usize,
) -> Result<usize, String> {
    save_recent_limit(
        app.state::<ProfileWork>().inner(),
        &app_ui_settings_path(&app),
        state.inner(),
        limit,
    )
}

fn save_recent_limit(
    work: &ProfileWork,
    path: &Path,
    state: &Mutex<AppUiSettings>,
    limit: usize,
) -> Result<usize, String> {
    let _lease = work.reserve_io()?;
    let saved = update_app_ui_settings_at(path, state, |settings| {
        settings.recent_battle_project_limit = Some(limit);
    })?;
    Ok(saved.recent_limit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_battle_limit_save_drains_before_profile_close_and_releases_on_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app_ui_settings.json");
        let work = ProfileWork::default();
        let state = Mutex::new(AppUiSettings::default());
        std::thread::scope(|scope| {
            let guard = state.lock().unwrap();
            let saving = scope.spawn(|| save_recent_limit(&work, &path, &state, 2));
            let deadline = Instant::now() + Duration::from_secs(5);
            while !work.is_busy() {
                assert!(Instant::now() < deadline);
                std::thread::yield_now();
            }
            work.set_closing(true);
            assert!(work.is_busy());
            drop(guard);
            assert_eq!(saving.join().unwrap().unwrap(), 2);
        });
        assert!(!work.is_busy());
        assert!(save_recent_limit(&work, &path, &state, 0).is_err());
        assert_eq!(
            read_app_ui_settings_from_path(&path)
                .unwrap()
                .recent_limit(),
            2
        );
        work.set_closing(false);
        // Only team order skips unchanged writes. Saving a setting still
        // reports a failed write even if the existing value was selected.
        assert!(save_recent_limit(&work, dir.path(), &state, 2).is_err());
        assert!(save_recent_limit(&work, dir.path(), &state, 0).is_err());
        assert!(!work.is_busy());
        assert_eq!(state.lock().unwrap().recent_limit(), 2);
        assert_eq!(save_recent_limit(&work, &path, &state, 0).unwrap(), 0);
    }

    #[test]
    fn recent_battle_reopens_after_hidden_start_and_import_in_the_original_profile() {
        use crate::runner::{BattleRunHandle, RunConfig, RunnerState};
        let profile = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let path = profile.path().join("app_ui_settings.json");
        let state = Mutex::new(AppUiSettings::default());
        let a = new_project("甲".into(), false, GrandClass::Saber);
        let b = new_project("乙".into(), false, GrandClass::Saber);
        let available = || HashSet::from([a.id.clone(), b.id.clone()]);
        let start = |project| {
            let run = BattleRunHandle::for_test(uuid::Uuid::new_v4(), RunnerState::Starting, None);
            assert!(run.begin_battle_worker(
                &RunConfig::from_project(project),
                None,
                |id| record_recent_battle_project_at(&path, &state, id),
                || {},
                |_| {},
            ));
        };
        start(&a);
        assert_eq!(
            state
                .lock()
                .unwrap()
                .recent_projects(available())
                .project_ids,
            [a.id.clone()]
        );
        update_app_ui_settings_at(&path, &state, |s| s.recent_battle_project_limit = Some(0))
            .unwrap();
        start(&b);
        assert!(state
            .lock()
            .unwrap()
            .recent_projects(available())
            .project_ids
            .is_empty());

        let imported = import_commit::commit_config_import(
            profile.path(),
            vec![ConfigExportEntry {
                project: a.clone(),
                battle_scenes: vec![],
                advanced_battle_scenes: vec![],
            }],
            None,
        )
        .unwrap();
        let imported_id = imported.imported_projects[0].id.clone();
        update_app_ui_settings_at(&path, &state, |s| {
            s.active_project_id = Some(imported_id.clone())
        })
        .unwrap();
        let fresh =
            read_app_ui_settings_from_path(&other.path().join("app_ui_settings.json")).unwrap();
        assert!(fresh.recent_projects(available()).project_ids.is_empty());
        let reopened = Mutex::new(read_app_ui_settings_from_path(&path).unwrap());
        assert_eq!(reopened.lock().unwrap().recent_limit(), 0);
        let saved = update_app_ui_settings_at(&path, &reopened, |s| {
            s.recent_battle_project_limit = Some(5)
        })
        .unwrap();
        let mut ids = available();
        ids.insert(imported_id);
        assert_eq!(saved.recent_projects(ids).project_ids, [b.id, a.id]);
    }

    #[test]
    fn recent_battle_only_saves_changes_to_the_whole_order_including_hidden_duplicates() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app_ui_settings.json");
        let state = Mutex::new(AppUiSettings {
            recent_battle_project_limit: Some(0),
            ..Default::default()
        });
        let mut writes = 0;
        for (id, expected, order) in [
            ("甲", 1, vec!["甲"]),
            ("甲", 1, vec!["甲"]),
            ("乙", 2, vec!["乙", "甲"]),
            ("甲", 3, vec!["甲", "乙"]),
            ("甲", 3, vec!["甲", "乙"]),
        ] {
            save_recent_battle_project(&state, id, |next| {
                writes += 1;
                write_app_ui_settings_to_path(&path, next)
            })
            .unwrap();
            assert_eq!(writes, expected);
            let saved = read_app_ui_settings_from_path(&path).unwrap();
            assert_eq!(saved.recent_battle_project_ids, order);
            assert_eq!(saved.recent_limit(), 0);
        }

        // Old settings can include a duplicate below an already matching head.
        update_app_ui_settings_at(&path, &state, |s| {
            s.recent_battle_project_ids.push("甲".into())
        })
        .unwrap();
        save_recent_battle_project(&state, "甲", |next| {
            writes += 1;
            write_app_ui_settings_to_path(&path, next)
        })
        .unwrap();
        assert_eq!(writes, 4);
        assert_eq!(
            read_app_ui_settings_from_path(&path)
                .unwrap()
                .recent_battle_project_ids,
            ["甲", "乙"]
        );
    }

    #[test]
    fn recent_battle_failed_write_leaves_memory_and_disk_unchanged_for_retry() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app_ui_settings.json");
        let state = Mutex::new(AppUiSettings::default());
        record_recent_battle_project_at(&path, &state, "甲");
        let mut attempts = 0;
        let mut record = || {
            save_recent_battle_project(&state, "乙", |next| {
                attempts += 1;
                if attempts == 1 {
                    return Err("磁盘写入失败".into());
                }
                write_app_ui_settings_to_path(&path, next)
            })
        };
        assert!(record().is_err());
        assert_eq!(state.lock().unwrap().recent_battle_project_ids, ["甲"]);
        assert_eq!(
            read_app_ui_settings_from_path(&path)
                .unwrap()
                .recent_battle_project_ids,
            ["甲"]
        );
        record().unwrap();
        record().unwrap();
        assert_eq!(attempts, 2);
        assert_eq!(
            state.lock().unwrap().recent_battle_project_ids,
            ["乙", "甲"]
        );
        assert_eq!(
            read_app_ui_settings_from_path(&path)
                .unwrap()
                .recent_battle_project_ids,
            ["乙", "甲"]
        );
    }

    #[test]
    fn recent_battle_filters_deleted_and_duplicate_ids_before_limiting() {
        let mut settings = AppUiSettings::default();
        for id in ["c", "a", "b", "a"] {
            settings.record_battle_project(id);
        }
        assert_eq!(settings.recent_battle_project_ids, ["a", "b", "c"]);
        settings.recent_battle_project_limit = Some(2);
        settings.recent_battle_project_ids.insert(1, "b".into());
        let visible = settings.recent_projects(HashSet::from(["b".into(), "c".into()]));
        assert_eq!(visible.project_ids, ["b", "c"]);
        settings.forget_battle_project("b");
        assert_eq!(settings.recent_battle_project_ids, ["a", "c"]);
    }

    #[test]
    fn recent_battle_limit_only_changes_visibility_and_failed_save_preserves_state() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app_ui_settings.json");
        let state = Mutex::new(AppUiSettings::default());
        let available = || HashSet::from(["a".into(), "b".into(), "c".into()]);
        update_app_ui_settings_at(&path, &state, |s| {
            s.record_battle_project("a");
            s.record_battle_project("b");
        })
        .unwrap();
        let work = ProfileWork::default();
        for (limit, expected) in [(1, vec!["b"]), (0, vec![]), (3, vec!["c", "b", "a"])] {
            assert_eq!(
                save_recent_limit(&work, &path, &state, limit).unwrap(),
                limit
            );
            if limit == 0 {
                record_recent_battle_project_at(&path, &state, "c");
            }
            let saved = read_app_ui_settings_from_path(&path).unwrap();
            let result = serde_json::to_value(saved.recent_projects(available())).unwrap();
            assert_eq!(
                result,
                serde_json::json!({"limit": limit, "projectIds": expected})
            );
        }
    }

    #[test]
    fn recent_battle_settings_survive_reopening_only_their_own_profile() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let path = a.path().join("app_ui_settings.json");
        fs::write(&path, r#"{"theme":"dark","activeProjectId":"selected"}"#).unwrap();
        let legacy = read_app_ui_settings_from_path(&path).unwrap();
        assert_eq!(legacy.recent_limit(), 5);
        assert!(legacy.recent_battle_project_ids.is_empty());
        update_app_ui_settings_at(&path, &Mutex::new(legacy), |settings| {
            settings.recent_battle_project_ids = vec!["b".into(), "a".into()];
            settings.recent_battle_project_limit = Some(2);
        })
        .unwrap();
        let other = b.path().join("app_ui_settings.json");
        let fresh = read_app_ui_settings_from_path(&other).unwrap();
        assert_eq!(fresh.recent_limit(), 5);
        assert!(fresh.recent_battle_project_ids.is_empty());
        update_app_ui_settings_at(&other, &Mutex::new(fresh), |s| {
            s.recent_battle_project_limit = Some(0);
        })
        .unwrap();
        assert_eq!(
            read_app_ui_settings_from_path(&other)
                .unwrap()
                .recent_limit(),
            0
        );
        let saved = read_app_ui_settings_from_path(&path).unwrap();
        assert_eq!(saved.recent_limit(), 2);
        assert_eq!(saved.recent_battle_project_ids, ["b", "a"]);
        assert_eq!(saved.theme.as_deref(), Some("dark"));
        assert_eq!(saved.active_project_id.as_deref(), Some("selected"));
    }
}
