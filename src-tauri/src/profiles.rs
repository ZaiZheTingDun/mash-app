use crate::storage::{create_json_atomic, read_json_or_default, write_json_atomic};
use crate::Server;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use uuid::Uuid;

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
}

pub(crate) struct Profiles {
    path: PathBuf,
    list: Mutex<ProfileList>,
}

pub(crate) struct ProfileDataRoot(pub(crate) PathBuf);

pub(crate) fn initial_profile_name(root: &Path) -> &'static str {
    if [
        "projects.json",
        "projects",
        "server_settings.json",
        "adb_settings.json",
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
            create_json_atomic(
                &path,
                &ProfileList {
                    profiles: vec![Profile {
                        id: Uuid::new_v4(),
                        name: initial_name.into(),
                        server: initial_server,
                    }],
                },
                "账号配置列表",
            )?;
        }
        let list: ProfileList = read_json_or_default(&path, "账号配置列表")?;
        if list.profiles.is_empty() {
            return Err("账号配置列表缺少默认配置".into());
        }
        Ok(Self {
            path,
            list: Mutex::new(list),
        })
    }

    pub(crate) fn list(&self) -> Result<Vec<Profile>, String> {
        Ok(self
            .list
            .lock()
            .map_err(|_| "账号配置列表不可用")?
            .profiles
            .clone())
    }

    pub(crate) fn default_profile(&self) -> Result<Profile, String> {
        self.list()?
            .into_iter()
            .next()
            .ok_or_else(|| "缺少默认账号配置".into())
    }

    pub(crate) fn data_root(&self, id: Uuid) -> Result<ProfileDataRoot, String> {
        let list = self.list()?;
        let position = list
            .iter()
            .position(|profile| profile.id == id)
            .ok_or("找不到该账号配置")?;
        let shared = self
            .path
            .parent()
            .expect("profile list is inside the app data directory");
        // The original profile owns the existing files in place. This avoids
        // copying credentials or relocating a potentially large capture history.
        let root = if position == 0 {
            shared.to_path_buf()
        } else {
            shared.join("profiles").join(id.to_string()).join("data")
        };
        std::fs::create_dir_all(&root).map_err(|error| format!("创建账号配置目录失败：{error}"))?;
        Ok(ProfileDataRoot(root))
    }

    pub(crate) fn create(&self, name: String, server: Server) -> Result<Profile, String> {
        let profile = Profile {
            id: Uuid::new_v4(),
            name: profile_name(name)?,
            server,
        };
        self.update(|list| {
            list.profiles.push(profile.clone());
            Ok(profile)
        })
    }

    pub(crate) fn rename(&self, id: Uuid, name: String) -> Result<Profile, String> {
        let name = profile_name(name)?;
        self.update(|list| {
            let profile = list
                .profiles
                .iter_mut()
                .find(|entry| entry.id == id)
                .ok_or("找不到该账号配置")?;
            profile.name = name;
            Ok(profile.clone())
        })
    }

    fn update(
        &self,
        edit: impl FnOnce(&mut ProfileList) -> Result<Profile, String>,
    ) -> Result<Profile, String> {
        let mut list = self.list.lock().map_err(|_| "账号配置列表不可用")?;
        let mut next = list.clone();
        let profile = edit(&mut next)?;
        write_json_atomic(&self.path, &next, "账号配置列表")?;
        *list = next;
        Ok(profile)
    }
}

fn profile_name(name: String) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("请输入账号配置名称".into());
    }
    Ok(name.into())
}

#[tauri::command]
pub(crate) fn list_profiles(profiles: tauri::State<'_, Profiles>) -> Result<Vec<Profile>, String> {
    profiles.list()
}

#[tauri::command]
pub(crate) fn create_profile(
    profiles: tauri::State<'_, Profiles>,
    name: String,
    server: Server,
) -> Result<Profile, String> {
    profiles.create(name, server)
}

#[tauri::command]
pub(crate) fn rename_profile(
    profiles: tauri::State<'_, Profiles>,
    id: Uuid,
    name: String,
) -> Result<Profile, String> {
    profiles.rename(id, name)
}

#[cfg(test)]
mod tests {
    use super::*;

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
