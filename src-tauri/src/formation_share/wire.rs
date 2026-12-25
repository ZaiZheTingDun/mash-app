//! Protocol v1 field dictionary and defaults. Keep published field meanings stable.

use super::identity::REFERENCES;
use super::OWNED_GRAND_FEATURE;
use serde::de::{self, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::fmt;

// The same spelling has the same meaning at every depth. Short names are a
// transport concern; application models and IPC retain descriptive names.
const FIELDS: &[(&str, &str)] = &[
    ("project", "p"),
    ("battleScenes", "b"),
    ("advancedBattleScenes", "ab"),
    ("id", "i"),
    ("name", "n"),
    ("slots", "s"),
    ("type", "t"),
    ("servantId", "sv"),
    ("servantVariantKey", "vk"),
    ("craftEssenceId", "ce"),
    ("craftEssenceIds", "ces"),
    ("craftEssenceMultiSelect", "cm"),
    ("craftEssenceMlbRequired", "mlb"),
    ("ownedGrandMode", "og"),
    ("emptyGrandMode", "eg"),
    ("ownedGrandBondCraftEssenceId", "ogb"),
    ("ownedGrandCraftEssenceId", "ogc"),
    ("advancedMode", "am"),
    ("supportServantId", "ss"),
    ("supportServantVariantKey", "sk"),
    ("supportGrandMode", "gm"),
    ("supportGrandCraftEssenceIds", "gc"),
    ("supportGrandCraftEssenceIdLists", "gcs"),
    ("supportGrandCraftEssenceMlbRequired", "gml"),
    ("supportGrandBondCeMode", "gb"),
    ("grandClass", "cl"),
    ("grandServants", "gs"),
    ("grandCardStrategy", "g"),
    ("supportServantLevelMin", "sl"),
    ("supportNoblePhantasmLevelMin", "sn"),
    ("supportStarMapScoreMin", "sm"),
    ("supportGrandStarMapScoreMin", "sg"),
    ("supportSkillLevelMins", "ssl"),
    ("supportAppendSkillLevelMins", "sa"),
    ("disableAutoSkillTargetRecognition", "dt"),
    ("mysticCodeId", "mc"),
    ("preferHigherCriticalChance", "pc"),
    ("turns", "ts"),
    ("preparationActions", "a"),
    ("enemyTarget", "et"),
    ("attackPriority", "ap"),
    ("attackMode", "at"),
    ("criticalStrategy", "cs"),
    ("advancedCardStrategy", "ac"),
    ("memberPriority", "mp"),
    ("chainPriority", "cp"),
    ("customRules", "cr"),
    ("servant", "sr"),
    ("servantMemberId", "m"),
    ("servantIsSupport", "su"),
    ("skill", "k"),
    ("skillFormId", "kf"),
    ("skillSelection", "ks"),
    ("target", "to"),
    ("targetMemberId", "tm"),
    ("targetServantId", "tv"),
    ("targetIsSupport", "tu"),
    ("orderChange", "oc"),
    ("front", "fr"),
    ("frontMemberId", "fm"),
    ("frontServantId", "fv"),
    ("frontIsSupport", "fu"),
    ("back", "bk"),
    ("backMemberId", "bm"),
    ("backServantId", "bv"),
    ("backIsSupport", "bu"),
    ("spell", "sp"),
    ("card", "cd"),
    ("memberId", "mi"),
    ("isSupport", "u"),
    ("slotIndex", "si"),
    ("grandServant", "gr"),
    ("kind", "kd"),
    ("color", "co"),
    ("commandCodeId", "cci"),
    ("npCard", "np"),
    ("priority", "pr"),
    ("role", "ro"),
    ("index", "ix"),
    ("optionCount", "ct"),
    ("label", "lb"),
    ("npConditionGroups", "nc"),
    ("commandConditionGroups", "cc"),
    ("actions", "as"),
    ("ready", "rd"),
    ("cards", "cds"),
    ("slot", "snr"),
    ("suit", "st"),
    ("minCritChance", "ccr"),
    ("mainOutput", "mo"),
    ("outputType", "ot"),
    ("grandAutoOrderChange", "go"),
    ("commandConditions", "ccs"),
    ("controlActions", "ca"),
    ("startupActions", "start"),
    ("rules", "r"),
];

const PROJECT_FIELDS: &[&str] = &[
    "name",
    "slots",
    "advancedMode",
    "supportServantId",
    "supportServantVariantKey",
    "supportGrandMode",
    "supportGrandCraftEssenceIds",
    "supportGrandCraftEssenceIdLists",
    "supportGrandCraftEssenceMlbRequired",
    "supportGrandBondCeMode",
    "grandClass",
    "grandServants",
    "grandCardStrategy",
    "supportServantLevelMin",
    "supportNoblePhantasmLevelMin",
    "supportStarMapScoreMin",
    "supportGrandStarMapScoreMin",
    "supportSkillLevelMins",
    "supportAppendSkillLevelMins",
    "disableAutoSkillTargetRecognition",
    "mysticCodeId",
    "preferHigherCriticalChance",
];

fn project_defaults() -> Value {
    json!({
        "advancedMode":false, "supportServantId":null, "supportServantVariantKey":null,
        "supportGrandMode":false, "supportGrandCraftEssenceIds":[null,null,null],
        "supportGrandCraftEssenceIdLists":[[],[],[]], "supportGrandCraftEssenceMlbRequired":[true,true,true],
        "supportGrandBondCeMode":"any", "grandClass":"saber", "grandServants":[],
        "grandCardStrategy":{"chainPriority":["mainBraveChain","mainReadyNp","deputyBraveChain","mainColorChain","deputyColorChain","fallback"],"customRules":[]},
        "supportServantLevelMin":null, "supportNoblePhantasmLevelMin":null,
        "supportStarMapScoreMin":null, "supportGrandStarMapScoreMin":null,
        "supportSkillLevelMins":[null,null,null], "supportAppendSkillLevelMins":[null,null,null,null,null],
        "disableAutoSkillTargetRecognition":false, "mysticCodeId":null,
        "preferHigherCriticalChance":false
    })
}

fn slot_defaults() -> Value {
    json!({"type":"servant","servantId":null,"servantVariantKey":null,"craftEssenceId":null,"craftEssenceIds":[],"craftEssenceMultiSelect":false,"craftEssenceMlbRequired":true})
}

fn turn_defaults() -> Value {
    json!({"preparationActions":[],"attackPriority":[],"attackMode":"normal","criticalStrategy":{"memberPriority":[],"chainPriority":["mighty","buster","arts","quick"]},"advancedCardStrategy":{"customRules":[]}})
}

pub(super) fn portable_entry(input: &Value) -> Result<Value, String> {
    let project = input["project"].as_object().ok_or("编队缺少项目配置")?;
    const LOCAL_FIELDS: &[&str] = &[
        "id",
        "repeatMission",
        "repeatMode",
        "repeatCount",
        "apRecoveryItems",
        "apRecoveryOrder",
        "apRecoveryLimits",
        "server",
        "sourceServer",
        "region",
        "recognitionSettings",
    ];
    for key in project.keys() {
        if !PROJECT_FIELDS.contains(&key.as_str()) && !LOCAL_FIELDS.contains(&key.as_str()) {
            return Err(format!("分享协议尚未支持项目字段：{key}"));
        }
    }
    let portable: Map<String, Value> = project
        .iter()
        .filter(|(key, _)| PROJECT_FIELDS.contains(&key.as_str()))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    Ok(json!({
        "project":portable,
        "battleScenes":input.get("battleScenes").cloned().unwrap_or(json!([])),
        "advancedBattleScenes":input.get("advancedBattleScenes").cloned().unwrap_or(json!([]))
    }))
}

pub(super) fn required_features(entry: &Value) -> Vec<u8> {
    let mut flags = [false; 4];
    let grand_scenes = entry["advancedBattleScenes"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    flags[0] = entry["project"]["advancedMode"] == true || !grand_scenes.is_empty();
    flags[1] = entry["project"]["supportGrandMode"] == true
        || entry["project"]["grandServants"]
            .as_array()
            .is_some_and(|a| !a.is_empty());
    let defaults = project_defaults();
    for key in [
        "grandClass",
        "grandCardStrategy",
        "supportGrandCraftEssenceIds",
        "supportGrandCraftEssenceIdLists",
        "supportGrandCraftEssenceMlbRequired",
        "supportGrandBondCeMode",
    ] {
        flags[1] |= entry["project"]
            .get(key)
            .is_some_and(|value| !value.is_null() && Some(value) != defaults.get(key));
    }
    fn walk(
        value: &Value,
        flags: &mut [bool; 4],
        command_codes: &mut bool,
        skill_forms: &mut bool,
    ) {
        match value {
            Value::Object(object) => {
                *command_codes |= object.get("commandCodeId").is_some_and(|id| !id.is_null());
                *skill_forms |= object.get("skillFormId").is_some_and(|id| !id.is_null());
                flags[2] |= object.get("skillSelection").is_some_and(|v| !v.is_null());
                flags[1] |= object.get("grandServant") == Some(&Value::Bool(true));
                flags[1] |= object
                    .get("grandCardStrategy")
                    .is_some_and(|v| !v.is_null() && v != &project_defaults()["grandCardStrategy"]);
                flags[3] |= object
                    .get("attackMode")
                    .and_then(Value::as_str)
                    .is_some_and(|v| v != "normal");
                flags[3] |= object
                    .get("advancedCardStrategy")
                    .is_some_and(|v| v["customRules"].as_array().is_some_and(|a| !a.is_empty()));
                flags[3] |= object
                    .get("criticalStrategy")
                    .is_some_and(|v| v != &turn_defaults()["criticalStrategy"]);
                for value in object.values() {
                    walk(value, flags, command_codes, skill_forms);
                }
            }
            Value::Array(values) => {
                for value in values {
                    walk(value, flags, command_codes, skill_forms);
                }
            }
            _ => {}
        }
    }
    let mut command_codes = false;
    let mut skill_forms = false;
    walk(entry, &mut flags, &mut command_codes, &mut skill_forms);
    let mut features: Vec<u8> = flags
        .iter()
        .enumerate()
        .filter_map(|(i, required)| required.then_some(i as u8 + 1))
        .collect();
    if entry["project"]["slots"].as_array().is_some_and(|slots| {
        slots.iter().any(|slot| {
            slot["ownedGrandMode"] == true
                || !slot["ownedGrandBondCraftEssenceId"].is_null()
                || !slot["ownedGrandCraftEssenceId"].is_null()
        })
    }) {
        features.push(OWNED_GRAND_FEATURE);
    }
    if command_codes {
        features.push(super::COMMAND_CODE_FEATURE);
    }
    // Both keys already exist for ordinary battles. Only their use on a Grand
    // turn requires a new reader, even if a saved priority is currently hidden.
    if grand_scenes
        .iter()
        .filter_map(|scene| scene["turns"].as_array())
        .flatten()
        .any(|turn| {
            turn["attackMode"] == "normal"
                || turn["attackPriority"]
                    .as_array()
                    .is_some_and(|p| !p.is_empty())
        })
    {
        features.push(super::GRAND_NORMAL_ATTACK_FEATURE);
    }
    // Ordinary slots omit the preset. Existing readers can still import
    // them, even when a filled slot uses the older owned Grand feature.
    if entry["project"]["slots"]
        .as_array()
        .is_some_and(|slots| slots.iter().any(|slot| !slot["emptyGrandMode"].is_null()))
    {
        features.push(super::EMPTY_GRAND_MODE_FEATURE);
    }
    if skill_forms {
        features.push(super::SKILL_FORM_FEATURE);
    }
    features
}

pub(super) fn pack(mut entry: Value) -> Result<Value, String> {
    let mut ids = HashMap::new();
    for slot in entry["project"]["slots"].as_array().ok_or("编队缺少槽位")? {
        let id = slot["id"].as_str().ok_or("成员标识无效")?;
        ids.insert(id.to_string(), ids.len() as u64 + 1);
    }
    remove_defaults(&mut entry["project"], &project_defaults());
    if let Some(slots) = entry["project"]["slots"].as_array_mut() {
        for slot in slots {
            remove_defaults(slot, &slot_defaults());
        }
    }
    if let Some(scenes) = entry["battleScenes"].as_array_mut() {
        for scene in scenes {
            if let Some(turns) = scene.get_mut("turns").and_then(Value::as_array_mut) {
                for turn in turns {
                    remove_defaults(turn, &turn_defaults());
                }
            }
        }
    }
    transform(entry, true, &mut ids)
}

pub(super) fn unpack(entry: Value) -> Result<Value, String> {
    let mut entry = transform(entry, false, &mut HashMap::new())?;
    let project = entry
        .get_mut("project")
        .filter(|v| v.is_object())
        .ok_or("分享码缺少编队配置")?;
    add_defaults(project, &project_defaults());
    project["id"] = json!("formation-share");
    if let Some(slots) = project["slots"].as_array_mut() {
        for slot in slots {
            add_defaults(slot, &slot_defaults());
        }
    }
    for key in ["battleScenes", "advancedBattleScenes"] {
        entry
            .as_object_mut()
            .unwrap()
            .entry(key)
            .or_insert(json!([]));
    }
    if let Some(scenes) = entry["battleScenes"].as_array_mut() {
        for scene in scenes {
            if let Some(turns) = scene.get_mut("turns").and_then(Value::as_array_mut) {
                for turn in turns {
                    add_defaults(turn, &turn_defaults());
                }
            }
        }
    }
    Ok(entry)
}

fn remove_defaults(value: &mut Value, defaults: &Value) {
    if let Some(object) = value.as_object_mut() {
        object.retain(|key, value| defaults.get(key) != Some(value));
    }
}

fn add_defaults(value: &mut Value, defaults: &Value) {
    if let Some(object) = value.as_object_mut() {
        for (key, value) in defaults.as_object().unwrap() {
            object.entry(key.clone()).or_insert_with(|| value.clone());
        }
    }
}

fn transform(value: Value, packing: bool, ids: &mut HashMap<String, u64>) -> Result<Value, String> {
    match value {
        Value::Object(object) => {
            let mut output = Map::new();
            for (key, mut value) in object {
                let pair = FIELDS
                    .iter()
                    .find(|(long, short)| if packing { *long == key } else { *short == key })
                    .ok_or_else(|| format!("无法识别的分享协议字段：{key}"))?;
                let (long, output_key) = if packing {
                    (pair.0, pair.1)
                } else {
                    (pair.0, pair.0)
                };
                if packing && (value.is_null() || value.as_array().is_some_and(Vec::is_empty)) {
                    continue;
                }
                if (long == "id" || REFERENCES.contains(&long)) && !value.is_null() {
                    value = if packing {
                        let id = value.as_str().ok_or("成员或行动标识格式错误")?;
                        let next = ids.len() as u64 + 1;
                        json!(*ids.entry(id.into()).or_insert(next))
                    } else {
                        let id = value
                            .as_u64()
                            .filter(|id| *id > 0 && *id <= 25_000)
                            .ok_or("分享码中的成员或行动标识无效")?;
                        json!(format!("share-{id}"))
                    };
                }
                output.insert(output_key.into(), transform(value, packing, ids)?);
            }
            Ok(Value::Object(output))
        }
        Value::Array(values) => values
            .into_iter()
            .map(|value| transform(value, packing, ids))
            .collect::<Result<Vec<_>, _>>()
            .map(Value::Array),
        other => Ok(other),
    }
}

/// Unlike Value's default deserializer, reject duplicate keys before a later
/// field can hide an earlier one. serde_json retains its recursion limit.
pub(super) struct StrictValue(pub Value);

impl<'de> Deserialize<'de> for StrictValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct StrictVisitor;
        impl<'de> Visitor<'de> for StrictVisitor {
            type Value = StrictValue;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("无重复字段的 JSON")
            }
            fn visit_bool<E: de::Error>(self, value: bool) -> Result<Self::Value, E> {
                Ok(StrictValue(json!(value)))
            }
            fn visit_i64<E: de::Error>(self, value: i64) -> Result<Self::Value, E> {
                Ok(StrictValue(json!(value)))
            }
            fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
                Ok(StrictValue(json!(value)))
            }
            fn visit_f64<E: de::Error>(self, value: f64) -> Result<Self::Value, E> {
                Ok(StrictValue(json!(value)))
            }
            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
                Ok(StrictValue(json!(value)))
            }
            fn visit_string<E: de::Error>(self, value: String) -> Result<Self::Value, E> {
                Ok(StrictValue(json!(value)))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
                Ok(StrictValue(Value::Null))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut access: A) -> Result<Self::Value, A::Error> {
                let mut values = Vec::new();
                while let Some(value) = access.next_element::<StrictValue>()? {
                    values.push(value.0);
                }
                Ok(StrictValue(Value::Array(values)))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut access: A) -> Result<Self::Value, A::Error> {
                let mut values = Map::new();
                while let Some(key) = access.next_key::<String>()? {
                    if values.contains_key(&key) {
                        return Err(de::Error::custom(format!("重复字段：{key}")));
                    }
                    values.insert(key, access.next_value::<StrictValue>()?.0);
                }
                Ok(StrictValue(Value::Object(values)))
            }
        }
        deserializer.deserialize_any(StrictVisitor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn v1_dictionary_and_defaults_match_protocol_fixtures() {
        let expected: HashMap<String, String> =
            serde_json::from_str(include_str!("fixtures/v1-fields.json")).unwrap();
        let longs = FIELDS.iter().map(|(long, _)| *long).collect::<HashSet<_>>();
        let shorts = FIELDS
            .iter()
            .map(|(_, short)| *short)
            .collect::<HashSet<_>>();
        assert_eq!(longs.len(), FIELDS.len());
        assert_eq!(shorts.len(), FIELDS.len());
        let actual = FIELDS
            .iter()
            .map(|(long, short)| (long.to_string(), short.to_string()))
            .collect::<HashMap<_, _>>();
        assert_eq!(actual, expected);
        for local in [
            "recognitionSettings",
            "supportClassFilterMode",
            "repeatMission",
            "repeatMode",
            "repeatCount",
            "apRecoveryItems",
            "apRecoveryOrder",
            "apRecoveryLimits",
        ] {
            assert!(!longs.contains(local), "local field in protocol: {local}");
        }
        let defaults: Value =
            serde_json::from_str(include_str!("fixtures/v1-defaults.json")).unwrap();
        assert_eq!(
            defaults,
            json!({"project":project_defaults(),"slot":slot_defaults(),"turn":turn_defaults()})
        );
    }
}
