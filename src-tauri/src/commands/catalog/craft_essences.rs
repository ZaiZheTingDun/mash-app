use super::data::ServerCatalogCache;
use super::summaries::{catalog_summaries, CraftEssenceSummary};
use crate::commands::runtime::resolve_ce_assets_dir;
use crate::server::Server;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// One craft-essence entry exposed to the frontend. Mirrors the shape of
/// `catalogs/craft_essences.json` (using Atlas `collectionNo` as the
/// stable app-facing CE id). Recommendation metadata stays in the backend's
/// cached picker index rather than traveling with every catalog entry.
#[derive(serde::Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CraftEssenceInfo {
    pub id: u32,
    pub rarity: u8,
    pub category: CraftEssenceCategory,
    pub name: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub name_aliases: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name_link: Option<String>,
}

/// The subset of craft-essence categories exposed by the picker. Atlas has
/// additional flags (such as campaign and chocolate); those remain selectable
/// through the unfiltered list but intentionally have no dedicated filter.
#[derive(serde::Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum CraftEssenceCategory {
    Normal,
    Bond,
    ManaExchange,
    Event,
    EventReward,
    Other,
}

pub(super) fn craft_essence_category(flag: &str, flags: &[String]) -> CraftEssenceCategory {
    let has_flag = |expected: &str| flags.iter().any(|flag| flag == expected);
    if flag == "normal" {
        CraftEssenceCategory::Normal
    } else if has_flag("svtEquipFriendShip") {
        CraftEssenceCategory::Bond
    } else if has_flag("svtEquipManaExchange") {
        CraftEssenceCategory::ManaExchange
    } else if has_flag("svtEquipEvent") {
        CraftEssenceCategory::Event
    } else if has_flag("svtEquipEventReward") {
        CraftEssenceCategory::EventReward
    } else {
        CraftEssenceCategory::Other
    }
}

#[cfg(test)]
pub(crate) fn craft_essences_data() -> Result<Arc<Vec<CraftEssenceInfo>>, String> {
    craft_essences_for_server(Server::Jp)
}

pub(crate) fn essence_collection_number(
    server: Server,
    atlas_id: u32,
) -> Result<Option<u32>, String> {
    Ok(catalog_summaries()?
        .ces
        .iter()
        .find(|ce| ce.id == atlas_id)
        .and_then(|ce| CraftEssenceInfo::from_summary(ce, server))
        .map(|ce| ce.id))
}

pub(crate) fn craft_essences_for_server(
    server: Server,
) -> Result<Arc<Vec<CraftEssenceInfo>>, String> {
    static CES: ServerCatalogCache<Vec<CraftEssenceInfo>> = ServerCatalogCache::new();
    CES.for_server(server).get_or_try_init(|| {
        Ok(catalog_summaries()?
            .ces
            .iter()
            .filter_map(|ce| CraftEssenceInfo::from_summary(ce, server))
            .collect())
    })
}

impl CraftEssenceInfo {
    pub(super) fn from_summary(ce: &CraftEssenceSummary, server: Server) -> Option<Self> {
        // Regional summaries can lag behind the game. Keep shared cards selectable
        // even when the current server has no bonus data for them yet.
        let id = ce.collection_no_for(server);
        if !(1..=5).contains(&ce.rarity) {
            eprintln!("[craft_essences] dropping {server} entry {id}: invalid rarity");
            return None;
        }
        Some(Self {
            id,
            rarity: ce.rarity,
            category: craft_essence_category(&ce.flag, &ce.flags),
            name: ce.display_name(server).to_string(),
            name_aliases: Vec::new(),
            name_link: ce.name_link.clone(),
        })
    }
}

#[tauri::command]
pub(crate) async fn get_craft_essences(
    server: crate::ProfileState<std::sync::Mutex<Server>>,
) -> Result<Vec<CraftEssenceInfo>, String> {
    let server = *server.lock().unwrap();
    // Loading a basic list must not initialize recommendations or read details.
    tauri::async_runtime::spawn_blocking(move || Ok(craft_essences_for_server(server)?.to_vec()))
        .await
        .map_err(|error| format!("加载礼装目录任务失败: {error}"))?
}

pub(crate) fn ce_card_path(ce_root: &Path, ce_id: u32) -> PathBuf {
    ce_root.join(ce_id.to_string()).join("card_ce.png")
}

/// Return `<ce_root>/<id>/card_ce.png` when that card asset exists.
pub(crate) fn pick_ce_card_in(ce_root: &Path, ce_id: u32) -> Option<PathBuf> {
    let candidate = ce_card_path(ce_root, ce_id);
    candidate.is_file().then_some(candidate)
}

/// Resolve the card art for a single craft essence, returning an absolute path
/// for the frontend or `None` when the asset tree or card file is unavailable.
#[tauri::command]
pub(crate) fn get_craft_essence_card_path(
    app: crate::ProfileApp,
    craft_essence_id: u32,
) -> Result<Option<String>, String> {
    let Some(root) = resolve_ce_assets_dir(&app) else {
        return Ok(None);
    };
    Ok(pick_ce_card_in(&root, craft_essence_id).map(|path| path.to_string_lossy().into_owned()))
}
