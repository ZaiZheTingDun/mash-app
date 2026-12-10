use std::fs;
use std::path::Path;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::commands::assets::read_asset_version;
use crate::paths::app_assets_dir;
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
    pub(crate) icon_path: std::path::PathBuf,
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

pub(crate) fn load_command_codes(assets: &Path, server: Server) -> CommandCodeCatalog {
    let path = assets
        .join("catalogs")
        .join(format!("command-codes-{}.json", server.dir_token()));
    let failure = match fs::read(&path) {
        Ok(bytes) => match serde_json::from_slice::<Vec<CommandCodeEntry>>(&bytes) {
            Ok(mut entries) if !entries.is_empty() => {
                entries.sort_by_key(|entry| entry.collection_no);
                let icons = assets.join("icons/command-codes").join(server.dir_token());
                for entry in &mut entries {
                    entry.icon_path = icons.join(format!("{}.png", entry.id));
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
    assets: &Path,
    server: Server,
    mut ids: Vec<u32>,
) -> Option<CommandCodeTemplates> {
    if ids.is_empty() {
        return None;
    }
    let directory = assets.join("icons/command-codes").join(server.dir_token());
    if !directory.is_dir() {
        return None;
    }
    ids.sort_unstable();
    ids.dedup();
    let version = read_asset_version(assets).map(|record| record.version);
    let install = assets.parent().and_then(asset_change_revision);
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
            assert_eq!(entries[0].icon_path, root.join("icons/command-codes").join(server.dir_token()).join("8400120.png"));
            assert!(command_code_templates(root, server, vec![]).is_none());
            let request = command_code_templates(root, server, vec![8400120, 8400120]).unwrap();
            assert!(request.directory.ends_with(server.dir_token()));
            assert_eq!(request.ids, [8400120]);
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
