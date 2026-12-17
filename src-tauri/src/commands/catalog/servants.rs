//! Servant catalog parsing and variant expansion.

use super::data::{catalog_json, CatalogCache};
use super::portraits::pick_faces_desc_in;
use crate::commands::runtime::resolve_servant_assets_dir;
use crate::enhancement_runner::EnhancementTarget;
use crate::server::Server;
use std::collections::HashMap;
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

pub(crate) fn load_servant_enhancement_target(
    app: &tauri::AppHandle,
    entry_id: &str,
    variant_key: &str,
    target_level: u32,
    two_exp: bool,
    face_key: Option<&str>,
) -> Result<crate::servant_enhancement::ServantEnhancementTarget, String> {
    let servants = servants_data()?;
    let servant = servants
        .iter()
        .find(|s| s.variant_key == variant_key)
        .ok_or_else(|| format!("未找到目标从者 variantKey: {variant_key}"))?;
    let root = resolve_servant_assets_dir(app)
        .ok_or_else(|| "未找到从者资源目录，无法进行头像匹配".to_string())?;
    let servant_dir = root.join(servant.id.to_string());
    let mut face_template_paths: Vec<(String, std::path::PathBuf)> = pick_faces_desc_in(&servant_dir)
        .into_iter()
        .filter_map(|path| {
            let key = path.file_stem()?.to_str()?.to_string();
            Some((key, path))
        })
        .collect();
    if let Some(face_key) = face_key.filter(|value| !value.is_empty()) {
        face_template_paths.retain(|(key, _)| key == face_key);
    }
    if face_template_paths.is_empty() {
        return Err(format!(
            "缺少从者头像模板资源，无法在无名称列表中自动选择: {} ({})",
            servant.name_cn, servant.variant_key
        ));
    }
    Ok(crate::servant_enhancement::ServantEnhancementTarget {
        entry_id: entry_id.to_string(),
        servant_id: servant.id,
        variant_key: servant.variant_key.clone(),
        name_cn: servant.name_cn.clone(),
        class_name: servant.class.clone(),
        rarity: servant.rarity,
        target_level: crate::servant_enhancement::normalize_level(target_level),
        two_exp,
        face_key: face_key.map(str::to_string),
        face_template_paths,
    })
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
    preferred_cn_name(entry).or_else(|| string_field(entry, &["name"]))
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

pub(crate) fn last_variant_np_name(variant: &serde_json::Value) -> Option<String> {
    variant_np_names(variant).into_iter().next_back()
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

pub(crate) fn servants_data() -> Result<Arc<Vec<ServantInfo>>, String> {
    servants_data_for_server(Server::Jp)
}

pub(crate) fn servants_data_for_server(server: Server) -> Result<Arc<Vec<ServantInfo>>, String> {
    static SERVANTS: CatalogCache<Vec<ServantInfo>> = CatalogCache::new();
    static TW_SERVANTS: CatalogCache<Vec<ServantInfo>> = CatalogCache::new();
    let (cache, variants, localized_variants) = if server == Server::Tw {
        (
            &TW_SERVANTS,
            "servants_variants_tw.json",
            None,
        )
    } else {
        (
            &SERVANTS,
            "servants_variants.json",
            Some("servants_variants_cn.json"),
        )
    };
    cache.get_or_try_init(|| {
        let raw: Vec<serde_json::Value> =
            catalog_json("servants.json")?;
        let variants_raw: Vec<serde_json::Value> =
            catalog_json(variants)?;
        let variants_cn_raw: Vec<serde_json::Value> =
            localized_variants.map(catalog_json).transpose()?.unwrap_or_default();
        let variants_by_id: HashMap<u32, Vec<serde_json::Value>> = variants_raw
            .into_iter()
            .filter_map(|entry| {
                let id = entry.get("id")?.as_u64()? as u32;
                let variants = entry.get("variants")?.as_array()?.clone();
                Some((id, variants))
            })
            .collect();
        let cn_variants_by_id: HashMap<u32, Vec<serde_json::Value>> = variants_cn_raw
            .into_iter()
            .filter_map(|entry| {
                let id = entry.get("id")?.as_u64()? as u32;
                let variants = entry.get("variants")?.as_array()?.clone();
                Some((id, variants))
            })
            .collect();

        Ok(raw.iter()
            .enumerate()
            .flat_map(|(idx, s)| {
                let result = (|| {
                    let id = u32_field(s, &["collectionNo", "id"])?;
                    let atlas_id = u32_field(s, &["id"])?;
                    let name_tw = string_field(s, &["nameTW"]);
                    let name_cn = if server == Server::Tw {
                        name_tw.clone()
                    } else {
                        string_field(s, &["nameCN", "name_cn"])
                    }?;
                    let name_cn_server = string_field(s, &["nameCNServer", "name_cn_server"]);
                    let name_jp = string_field(s, &["nameJP", "name_jp"]).or_else(|| name_tw.clone())?;
                    let name_en = string_field(s, &["nameEN", "name_en", "name"]).unwrap_or_default();
                    let name_other = string_field(s, &["nameOther", "name_other"]);
                    let over_write_servant_names = servant_name_aliases(s);
                    let servant_type = string_field(s, &["type"])?;

                    let (class, rarity) = if let Some(class_name) =
                        string_field(s, &["className", "class"])
                    {
                        let rarity = u32_field(s, &["rarity"])?;
                        (display_class_name(&class_name), rarity)
                    } else {
                        let base_stats = s.get("base_stats")?.as_object()?;
                        if let Some(cls) = base_stats.get("class") {
                            let class = cls.as_str()?.to_string();
                            let rarity = base_stats.get("rarity")?.as_u64()? as u32;
                            (class, rarity)
                        } else {
                            let first_variant = base_stats.values().next()?.as_object()?;
                            let class = first_variant.get("class")?.as_str()?.to_string();
                            let rarity = first_variant.get("rarity")?.as_u64()? as u32;
                            (class, rarity)
                        }
                    };

                    let base_np = first_np_name(s);
                    let base_np_card = first_np_card(s);
                    let variants = variants_by_id.get(&id);
                    let cn_variants = cn_variants_by_id.get(&id);
                    let infos: Vec<ServantInfo> = if let Some(variants) = variants {
                        variants
                            .iter()
                            .enumerate()
                            .map(|(variant_idx, variant)| {
                                let np_variant = cn_variants
                                    .and_then(|entries| entries.get(variant_idx))
                                    .unwrap_or(variant);
                                let portrait_ids = u32_array_field(variant, &["ids"]);
                                let face_id = variant_face_id(variant);
                                let recognition_names_cn = variant_recognition_names(
                                    name_cn_server.as_deref().unwrap_or(&name_cn),
                                    &over_write_servant_names,
                                    &portrait_ids,
                                    Server::Cn,
                                );
                                let recognition_names_jp = variant_recognition_names(
                                    &name_jp,
                                    &over_write_servant_names,
                                    &portrait_ids,
                                    Server::Jp,
                                );
                                let recognition_names_tw = name_tw.as_ref().map_or_else(Vec::new, |name|
                                    variant_recognition_names(name, &over_write_servant_names, &portrait_ids, Server::Tw)
                                );
                                let recognition_np_names_cn = variant_np_names(np_variant);
                                let recognition_np_names_jp = variant_np_names(variant);
                                let name_alias =
                                    variant_name_alias(&over_write_servant_names, face_id);
                                let variant_name_tw = face_id.and_then(|id| {
                                    over_write_servant_names.iter()
                                        .filter(|alias| alias.ids.contains(&id))
                                        .find_map(|alias| alias.name_tw.clone())
                                }).or_else(|| name_tw.clone());
                                let variant_name_cn = name_alias
                                    .and_then(|alias| alias.name_cn.clone())
                                    .unwrap_or_else(|| name_cn.clone());
                                let variant_name_jp = name_alias
                                    .and_then(|alias| alias.name_jp.clone())
                                    .unwrap_or_else(|| name_jp.clone());
                                let variant_name_cn_server = if name_alias
                                    .is_some_and(|alias| alias.name_cn.is_some())
                                {
                                    None
                                } else {
                                    name_cn_server.clone()
                                };
                                ServantInfo {
                                    id,
                                    atlas_id,
                                    servant_type: servant_type.clone(),
                                    variant_key: format!("{id}:{}", variant_idx + 1),
                                    face_id,
                                    portrait_ids,
                                    recognition_names_cn,
                                    recognition_names_jp,
                                    recognition_np_names_cn,
                                    recognition_np_names_jp,
                                    recognition_names_tw,
                                    recognition_np_names_tw: if server == Server::Tw { variant_np_names(variant) } else { Vec::new() },
                                    name_cn: if server == Server::Tw {
                                        variant_name_tw.clone().unwrap_or(variant_name_cn)
                                    } else {
                                        variant_name_cn
                                    },
                                    name_tw: variant_name_tw,
                                    name_cn_server: variant_name_cn_server,
                                    name_jp: variant_name_jp,
                                    name_en: name_en.clone(),
                                    name_other: name_other.clone(),
                                    over_write_servant_names: over_write_servant_names.clone(),
                                    class: class.clone(),
                                    rarity,
                                    noble_phantasm_name: last_variant_np_name(np_variant)
                                        .or_else(|| base_np.clone()),
                                    noble_phantasm_card: base_np_card.clone(),
                                }
                            })
                            .collect()
                    } else {
                        vec![ServantInfo {
                            id,
                            atlas_id,
                            servant_type,
                            variant_key: id.to_string(),
                            face_id: None,
                            portrait_ids: Vec::new(),
                            recognition_names_cn: variant_recognition_names(
                                name_cn_server.as_deref().unwrap_or(&name_cn),
                                &over_write_servant_names,
                                &[],
                                Server::Cn,
                            ),
                            recognition_names_jp: variant_recognition_names(
                                &name_jp,
                                &over_write_servant_names,
                                &[],
                                Server::Jp,
                            ),
                            recognition_np_names_cn: Vec::new(),
                            recognition_np_names_jp: Vec::new(),
                            recognition_names_tw: name_tw.iter().cloned().collect(),
                            recognition_np_names_tw: Vec::new(),
                            name_tw,
                            name_cn,
                            name_cn_server,
                            name_jp,
                            name_en,
                            name_other,
                            over_write_servant_names,
                            class,
                            rarity,
                            noble_phantasm_name: base_np,
                            noble_phantasm_card: base_np_card,
                        }]
                    };
                    Some(infos)
                })();

                if result.is_none() {
                    let id_hint = s
                        .get("collectionNo")
                        .or_else(|| s.get("id"))
                        .and_then(|v| v.as_u64());
                    eprintln!(
                        "[servants] dropping entry at index {idx} (id={id_hint:?}): missing or invalid fields"
                    );
                }
                result.unwrap_or_default()
            })
            .collect())
    })
}

pub(crate) fn servant_np_card(id: u32) -> Option<String> {
    servants_data()
        .ok()?
        .iter()
        .find(|servant| servant.id == id)
        .and_then(|servant| servant.noble_phantasm_card.clone())
}

pub(crate) fn selectable_servants_data() -> Result<Arc<Vec<ServantInfo>>, String> {
    static SELECTABLE_SERVANTS: CatalogCache<Vec<ServantInfo>> = CatalogCache::new();
    SELECTABLE_SERVANTS.get_or_try_init(|| {
        Ok(servants_data()?
            .iter()
            .filter(|servant| is_selectable_servant_type(&servant.servant_type))
            .cloned()
            .collect())
    })
}

#[tauri::command]
pub(crate) fn get_servants(
    server: crate::ProfileState<std::sync::Mutex<Server>>,
) -> Result<Vec<ServantInfo>, String> {
    Ok(selectable_servants_for_server(*server.lock().unwrap())?
        .as_ref()
        .clone())
}

pub(crate) fn selectable_servants_for_server(
    server: Server,
) -> Result<Arc<Vec<ServantInfo>>, String> {
    if server != Server::Tw {
        return selectable_servants_data();
    }
    static SELECTABLE_TW: CatalogCache<Vec<ServantInfo>> = CatalogCache::new();
    SELECTABLE_TW.get_or_try_init(|| {
        Ok(servants_data_for_server(server)?
            .iter()
            .filter(|servant| is_selectable_servant_type(&servant.servant_type))
            .cloned()
            .collect())
    })
}
