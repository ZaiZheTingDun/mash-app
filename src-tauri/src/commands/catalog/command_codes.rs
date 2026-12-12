use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::commands::assets::read_asset_version;
use crate::paths::{app_assets_dir, app_data_dir};
use crate::profiles::shared_resources::asset_change_revision;
use crate::screen::CommandCodeTemplates;
use crate::Server;

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CommandCodeEntry {
    pub(crate) id: u32,
    pub(crate) collection_no: u32,
    pub(crate) name: String,
    #[serde(skip_deserializing)]
    pub(crate) icon_path: PathBuf,
}

#[derive(Debug, Serialize)]
#[serde(
    tag = "status",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum CommandCodeCatalog {
    Ready { entries: Vec<CommandCodeEntry> },
    Missing { installed_version: Option<u32> },
    Unreadable { installed_version: Option<u32> },
}

fn command_code_icon_dir(assets: &Path, server: Server) -> PathBuf {
    assets.join("icons/command-codes").join(server.dir_token())
}

pub(crate) fn command_code_icon_path(assets: &Path, server: Server, id: u32) -> PathBuf {
    command_code_icon_dir(assets, server).join(format!("{id}.png"))
}

pub(crate) fn load_command_codes(assets: &Path, server: Server) -> CommandCodeCatalog {
    let path = assets
        .join("catalogs")
        .join(format!("command-codes-{}.json", server.dir_token()));
    let failure = match fs::read(&path) {
        Ok(bytes) => match serde_json::from_slice::<Vec<CommandCodeEntry>>(&bytes) {
            Ok(mut entries) if !entries.is_empty() => {
                entries.sort_by_key(|entry| entry.collection_no);
                for entry in &mut entries {
                    entry.icon_path = command_code_icon_path(assets, server, entry.id);
                }
                return CommandCodeCatalog::Ready { entries };
            }
            Ok(_) => "目录为空".to_string(),
            Err(error) => error.to_string(),
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return CommandCodeCatalog::Missing {
                installed_version: read_asset_version(assets).map(|record| record.version),
            };
        }
        Err(error) => error.to_string(),
    };
    eprintln!("[get_command_codes] {}: {failure}", path.display());
    CommandCodeCatalog::Unreadable {
        installed_version: read_asset_version(assets).map(|record| record.version),
    }
}

#[tauri::command]
pub(crate) fn get_command_codes(
    app: crate::ProfileApp,
    server: crate::ProfileState<Mutex<Server>>,
) -> Result<CommandCodeCatalog, String> {
    let server = *server.lock().unwrap();
    Ok(load_command_codes(&app_assets_dir(&app)?, server))
}

pub(crate) fn command_code_templates(
    app: &tauri::AppHandle,
    server: Server,
    ids: Vec<u32>,
) -> Result<Option<CommandCodeTemplates>, String> {
    let data_root = app_data_dir(app);
    let assets = crate::storage_management::checked_assets_path(&data_root)?;
    Ok(command_code_templates_at(&data_root, &assets, server, ids))
}

fn command_code_templates_at(
    data_root: &Path,
    assets: &Path,
    server: Server,
    mut ids: Vec<u32>,
) -> Option<CommandCodeTemplates> {
    if ids.is_empty() {
        return None;
    }
    let directory = command_code_icon_dir(assets, server);
    if !directory.is_dir() {
        return None;
    }
    ids.sort_unstable();
    ids.dedup();
    let version = read_asset_version(assets).map(|record| record.version);
    // Moving the assets does not move the shared installation revision.
    let install = asset_change_revision(data_root);
    let revision = format!(
        "{}:{}",
        version.unwrap_or_default(),
        install.unwrap_or_default()
    );
    Some(CommandCodeTemplates {
        directory,
        ids,
        revision,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogs_and_configured_templates_follow_the_server() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let catalogs = root.join("catalogs");
        fs::create_dir_all(&catalogs).unwrap();
        fs::write(
            catalogs.join("command-codes-cn.json"),
            br#"[{"id":8400120,"collectionNo":12,"name":"CN"}]"#,
        )
        .unwrap();
        fs::write(
            catalogs.join("command-codes-jp.json"),
            br#"[{"id":8400120,"collectionNo":12,"name":"JP"}]"#,
        )
        .unwrap();
        fs::create_dir_all(root.join("icons/command-codes/cn")).unwrap();
        fs::create_dir_all(root.join("icons/command-codes/jp")).unwrap();

        for (server, name) in [(Server::Cn, "CN"), (Server::Jp, "JP")] {
            let CommandCodeCatalog::Ready { entries } = load_command_codes(root, server) else {
                panic!("expected command-code catalog for {server:?}");
            };
            assert_eq!(entries[0].name, name);
            let directory = root.join("icons/command-codes").join(server.dir_token());
            assert_eq!(entries[0].icon_path, directory.join("8400120.png"));
            assert!(command_code_templates_at(root, root, server, vec![]).is_none());
            let request =
                command_code_templates_at(root, root, server, vec![8400120, 8400120]).unwrap();
            assert_eq!(request.directory, directory);
            assert_eq!(request.ids, [8400120]);
        }
    }

    #[test]
    fn same_version_reinstall_refreshes_templates_even_after_migration() {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path().join("app-data");
        let revision = data.join("resource-locks/assets.change");
        fs::create_dir_all(revision.parent().unwrap()).unwrap();
        for assets in [
            data.join("assets"),
            temp.path().join("external/mash-assets"),
        ] {
            for server in [Server::Cn, Server::Jp] {
                let icons = assets.join("icons/command-codes").join(server.dir_token());
                let request = || command_code_templates_at(&data, &assets, server, vec![8400120]);
                assert!(request().is_none());
                fs::create_dir_all(&icons).unwrap();
                for install in ["first", "second"] {
                    crate::commands::assets::write_asset_version(&assets, 24).unwrap();
                    fs::write(&revision, install).unwrap();
                    let templates = request().unwrap();
                    assert_eq!(templates.directory, icons);
                    assert_eq!(templates.revision, format!("24:{install}"));
                }
                fs::remove_file(&revision).unwrap();
                assert_eq!(request().unwrap().revision, "24:");
            }
        }
    }

    #[test]
    fn catalog_lists_codes_by_displayed_collection_number() {
        let temp = tempfile::tempdir().unwrap();
        let catalogs = temp.path().join("catalogs");
        fs::create_dir(&catalogs).unwrap();
        let rows = [212, 210, 211, 209].into_iter().enumerate().map(|(i, number)| {
            serde_json::json!({"id": 8402120 + i * 10, "collectionNo": number, "name": "纹章"})
        }).collect::<Vec<_>>();
        fs::write(catalogs.join("command-codes-cn.json"), serde_json::to_vec(&rows).unwrap()).unwrap();

        let CommandCodeCatalog::Ready { entries } = load_command_codes(temp.path(), Server::Cn) else {
            panic!("expected ready catalog");
        };
        let numbers: Vec<_> = entries.iter().map(|entry| entry.collection_no).collect();
        assert_eq!(numbers, [209, 210, 211, 212]);
    }

    #[test]
    fn catalog_distinguishes_missing_files_and_unreadable_data() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        crate::commands::assets::write_asset_version(root, 22).unwrap();
        assert!(matches!(
            load_command_codes(root, Server::Cn),
            CommandCodeCatalog::Missing {
                installed_version: Some(22)
            }
        ));
        crate::commands::assets::write_asset_version(root, 23).unwrap();
        fs::create_dir(root.join("catalogs")).unwrap();
        let path = root.join("catalogs/command-codes-cn.json");
        fs::write(&path, br#"[{"id":8400120,"name":"CN"}]"#).unwrap();
        assert!(matches!(
            load_command_codes(root, Server::Cn),
            CommandCodeCatalog::Unreadable {
                installed_version: Some(23)
            }
        ));
        assert!(matches!(
            load_command_codes(root, Server::Jp),
            CommandCodeCatalog::Missing {
                installed_version: Some(23)
            }
        ));
        fs::write(&path, br#"[{"id":8400120,"collectionNo":12,"name":"CN"}]"#).unwrap();
        assert!(matches!(
            load_command_codes(root, Server::Cn),
            CommandCodeCatalog::Ready { .. }
        ));
    }
}
