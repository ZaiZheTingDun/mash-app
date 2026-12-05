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
    id: u32,
    collection_no: u32,
    name: String,
}

fn load_command_codes(assets: &Path, server: Server) -> Vec<CommandCodeEntry> {
    let file = format!("command-codes-{}.json", server.dir_token());
    fs::read(assets.join("catalogs").join(file))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

#[tauri::command]
pub(crate) fn get_command_codes(
    app: crate::ProfileApp,
    server: crate::ProfileState<Mutex<Server>>,
) -> Result<Vec<CommandCodeEntry>, String> {
    let server = *server.lock().unwrap();
    Ok(load_command_codes(&app_assets_dir(&app), server))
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
            assert_eq!(load_command_codes(root, server)[0].name, name);
            assert!(command_code_templates(root, server, vec![]).is_none());
            let request = command_code_templates(root, server, vec![8400120, 8400120]).unwrap();
            assert!(request.directory.ends_with(server.dir_token()));
            assert_eq!(request.ids, [8400120]);
        }
    }
}
