//! Compact account data used by the team planner. No raw login fields cross IPC.
use super::response::decoded_json;
use crate::Server;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct OwnedCard {
    pub master_id: u64,
    pub limit_count: Option<u64>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct BondProgress {
    pub rank: Option<u64>,
    pub exceed: Option<u64>,
}

#[derive(Debug, Default)]
pub(crate) struct AccountInventory {
    pub cost_max: Option<u64>,
    pub cards: BTreeMap<u64, OwnedCard>,
    pub bonds: BTreeMap<u64, BondProgress>,
    pub warnings: BTreeSet<String>,
}

fn number(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}

fn update_number(row: &Value, key: &str, field: &mut Option<u64>) {
    if let Some(value) = row.get(key) {
        *field = number(value);
    }
}

fn jp_cache(doc: &Value) -> Option<&Value> {
    doc.get("response")?
        .as_array()?
        .iter()
        .find_map(|response| {
            response
                .get("success")?
                .get("cache")
                .filter(|cache| cache.is_object())
        })
}

impl AccountInventory {
    pub(crate) fn parse(raw: &str, server: Server) -> Result<Self, String> {
        let doc = decoded_json(raw).ok_or("登录抓包正文无法解码")?;
        let root_cache = doc.get("cache").filter(|cache| cache.is_object());
        let cache = match server {
            Server::Cn => root_cache,
            Server::Jp => jp_cache(&doc).or(root_cache),
            Server::Tw => None,
        }
        .ok_or("登录抓包缺少 cache")?;
        let mut inventory = Self::default();
        for table in ["userGame", "userSvt", "userSvtCollection"] {
            if cache["replaced"][table].as_array().is_none() {
                inventory
                    .warnings
                    .insert(format!("抓包缺少 {table} 完整记录"));
            }
            for action in ["replaced", "updated", "deleted"] {
                for row in cache[action][table].as_array().into_iter().flatten() {
                    let deleted = action == "deleted";
                    if table == "userGame" {
                        if deleted {
                            inventory.cost_max = None;
                        } else {
                            update_number(row, "costMax", &mut inventory.cost_max);
                        }
                        continue;
                    }
                    let key = if table == "userSvt" { "id" } else { "svtId" };
                    let Some(id) = row.get(key).and_then(number).or_else(|| number(row)) else {
                        inventory.warnings.insert(format!("{table} 条目缺少 {key}"));
                        continue;
                    };
                    if table == "userSvt" {
                        if deleted {
                            inventory.cards.remove(&id);
                            continue;
                        }
                        let card = inventory.cards.entry(id).or_default();
                        if let Some(master) = row.get("svtId") {
                            card.master_id = number(master).unwrap_or_default();
                        }
                        update_number(row, "limitCount", &mut card.limit_count);
                    } else {
                        if deleted {
                            inventory.bonds.remove(&id);
                            continue;
                        }
                        let progress = inventory.bonds.entry(id).or_default();
                        update_number(row, "friendshipRank", &mut progress.rank);
                        update_number(row, "friendshipExceedCount", &mut progress.exceed);
                    }
                }
            }
        }
        // Only active userSvt rows represent usable instances. Collection and
        // storage entries can persist after a servant has left the active roster.
        inventory.cards.retain(|_, card| card.master_id != 0);
        if inventory.cost_max.is_none() {
            inventory.warnings.insert("抓包缺少账号 Cost 上限".into());
        }
        Ok(inventory)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;
    use serde_json::json;

    #[test]
    fn both_regional_encodings_project_live_rows_and_apply_partial_updates() {
        for server in [Server::Cn, Server::Jp] {
            let cn = server == Server::Cn;
            let n = |v: u64| if cn { json!(v.to_string()) } else { json!(v) };
            let doc = json!({"cache":{
                "replaced":{"userGame":[{"costMax":n(110)}],"userSvt":[
                    {"id":n(20),"svtId":n(800100),"limitCount":n(2)},
                    {"id":n(21),"svtId":n(9400010),"limitCount":n(0)},
                    {"id":n(22),"svtId":n(303000)}],
                    "userSvtStorage":[{"id":n(23),"svtId":n(9400010)}],
                    "userSvtCollection":[{"svtId":n(800100),"friendshipRank":n(7),"friendshipExceedCount":n(0)}]},
                "updated":{"userGame":[{"costMax":n(112)}],"userSvt":[{"id":n(21),"limitCount":n(4)}]},
                "deleted":{"userSvt":[{"id":n(22)}]}}}).to_string();
            let raw = if cn {
                base64::engine::general_purpose::URL_SAFE
                    .encode(doc)
                    .replace('=', "%3D")
            } else {
                doc
            };
            let result = AccountInventory::parse(&raw, server).unwrap();
            assert_eq!(result.cost_max, Some(112));
            assert_eq!(result.cards.keys().copied().collect::<Vec<_>>(), [20, 21]);
            assert_eq!(result.cards[&21].limit_count, Some(4));
            assert_eq!(result.bonds[&800100].rank, Some(7));
            assert!(result.warnings.is_empty());
        }
    }

    #[test]
    fn missing_inventory_facts_are_distinct_from_zero() {
        let result = AccountInventory::parse(
            r#"{"cache":{"replaced":{"userSvt":[{"id":2,"svtId":7}]}}}"#,
            Server::Jp,
        )
        .unwrap();
        assert_eq!(result.cards[&2].limit_count, None);
        assert!(result.cost_max.is_none());
        assert!(!result.warnings.is_empty());
    }
}
