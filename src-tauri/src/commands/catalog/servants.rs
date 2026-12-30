//! Servant catalog parsing and variant expansion.

use super::data::{catalog_json, display_order, CatalogCache, ServerCatalogCache};
use super::portraits::pick_faces_desc_in;
use super::variants::{variants_raw_data, Variants};
use crate::commands::runtime::resolve_servant_assets_dir;
use crate::enhancement_runner::EnhancementTarget;
use crate::server::Server;
use serde_json::Value;
use std::sync::Arc;

#[derive(serde::Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ServantNameAlias {
    pub(crate) ids: Vec<u32>,
    pub(crate) name_jp: Option<String>,
    pub(crate) name_cn: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) name_tw: Option<String>,
}

#[derive(serde::Serialize, Clone)]
pub(crate) struct ServantInfo {
    /// App-facing collection number. Atlas effect ownership uses `atlas_id`.
    pub(crate) id: u32,
    #[serde(skip_serializing)]
    pub(crate) atlas_id: u32,
    #[serde(skip_serializing)]
    pub(crate) class_id: Option<u32>,
    #[serde(skip_serializing)]
    pub(crate) class_name: String,
    #[serde(skip_serializing)]
    form_index: usize,
    #[serde(skip_serializing)]
    pub(crate) servant_type: String,
    #[serde(rename = "variantKey")]
    pub(crate) variant_key: String,
    #[serde(rename = "faceId")]
    pub(crate) face_id: Option<u32>,
    #[serde(skip_serializing)]
    pub(crate) portrait_ids: Vec<u32>,
    #[serde(skip_serializing)]
    pub(crate) recognition_names_cn: Vec<String>,
    #[serde(skip_serializing)]
    pub(crate) recognition_names_jp: Vec<String>,
    #[serde(skip_serializing)]
    pub(crate) recognition_names_tw: Vec<String>,
    #[serde(skip_serializing)]
    pub(crate) recognition_np_names_cn: Vec<String>,
    #[serde(skip_serializing)]
    pub(crate) recognition_np_names_jp: Vec<String>,
    #[serde(skip_serializing)]
    pub(crate) recognition_np_names_tw: Vec<String>,
    pub(crate) name_cn: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) name_cn_server: Option<String>,
    /// Original names displaced by the picker label, for literal search only.
    #[serde(rename = "searchNames", skip_serializing_if = "Vec::is_empty")]
    search_names: Vec<String>,
    pub(crate) name_jp: String,
    #[serde(rename = "nameTW", skip_serializing_if = "Option::is_none")]
    pub(crate) name_tw: Option<String>,
    pub(crate) name_en: String,
    pub(crate) name_other: Option<String>,
    #[serde(
        rename = "overWriteServantNames",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub(crate) over_write_servant_names: Vec<ServantNameAlias>,
    pub(crate) class: String,
    pub(crate) rarity: u32,
    #[serde(rename = "noblePhantasmName")]
    pub(crate) noble_phantasm_name: Option<String>,
    #[serde(rename = "noblePhantasmCard")]
    pub(crate) noble_phantasm_card: Option<String>,
}

pub(crate) fn load_enhancement_target(
    app: &crate::ProfileApp,
    variant_key: &str,
) -> Result<EnhancementTarget, String> {
    let servants = servants_data()?;
    let servant = servants
        .iter()
        .find(|s| s.variant_key == variant_key)
        .ok_or_else(|| format!("未找到目标从者 variantKey: {variant_key}"))?;
    let root = resolve_servant_assets_dir(app)
        .ok_or_else(|| "未找到从者资源目录，无法进行头像匹配".to_string())?;
    let servant_dir = root.join(servant.id.to_string());
    let face_template_paths = pick_faces_desc_in(&servant_dir);
    if face_template_paths.is_empty() {
        return Err(format!(
            "缺少从者头像模板资源，无法在无名称列表中自动选择: {} ({})",
            servant.name_jp, servant.variant_key
        ));
    }
    Ok(EnhancementTarget {
        id: servant.id,
        variant_key: servant.variant_key.clone(),
        name_jp: servant.name_jp.clone(),
        class_name: servant.class.clone(),
        rarity: servant.rarity,
        face_template_paths,
    })
}

pub(crate) fn preferred_cn_name(value: &serde_json::Value) -> Option<String> {
    string_field(value, &["name_cn_server", "nameCNServer"])
        .or_else(|| string_field(value, &["name_cn", "nameCN"]))
}

pub(crate) fn first_np_name(s: &serde_json::Value) -> Option<String> {
    let nps = s
        .get("noblePhantasms")
        .or_else(|| s.get("noble_phantasms"))?;
    let entry = if let Some(arr) = nps.as_array() {
        arr.first()?
    } else {
        nps.as_object()?.values().next()?
    };
    preferred_cn_name(entry).or_else(|| string_field(entry, &["nameJP", "name_jp", "name"]))
}

pub(crate) fn string_field(value: &serde_json::Value, keys: &[&str]) -> Option<String> {
    keys.iter()
        .filter_map(|key| value.get(key))
        .filter_map(|v| v.as_str())
        .map(str::trim)
        .find(|s| !s.is_empty())
        .map(str::to_string)
}

pub(crate) fn push_unique_nonempty(out: &mut Vec<String>, value: impl AsRef<str>) {
    let trimmed = value.as_ref().trim();
    if !trimmed.is_empty() && !out.iter().any(|existing| existing == trimmed) {
        out.push(trimmed.to_string());
    }
}

pub(crate) fn servant_name_aliases(value: &serde_json::Value) -> Vec<ServantNameAlias> {
    let Some(arr) = value
        .get("overWriteServantNames")
        .or_else(|| value.get("overwriteServantNames"))
        .or_else(|| value.get("over_write_servant_names"))
        .and_then(|v| v.as_array())
    else {
        return Vec::new();
    };

    arr.iter()
        .filter_map(|entry| {
            let alias = ServantNameAlias {
                ids: u32_array_field(entry, &["ids"]),
                name_jp: string_field(entry, &["nameJP", "name_jp"]),
                name_cn: string_field(entry, &["nameCN", "name_cn"]),
                name_tw: string_field(entry, &["nameTW"]),
            };
            if alias.name_jp.is_none() && alias.name_cn.is_none() && alias.name_tw.is_none() {
                None
            } else {
                Some(alias)
            }
        })
        .collect()
}

pub(crate) fn u32_field(value: &serde_json::Value, keys: &[&str]) -> Option<u32> {
    keys.iter()
        .filter_map(|key| value.get(key))
        .find_map(|v| v.as_u64())
        .map(|n| n as u32)
}

pub(crate) fn u32_array_field(value: &serde_json::Value, keys: &[&str]) -> Vec<u32> {
    keys.iter()
        .filter_map(|key| value.get(key))
        .find_map(|v| v.as_array())
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_u64().map(|n| n as u32))
        .collect()
}

pub(crate) fn display_class_name(raw: &str) -> String {
    match raw.trim() {
        "alterEgo" => "Alterego".into(),
        "moonCancer" => "Moon Cancer".into(),
        "uOlgaMarieAquaCollection" => "U-Olga Marie Aqua".into(),
        "uOlgaMarieFlareCollection" => "U-Olga Marie Flare".into(),
        "uOlgaMarieGrandCollection" => "U-Olga Marie Grand".into(),
        "uOlgaMarieStellarCollection" => "U-Olga Marie Stellar".into(),
        "beastEresh" | "unBeastOlgaMarie" => "Beast".into(),
        "" => String::new(),
        other => {
            let mut chars = other.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        }
    }
}

pub(crate) fn is_selectable_servant_type(servant_type: &str) -> bool {
    matches!(servant_type, "normal" | "heroine")
}

pub(crate) fn normalize_np_card(card: &str) -> Option<String> {
    match card.trim().to_ascii_lowercase().as_str() {
        "1" => Some("arts".into()),
        "2" => Some("buster".into()),
        "3" => Some("quick".into()),
        "buster" => Some("buster".into()),
        "arts" => Some("arts".into()),
        "quick" => Some("quick".into()),
        _ => None,
    }
}

pub(crate) fn first_np_card(s: &serde_json::Value) -> Option<String> {
    let nps = s
        .get("noblePhantasms")
        .or_else(|| s.get("noble_phantasms"))?;
    let entry = if let Some(arr) = nps.as_array() {
        arr.first()?
    } else {
        nps.as_object()?.values().next()?.as_array()?.first()?
    };
    string_field(entry, &["cardName", "card"])
        .as_deref()
        .and_then(normalize_np_card)
}

pub(crate) fn variant_np_names(variant: &serde_json::Value) -> Vec<String> {
    let Some(arr) = variant
        .get("noblePhantasms_cn")
        .or_else(|| variant.get("noblePhantasms"))
        .and_then(serde_json::Value::as_array)
    else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for value in arr {
        if let Some(name) = value.as_str() {
            push_unique_nonempty(&mut names, name);
        }
    }
    names
}

pub(crate) fn variant_face_id(variant: &serde_json::Value) -> Option<u32> {
    u32_array_field(variant, &["ids"]).into_iter().max()
}

/// Keep the displayed name aligned with the same ascension/costume ID chosen
/// as this variant's representative portrait.
pub(crate) fn variant_name_alias(
    aliases: &[ServantNameAlias],
    face_id: Option<u32>,
) -> Option<&ServantNameAlias> {
    let face_id = face_id?;
    aliases.iter().find(|alias| alias.ids.contains(&face_id))
}

fn variant_recognition_names(
    base_name: &str,
    aliases: &[ServantNameAlias],
    ids: &[u32],
    server: Server,
) -> Vec<String> {
    fn alias_name(alias: &ServantNameAlias, server: Server) -> Option<&str> {
        match server {
            Server::Jp => alias.name_jp.as_deref(),
            Server::Cn => alias.name_cn.as_deref(),
            Server::Tw => alias.name_tw.as_deref(),
        }
    }
    let mut names = Vec::new();
    if ids.is_empty() {
        push_unique_nonempty(&mut names, base_name);
        for alias in aliases {
            if let Some(name) = alias_name(alias, server) {
                push_unique_nonempty(&mut names, name);
            }
        }
        return names;
    }

    for id in ids {
        let name = aliases
            .iter()
            .filter(|alias| alias.ids.contains(id))
            .find_map(|alias| alias_name(alias, server))
            .unwrap_or(base_name);
        push_unique_nonempty(&mut names, name);
    }
    names
}

impl ServantInfo {
    /// Localized names for UI and external queries. OCR uses the original
    /// regional labels, never a translation selected for display.
    pub(crate) fn display_name(&self, server: Server) -> &str {
        match server {
            Server::Jp => &self.name_jp,
            Server::Cn => self.name_cn_server.as_deref().unwrap_or(&self.name_cn),
            Server::Tw => self.name_tw.as_deref().unwrap_or(&self.name_cn),
        }
    }

    pub(crate) fn ui_name(&self, server: Server) -> &str {
        if server == Server::Jp {
            &self.name_cn
        } else {
            self.display_name(server)
        }
    }

    fn for_picker(&self, server: Server) -> Self {
        let mut entry = self.clone();
        // Existing IPC consumers use name_cn as the UI label, even on JP.
        entry.name_cn = self.ui_name(server).to_owned();
        if server == Server::Tw {
            entry.name_cn_server = None;
        }
        for name in std::iter::once(&self.name_cn).chain(self.name_cn_server.iter()) {
            if name != &entry.name_cn && Some(name) != entry.name_cn_server.as_ref() {
                push_unique_nonempty(&mut entry.search_names, name);
            }
        }
        entry
    }
}

fn class_and_rarity(s: &Value) -> Option<(String, u32)> {
    if let Some(class) = string_field(s, &["className", "class"]) {
        return Some((class, u32_field(s, &["rarity"])?));
    }
    let stats = s.get("base_stats")?;
    let row = if stats.get("class").is_some() {
        stats
    } else {
        stats.as_object()?.values().next()?
    };
    Some((string_field(row, &["class"])?, u32_field(row, &["rarity"])?))
}

/// Only a matching JP title associates a summary translation with a
/// particular form. An explicitly empty form (e.g. Olga) has no own NP.
fn summary_np_names(row: &Value, form_names: Option<&[String]>, server: Server) -> Vec<String> {
    let Some(entries) = row
        .get("noblePhantasms")
        .or_else(|| row.get("noble_phantasms"))
    else {
        return Vec::new();
    };
    let mut names = Vec::new();
    let mut add = |item: &Value| {
        let jp = string_field(item, &["nameJP", "name_jp"]);
        if let Some(labels) = form_names {
            if !jp.as_ref().is_some_and(|name| labels.contains(name)) {
                return;
            }
        }
        let name = match server {
            Server::Cn => preferred_cn_name(item),
            Server::Tw => string_field(item, &["nameTW"]),
            Server::Jp => jp,
        };
        if let Some(name) = name {
            push_unique_nonempty(&mut names, name);
        }
    };
    match entries {
        Value::Array(values) => values.iter().for_each(add),
        Value::Object(groups) => {
            for group in groups.values() {
                if let Some(values) = group.as_array() {
                    values.iter().for_each(&mut add);
                } else {
                    add(group);
                }
            }
        }
        _ => {}
    }
    names
}

fn expand_servant(s: &Value, variants: &Variants) -> Option<Vec<ServantInfo>> {
    let id = u32_field(s, &["collectionNo", "id"])?;
    let atlas_id = u32_field(s, &["id"])?;
    let servant_type = string_field(s, &["type"])?;
    let (class_name, rarity) = class_and_rarity(s)?;
    let jp = string_field(s, &["nameJP", "name_jp"]);
    let cn = string_field(s, &["nameCN", "name_cn"]);
    let tw = string_field(s, &["nameTW"]);
    let cn_server = string_field(s, &["nameCNServer", "name_cn_server"]);
    let base = cn
        .as_ref()
        .or(jp.as_ref())
        .or(cn_server.as_ref())
        .or(tw.as_ref())?;
    let aliases = servant_name_aliases(s);
    let forms = variants.get(&id).filter(|rows| !rows.is_empty());
    let mut entries = Vec::new();
    for index in 0..forms.map_or(1, Vec::len) {
        let form = forms.map(|rows| &rows[index]);
        let face_id = form.and_then(variant_face_id);
        let ids = form
            .map(|v| u32_array_field(v, &["ids"]))
            .unwrap_or_default();
        let alias = variant_name_alias(&aliases, face_id);
        let alias_cn = alias.and_then(|a| a.name_cn.as_ref());
        let alias_jp = alias.and_then(|a| a.name_jp.as_ref());
        let alias_tw = alias.and_then(|a| a.name_tw.as_ref());
        let names = |name: Option<&String>, server| {
            variant_recognition_names(
                name.map(String::as_str).unwrap_or_default(),
                &aliases,
                &ids,
                server,
            )
        };
        let form_nps = form.map(variant_np_names);
        let cn_nps = summary_np_names(s, form_nps.as_deref(), Server::Cn);
        let tw_nps = summary_np_names(s, form_nps.as_deref(), Server::Tw);
        let jp_nps = form_nps.unwrap_or_else(|| summary_np_names(s, None, Server::Jp));
        let display_np = match form {
            Some(_) => cn_nps.last().or(jp_nps.last()).cloned(),
            None => first_np_name(s),
        };
        entries.push(ServantInfo {
            id,
            atlas_id,
            class_id: u32_field(s, &["classId"]),
            class_name: class_name.to_lowercase(),
            class: display_class_name(&class_name),
            rarity,
            servant_type: servant_type.clone(),
            form_index: index,
            variant_key: form.map_or_else(|| id.to_string(), |_| format!("{id}:{}", index + 1)),
            face_id,
            recognition_names_cn: names(cn_server.as_ref().or(cn.as_ref()), Server::Cn),
            recognition_names_jp: names(jp.as_ref(), Server::Jp),
            recognition_names_tw: names(tw.as_ref(), Server::Tw),
            recognition_np_names_cn: cn_nps,
            recognition_np_names_jp: jp_nps,
            recognition_np_names_tw: tw_nps,
            portrait_ids: ids,
            name_cn: alias_cn.or(alias_jp).unwrap_or(base).clone(),
            search_names: Vec::new(),
            name_cn_server: if alias_cn.is_some() || alias_jp.is_some() {
                None
            } else {
                cn_server.clone()
            },
            name_jp: alias_jp.or(jp.as_ref()).unwrap_or(base).clone(),
            name_tw: if alias.is_some() {
                alias_tw.cloned()
            } else {
                tw.clone()
            },
            name_en: string_field(s, &["nameEN", "name_en", "name"]).unwrap_or_default(),
            name_other: string_field(s, &["nameOther", "name_other"]),
            over_write_servant_names: aliases.clone(),
            noble_phantasm_name: display_np,
            noble_phantasm_card: first_np_card(s),
        });
    }
    Some(entries)
}

pub(super) fn shared_servants() -> Result<Arc<Vec<ServantInfo>>, String> {
    static SHARED: CatalogCache<Vec<ServantInfo>> = CatalogCache::new();
    SHARED.get_or_try_init(|| {
        let raw: Vec<Value> = catalog_json("servants.json")?;
        let forms = variants_raw_data(Server::Jp)?;
        let mut entries = Vec::new();
        for (index, row) in raw.iter().enumerate() {
            if let Some(forms) = expand_servant(row, &forms) {
                entries.extend(forms);
            } else {
                eprintln!("[servants] dropping entry at index {index}: missing or invalid fields");
            }
        }
        Ok(entries)
    })
}

pub(crate) fn servants_data() -> Result<Arc<Vec<ServantInfo>>, String> {
    servants_data_for_server(Server::Jp)
}

fn apply_regional_nps(entries: &mut [ServantInfo], region: Server, variants: &Variants) {
    for entry in entries {
        let names = match region {
            Server::Cn => &mut entry.recognition_np_names_cn,
            Server::Tw => &mut entry.recognition_np_names_tw,
            Server::Jp => unreachable!(),
        };
        if let Some(translations) = variants
            .get(&entry.id)
            .and_then(|forms| forms.get(entry.form_index))
            .map(variant_np_names)
            .filter(|labels| !labels.is_empty())
        {
            *names = translations;
        }
        if let Some(name) = names.last() {
            entry.noble_phantasm_name = Some(name.clone());
        }
    }
}

pub(crate) fn servants_data_for_server(server: Server) -> Result<Arc<Vec<ServantInfo>>, String> {
    static VIEWS: ServerCatalogCache<Vec<ServantInfo>> = ServerCatalogCache::new();
    let language = display_order(server)[0];
    VIEWS.for_server(language).get_or_try_init(|| {
        let mut entries = shared_servants()?.as_ref().clone();
        for &region in display_order(server).iter().rev() {
            if region == Server::Jp {
                continue; // Already populated from the shared form.
            }
            let variants = match variants_raw_data(region) {
                Ok(data) => data,
                Err(error) if region == language => return Err(error),
                Err(error) => {
                    eprintln!("[servants] optional {region} translation unavailable: {error}");
                    continue;
                }
            };
            apply_regional_nps(&mut entries, region, &variants);
        }
        Ok(entries)
    })
}

pub(crate) fn servant_np_card(id: u32) -> Option<String> {
    shared_servants()
        .ok()?
        .iter()
        .find(|s| s.id == id)?
        .noble_phantasm_card
        .clone()
}

#[cfg(test)]
pub(crate) fn selectable_servants_data() -> Result<Arc<Vec<ServantInfo>>, String> {
    selectable_servants_for_server(Server::Jp)
}

#[tauri::command]
pub(crate) fn get_servants(
    server: crate::ProfileState<std::sync::Mutex<Server>>,
) -> Result<Vec<ServantInfo>, String> {
    let server = *server.lock().unwrap();
    Ok(selectable_servants_for_server(server)?
        .iter()
        .map(|s| s.for_picker(server))
        .collect())
}

pub(crate) fn selectable_servants_for_server(
    server: Server,
) -> Result<Arc<Vec<ServantInfo>>, String> {
    static SELECTABLE: ServerCatalogCache<Vec<ServantInfo>> = ServerCatalogCache::new();
    SELECTABLE
        .for_server(display_order(server)[0])
        .get_or_try_init(|| {
            Ok(servants_data_for_server(server)?
                .iter()
                .filter(|s| is_selectable_servant_type(&s.servant_type))
                .cloned()
                .collect())
        })
}

#[cfg(test)]
mod tests;
