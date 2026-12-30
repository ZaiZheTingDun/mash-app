//! Shared search terms are independent of the profile's selectable forms.
mod matching;

use super::data::{catalog_generation, catalog_json, CatalogCache};
use super::servants::{
    is_selectable_servant_type, selectable_servants_for_server, servant_name_aliases, string_field,
    u32_field, ServantInfo,
};
use crate::server::Server;
use matching::{Query, Score, Terms};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

const NICKNAMES: &str = include_str!("../../../resources/servant_nicknames.json");
type Index = HashMap<u32, Terms>;
static INDEX: CatalogCache<Index> = CatalogCache::new();

// Discard each row's traits, NPs and other metadata before reading the next.
// Reuse the catalog's field aliases without retaining a second JSON tree.
#[derive(serde::Deserialize)]
#[serde(from = "Value")]
struct SearchRow(Option<(u32, Terms)>);

impl From<Value> for SearchRow {
    fn from(row: Value) -> Self {
        Self(index_row(&row))
    }
}

fn index_row(row: &Value) -> Option<(u32, Terms)> {
    let id = u32_field(row, &["collectionNo", "id"])?;
    if !is_selectable_servant_type(row.get("type")?.as_str()?.trim()) {
        return None;
    }
    let mut terms = Terms::default();
    for name in [
        string_field(row, &["nameCN", "name_cn"]),
        string_field(row, &["nameCNServer", "name_cn_server"]),
        string_field(row, &["nameTW"]),
    ]
    .into_iter()
    .flatten()
    {
        terms.add_chinese(&name);
    }
    let jp = string_field(row, &["nameJP", "name_jp"]).unwrap_or_default();
    terms.add_japanese(&jp, row.get("ruby").and_then(Value::as_str));
    for alias in servant_name_aliases(row) {
        for name in [alias.name_cn, alias.name_tw].into_iter().flatten() {
            terms.add_chinese(&name);
        }
        if let Some(name) = alias.name_jp {
            terms.add_japanese(&name, None);
        }
    }
    for name in [
        string_field(row, &["nameEN", "name_en", "name"]),
        string_field(row, &["nameOther", "name_other"]),
    ]
    .into_iter()
    .flatten()
    {
        terms.add_literal(&name);
    }
    Some((id, terms))
}

fn add_nicknames(index: &mut Index, json: &str) {
    let Ok(Value::Object(entries)) = serde_json::from_str(json) else {
        return;
    };
    for (key, entry) in entries {
        let Some(terms) = key.parse::<u32>().ok().and_then(|id| index.get_mut(&id)) else {
            continue;
        };
        let names = |field: &str| {
            entry
                .get(field)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
        };
        for alias in names("aliases") {
            terms.add_chinese(alias);
        }
        for alias in names("exactAliases") {
            terms.add_exact_alias(alias);
        }
    }
}

fn load_index(read: impl FnOnce(&str) -> Result<Vec<SearchRow>, String>) -> Result<Index, String> {
    let mut index = read("servants.json")?
        .into_iter()
        .filter_map(|row| row.0)
        .collect();
    add_nicknames(&mut index, NICKNAMES);
    for terms in index.values_mut() {
        terms.deduplicate();
    }
    Ok(index)
}

fn rank(index: &Index, query: &Query, candidates: &[ServantInfo]) -> Vec<String> {
    let number = query.number();
    let mut hits = Vec::new();
    for servant in candidates {
        let score = if number == Some(servant.id) {
            Some(Score::Number)
        } else {
            // All displayed names originate in the indexed base or override names.
            // Only the displayed NP belongs to this specific regional variant.
            let name = index.get(&servant.id).and_then(|terms| terms.score(query));
            let np = servant
                .noble_phantasm_name
                .as_deref()
                .and_then(|s| query.score_np(s));
            name.into_iter().chain(np).min()
        };
        if let Some(score) = score {
            hits.push((score, servant.variant_key.as_str()));
        }
    }
    hits.sort_by_key(|&(score, _)| score);
    let mut seen = HashSet::new();
    hits.into_iter()
        .filter_map(|(_, key)| seen.insert(key).then(|| key.to_owned()))
        .collect()
}

fn search(
    raw: &str,
    generation: impl Fn() -> u64,
    index: impl Fn() -> Result<Arc<Index>, String>,
    candidates: impl Fn() -> Result<Arc<Vec<ServantInfo>>, String>,
) -> Result<Vec<String>, String> {
    let query = Query::new(raw);
    for _ in 0..2 {
        let before = generation();
        let result = (|| {
            let forms = candidates()?;
            if query.is_empty() {
                return Ok(forms.iter().map(|s| s.variant_key.clone()).collect());
            }
            // Resolve the cache at its current revision. A late request from
            // before a reinstall must not replace a newer cache entry.
            let terms = index()?;
            Ok(rank(&terms, &query, &forms))
        })();
        if generation() == before {
            return result;
        }
    }
    Err("从者目录正在更新，请重试".into())
}

fn search_for_server(server: Server, query: &str) -> Result<Vec<String>, String> {
    search(
        query,
        catalog_generation,
        || INDEX.get_or_try_init(|| load_index(catalog_json)),
        || selectable_servants_for_server(server),
    )
}

#[tauri::command]
pub(crate) async fn search_servants(
    server: crate::ProfileState<Mutex<Server>>,
    query: String,
) -> Result<Vec<String>, String> {
    let server = *server.lock().unwrap();
    tauri::async_runtime::spawn_blocking(move || search_for_server(server, &query))
        .await
        .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests;
