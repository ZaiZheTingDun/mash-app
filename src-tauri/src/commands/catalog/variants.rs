//! Map regional supplements onto the stable form order used by saved teams.
use super::data::{catalog_json, ServerCatalogCache};
use super::servants::u32_array_field;
use crate::Server;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;

pub(super) type Variants = HashMap<u32, Vec<Value>>;

pub(super) fn regional_variant<'a>(
    shared: &[Value],
    index: usize,
    regional: &'a [Value],
) -> Option<&'a Value> {
    let ids = |row: &Value| u32_array_field(row, &["ids"]);
    let expected = ids(shared.get(index)?);
    if shared.len() == 1
        && regional.len() == 1
        && (expected.is_empty() || ids(&regional[0]).is_empty())
    {
        return regional.first();
    }
    let mut overlaps = Vec::new();
    for (i, row) in regional.iter().enumerate() {
        let stages = ids(row);
        if !stages.iter().any(|id| expected.contains(id)) {
            continue;
        }
        if stages.len() == expected.len() && stages.iter().all(|id| expected.contains(id)) {
            return Some(row);
        }
        overlaps.push((i, row));
    }
    match overlaps.as_slice() {
        [(_, row)] => Some(*row),
        // Some regional catalogs split one form (e.g. CN 441). Keep the
        // existing position only when its stages also belong to this form.
        _ => overlaps
            .into_iter()
            .find(|(i, _)| *i == index)
            .map(|(_, row)| row),
    }
}

pub(super) fn align_regional_variants(shared: &Variants, variants: &mut Variants) {
    variants.retain(|id, rows| {
        let Some(forms) = shared.get(id).filter(|forms| !forms.is_empty()) else {
            // A plain collection key has one implicit slot. Multiple regional
            // rows cannot be assigned to it unambiguously.
            return rows.len() == 1;
        };
        // Preserve holes so a missing form cannot shift later skill slots.
        *rows = (0..forms.len())
            .map(|i| {
                regional_variant(forms, i, rows)
                    .cloned()
                    .unwrap_or(Value::Null)
            })
            .collect();
        true
    });
}

pub(super) fn variants_raw_data(server: Server) -> Result<Arc<Variants>, String> {
    static VARIANTS: ServerCatalogCache<Variants> = ServerCatalogCache::new();
    VARIANTS.for_server(server).get_or_try_init(|| {
        let name = match server {
            Server::Jp => "servants_variants.json",
            Server::Cn => "servants_variants_cn.json",
            Server::Tw => "servants_variants_tw.json",
        };
        #[derive(serde::Deserialize)]
        struct Entry {
            id: u32,
            variants: Vec<Value>,
        }
        let rows: Vec<Entry> = catalog_json(name)?;
        let mut variants: Variants = rows.into_iter().map(|r| (r.id, r.variants)).collect();
        if server != Server::Jp {
            let shared = variants_raw_data(Server::Jp)?;
            align_regional_variants(&shared, &mut variants);
        }
        Ok(variants)
    })
}
