use crate::storage::{create_json_atomic, open_lock_file, read_json_or_default, write_json_atomic};
use crate::Server;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::Emitter;
use uuid::Uuid;

#[cfg(test)]
mod acceptance;
pub(crate) mod debug_preferences;
pub(crate) mod instance;
pub(crate) mod recovery;
pub(crate) mod runtime;
pub(crate) mod shared_resources;
pub(crate) mod shutdown;
pub(crate) mod windows;

pub(crate) const STARTUP_LOCK_FILE: &str = ".profile-startup.lock";
const PROFILES_CHANGED: &str = "profiles-changed";

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Profile {
    pub(crate) id: Uuid,
    pub(crate) name: String,
    pub(crate) server: Server,
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProfileList {
    profiles: Vec<Profile>,
    #[serde(default)]
    legacy_profile_id: Option<Uuid>,
}

pub(crate) struct Profiles {
    path: PathBuf,
}

pub(crate) struct ProfileDataRoot(pub(crate) PathBuf);

pub(crate) fn prepare_startup(
    root: &Path,
) -> Result<(Profiles, crate::paths::StartupMigrationStatus), String> {
    let lock = open_lock_file(&root.join(STARTUP_LOCK_FILE))
        .map_err(|error| format!("打开账号初始化锁失败：{error}"))?;
    lock.lock()
        .map_err(|error| format!("锁定账号初始化失败：{error}"))?;
    let migration = crate::paths::migrate_legacy_app_data(root)
        .map_err(|error| format!("旧版 Mash 数据迁移失败，请处理错误后重新启动。{error}"))?;
    let server = if root.join("profiles.json").exists() {
        Server::default()
    } else {
        crate::load_server_setting_from_root(root, Server::default())?
    };
    let profiles = Profiles::load(root, initial_profile_name(root), server)?;
    Ok((profiles, migration))
}

pub(crate) fn stored_name(root: &Path, id: Uuid) -> Option<String> {
    let profiles = Profiles {
        path: root.join("profiles.json"),
    };
    profiles.find(id).ok().map(|profile| profile.name)
}

pub(crate) fn initial_profile_name(root: &Path) -> &'static str {
    if [
        "projects.json",
        "projects",
        "server_settings.json",
        "adb_settings.json",
        "device_connection.json",
        "packet-capture",
    ]
    .iter()
    .any(|entry| root.join(entry).exists())
    {
        "原有配置"
    } else {
        "默认配置"
    }
}

impl Profiles {
    pub(crate) fn load(
        root: &Path,
        initial_name: &str,
        initial_server: Server,
    ) -> Result<Self, String> {
        let path = root.join("profiles.json");
        if !path.exists() {
            let id = Uuid::new_v4();
            create_json_atomic(
                &path,
                &ProfileList {
                    profiles: vec![Profile {
                        id,
                        name: initial_name.into(),
                        server: initial_server,
                    }],
                    legacy_profile_id: Some(id),
                },
                "账号配置列表",
            )?;
        }
        let profiles = Self { path };
        profiles.default_profile()?;
        Ok(profiles)
    }

    fn read(&self) -> Result<ProfileList, String> {
        let mut list: ProfileList = read_json_or_default(&self.path, "账号配置列表")?;
        // Registries written before deletion always kept the original profile first.
        if list.legacy_profile_id.is_none() {
            list.legacy_profile_id = list.profiles.first().map(|profile| profile.id);
        }
        Ok(list)
    }

    pub(crate) fn list(&self) -> Result<Vec<Profile>, String> {
        Ok(self.read()?.profiles)
    }

    pub(crate) fn legacy_profile_id(&self) -> Result<Option<Uuid>, String> {
        Ok(self.read()?.legacy_profile_id)
    }

    pub(crate) fn default_profile(&self) -> Result<Profile, String> {
        self.list()?
            .into_iter()
            .next()
            .ok_or_else(|| "缺少默认账号配置".into())
    }

    pub(crate) fn find(&self, id: Uuid) -> Result<Profile, String> {
        self.list()?
            .into_iter()
            .find(|profile| profile.id == id)
            .ok_or_else(|| "找不到该账号配置".into())
    }

    pub(crate) fn data_root(&self, id: Uuid) -> Result<ProfileDataRoot, String> {
        let list = self.read()?;
        if !list.profiles.iter().any(|profile| profile.id == id) {
            return Err("找不到该账号配置".into());
        }
        let root = self.data_path(id, list.legacy_profile_id);
        std::fs::create_dir_all(&root).map_err(|error| format!("创建账号配置目录失败：{error}"))?;
        Ok(ProfileDataRoot(root))
    }

    pub(crate) fn storage_roots(&self) -> Result<Vec<(Uuid, PathBuf)>, String> {
        let list = self.read()?;
        Ok(list
            .profiles
            .into_iter()
            .map(|profile| {
                (
                    profile.id,
                    self.data_path(profile.id, list.legacy_profile_id),
                )
            })
            .collect())
    }

    fn data_path(&self, id: Uuid, legacy_profile_id: Option<Uuid>) -> PathBuf {
        let shared = self
            .path
            .parent()
            .expect("profile list is inside the app data directory");
        // The original profile owns the existing files in place. This avoids
        // copying credentials or relocating a potentially large capture history.
        if Some(id) == legacy_profile_id {
            shared.to_path_buf()
        } else {
            shared.join("profiles").join(id.to_string()).join("data")
        }
    }

    fn summaries(&self) -> Result<Vec<Profile>, String> {
        let mut list = self.read()?;
        for profile in &mut list.profiles {
            let root = self.data_path(profile.id, list.legacy_profile_id);
            match crate::load_server_setting_from_root(&root, profile.server) {
                Ok(server) => profile.server = server,
                Err(error) => eprintln!("[profile] {error}"),
            }
        }
        Ok(list.profiles)
    }

    pub(crate) fn create(&self, name: String, server: Server) -> Result<Profile, String> {
        let profile = Profile {
            id: Uuid::new_v4(),
            name: profile_name(name)?,
            server,
        };
        self.update(|list| {
            ensure_unique_name(&list.profiles, &profile.name, None)?;
            list.profiles.push(profile.clone());
            Ok(profile)
        })
    }

    pub(crate) fn rename(&self, id: Uuid, name: String) -> Result<Profile, String> {
        let name = profile_name(name)?;
        self.update(|list| {
            ensure_unique_name(&list.profiles, &name, Some(id))?;
            let profile = list
                .profiles
                .iter_mut()
                .find(|entry| entry.id == id)
                .ok_or("找不到该账号配置")?;
            profile.name = name;
            Ok(profile.clone())
        })
    }

    fn delete(&self, id: Uuid, confirmation: &str) -> Result<(), String> {
        self.update(|list| {
            let index = list
                .profiles
                .iter()
                .position(|profile| profile.id == id)
                .ok_or("找不到该账号配置")?;
            if list.profiles[index].name != confirmation {
                return Err("输入的名称与当前账号配置不一致".into());
            }
            if list.profiles.len() == 1 {
                return Err("至少保留一个账号配置".into());
            }
            list.profiles.remove(index);
            Ok(())
        })
    }

    fn update<T>(
        &self,
        edit: impl FnOnce(&mut ProfileList) -> Result<T, String>,
    ) -> Result<T, String> {
        let lock = open_lock_file(&self.path.with_extension("lock"))
            .map_err(|error| format!("打开账号配置锁失败：{error}"))?;
        lock.lock()
            .map_err(|error| format!("锁定账号配置失败：{error}"))?;
        let mut list = self.read()?;
        let result = edit(&mut list)?;
        write_json_atomic(&self.path, &list, "账号配置列表")?;
        Ok(result)
    }
}

fn profile_name(name: String) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("请输入账号配置名称".into());
    }
    Ok(name.into())
}

fn ensure_unique_name(
    profiles: &[Profile],
    name: &str,
    except: Option<Uuid>,
) -> Result<(), String> {
    if profiles
        .iter()
        .any(|profile| Some(profile.id) != except && profile.name == name)
    {
        return Err("已存在同名账号配置".into());
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn list_profiles(profiles: tauri::State<'_, Profiles>) -> Result<Vec<Profile>, String> {
    profiles.summaries()
}

#[tauri::command]
pub(crate) fn create_profile(
    app: tauri::AppHandle,
    profiles: tauri::State<'_, Profiles>,
    name: String,
    server: Server,
) -> Result<Profile, String> {
    let profile = profiles.create(name, server)?;
    let _ = app.emit(PROFILES_CHANGED, ());
    Ok(profile)
}

#[tauri::command]
pub(crate) fn rename_profile(
    app: tauri::AppHandle,
    profiles: tauri::State<'_, Profiles>,
    id: Uuid,
    name: String,
) -> Result<Profile, String> {
    let profile = profiles.rename(id, name)?;
    windows::refresh_title(&app, id);
    let _ = app.emit(PROFILES_CHANGED, ());
    Ok(profile)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_start_retries_legacy_migration_before_creating_the_account_list() {
        let parent = tempfile::tempdir().unwrap();
        let current = parent.path().join("com.xiaotongx.mash");
        let legacy = parent.path().join("com.mash.app");
        std::fs::create_dir(&legacy).unwrap();
        std::fs::write(legacy.join("projects.json"), b"[]").unwrap();
        // An empty destination directory passes the data check but blocks copying the file.
        std::fs::create_dir_all(current.join("projects.json")).unwrap();

        assert!(prepare_startup(&current).is_err());
        assert!(!current.join("profiles.json").exists());

        std::fs::remove_dir(current.join("projects.json")).unwrap();
        let (profiles, migration) = prepare_startup(&current).unwrap();
        assert!(migration.migrated);
        assert_eq!(profiles.default_profile().unwrap().name, "原有配置");
        assert_eq!(std::fs::read(current.join("projects.json")).unwrap(), b"[]");
    }

    #[test]
    fn same_server_profiles_keep_distinct_ids_after_rename_and_reopen() {
        let root = tempfile::tempdir().unwrap();
        let list = Profiles::load(root.path(), "原有配置", Server::Cn).unwrap();
        let first = list.create("国服主号".into(), Server::Cn).unwrap();
        let second = list.create("国服小号".into(), Server::Cn).unwrap();
        let third = list.create("日服".into(), Server::Jp).unwrap();
        assert_ne!(first.id, second.id);
        assert_eq!(
            list.rename(second.id, "国服二号".into()).unwrap().id,
            second.id
        );

        let reopened = Profiles::load(root.path(), "默认配置", Server::Jp)
            .unwrap()
            .list()
            .unwrap();
        assert_eq!(reopened[0].name, "原有配置");
        assert_eq!(reopened[0].server, Server::Cn);
        assert_eq!(reopened[1], first);
        assert_eq!(reopened[2].id, second.id);
        assert_eq!(reopened[2].name, "国服二号");
        assert_eq!(reopened[3], third);
    }

    #[test]
    fn invalid_name_and_unknown_id_leave_existing_profiles_untouched() {
        let root = tempfile::tempdir().unwrap();
        let list = Profiles::load(root.path(), "默认配置", Server::Jp).unwrap();
        let previous = list.list().unwrap();
        assert!(list.create("  ".into(), Server::Cn).is_err());
        assert!(list.rename(Uuid::new_v4(), "另一个账号".into()).is_err());
        assert_eq!(list.list().unwrap(), previous);
    }

    #[test]
    fn account_names_must_be_unique_across_servers_after_trimming() {
        let root = tempfile::tempdir().unwrap();
        let list = Profiles::load(root.path(), "主号", Server::Jp).unwrap();
        let main = list.default_profile().unwrap();
        let other = list.create("小号".into(), Server::Cn).unwrap();
        assert!(list.create(" 主号 ".into(), Server::Cn).is_err());
        assert!(list.rename(other.id, " 主号 ".into()).is_err());
        assert_eq!(list.rename(main.id, " 主号 ".into()).unwrap(), main);
        assert_eq!(list.list().unwrap(), vec![main, other]);
    }

    #[test]
    fn concurrent_creates_cannot_reserve_the_same_name() {
        let root = tempfile::tempdir().unwrap();
        let first = Profiles::load(root.path(), "默认配置", Server::Cn).unwrap();
        let second = Profiles::load(root.path(), "默认配置", Server::Jp).unwrap();
        std::thread::scope(|scope| {
            let cn = scope.spawn(|| first.create("小号".into(), Server::Cn));
            let jp = scope.spawn(|| second.create("小号".into(), Server::Jp));
            assert_ne!(cn.join().unwrap().is_ok(), jp.join().unwrap().is_ok());
        });
        assert_eq!(first.list().unwrap().len(), 2);
    }

    #[test]
    fn deleting_the_original_does_not_transfer_its_data_to_the_next_account() {
        let root = tempfile::tempdir().unwrap();
        let original = Profile {
            id: Uuid::new_v4(),
            name: "原有配置".into(),
            server: Server::Cn,
        };
        let next = Profile {
            id: Uuid::new_v4(),
            name: "小号".into(),
            server: Server::Jp,
        };
        write_json_atomic(
            &root.path().join("profiles.json"),
            &serde_json::json!({ "profiles": [&original, &next] }),
            "账号配置列表",
        )
        .unwrap();
        let profiles = Profiles::load(root.path(), "默认配置", Server::Jp).unwrap();
        let original_projects = profiles
            .data_root(original.id)
            .unwrap()
            .0
            .join("projects.json");
        std::fs::write(&original_projects, "original projects").unwrap();
        let next_root = profiles.data_root(next.id).unwrap().0;
        std::fs::write(next_root.join("projects.json"), "other projects").unwrap();

        assert!(profiles.delete(original.id, "原有").is_err());
        assert!(profiles.find(original.id).is_ok());
        profiles.delete(original.id, &original.name).unwrap();
        let reopened = Profiles::load(root.path(), "默认配置", Server::Jp).unwrap();
        assert!(reopened.find(original.id).is_err());
        assert_eq!(reopened.legacy_profile_id().unwrap(), Some(original.id));
        assert_eq!(reopened.default_profile().unwrap(), next);
        assert_eq!(reopened.data_root(next.id).unwrap().0, next_root);
        assert_eq!(
            std::fs::read_to_string(original_projects).unwrap(),
            "original projects"
        );
        assert!(reopened.delete(next.id, &next.name).is_err());
    }

    #[test]
    fn simultaneous_window_creates_keep_both_entries() {
        let root = tempfile::tempdir().unwrap();
        let first = Profiles::load(root.path(), "默认配置", Server::Cn).unwrap();
        let second = Profiles::load(root.path(), "默认配置", Server::Cn).unwrap();
        std::thread::scope(|scope| {
            scope.spawn(|| first.create("国服小号".into(), Server::Cn).unwrap());
            scope.spawn(|| second.create("日服".into(), Server::Jp).unwrap());
        });
        let profiles = first.list().unwrap();
        assert_eq!(profiles.len(), 3);
        assert!(profiles.iter().any(|profile| profile.name == "国服小号"));
        assert!(profiles.iter().any(|profile| profile.name == "日服"));
    }

    #[test]
    fn original_data_stays_in_place_and_same_server_profiles_get_empty_independent_roots() {
        let root = tempfile::tempdir().unwrap();
        let existing_projects = root.path().join("projects.json");
        std::fs::write(&existing_projects, "legacy projects").unwrap();
        let profiles = Profiles::load(root.path(), "原有配置", Server::Cn).unwrap();
        let legacy = profiles.default_profile().unwrap();
        let second = profiles.create("国服小号".into(), Server::Cn).unwrap();
        let third = profiles.create("国服三号".into(), Server::Cn).unwrap();
        let second_root = profiles.data_root(second.id).unwrap().0;
        let third_root = profiles.data_root(third.id).unwrap().0;
        assert_eq!(profiles.data_root(legacy.id).unwrap().0, root.path());
        assert!(!second_root.join("projects.json").exists());
        std::fs::write(second_root.join("projects.json"), "other projects").unwrap();
        assert!(!third_root.join("projects.json").exists());
        assert_eq!(
            std::fs::read_to_string(existing_projects).unwrap(),
            "legacy projects"
        );
        let reopened = Profiles::load(root.path(), "原有配置", Server::Jp).unwrap();
        assert_eq!(reopened.data_root(second.id).unwrap().0, second_root);
        assert_eq!(
            std::fs::read_to_string(second_root.join("projects.json")).unwrap(),
            "other projects"
        );
    }
}
