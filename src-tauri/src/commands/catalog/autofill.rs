//! Translate installed regional catalog fields into the planner's small rule vocabulary.
use super::data::{catalog_json, CatalogCache};
use super::summaries::{ce_display_name, Bonus, RegionBonuses};
use crate::bond_team_autofill::rules::{Effect, Equipment};
use crate::Server;
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Arc;

#[derive(Default, Deserialize)]
#[serde(default)]
struct Overrides<T> {
    ascension: BTreeMap<u32, T>,
    costume: BTreeMap<u32, T>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PlannerServant {
    #[serde(default)]
    pub id: u64,
    pub collection_no: u32,
    #[serde(default)]
    pub class_name: String,
    #[serde(rename = "type")]
    pub kind: String,
    cost: Option<u32>,
    #[serde(default)]
    traits: HashMap<Server, Option<Vec<u32>>>,
    #[serde(default)]
    cost_overrides: HashMap<Server, Option<Overrides<u32>>>,
    #[serde(default)]
    trait_overrides: HashMap<Server, Option<Overrides<Vec<u32>>>>,
    #[serde(default)]
    trait_add: HashMap<Server, Option<Vec<Value>>>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct FormFacts {
    pub cost: Option<u32>,
    pub traits: Vec<u32>,
    pub uncertain_traits: bool,
}

impl PlannerServant {
    pub fn facts(&self, server: Server, forms: &[u32], now: u64) -> FormFacts {
        let costs = self.cost_overrides.get(&server).and_then(Option::as_ref);
        let traits = self.trait_overrides.get(&server).and_then(Option::as_ref);
        let base_traits = self.traits.get(&server).and_then(Option::as_ref);
        let mut choices = forms.to_vec();
        // No explicit form: consider every known override together with the base form.
        if choices.is_empty() {
            choices.extend(1..=5);
            if let Some(c) = costs {
                choices.extend(c.costume.keys().copied());
                choices.extend(c.ascension.keys().map(|n| n + 1));
            }
            if let Some(t) = traits {
                choices.extend(t.costume.keys().copied());
                choices.extend(t.ascension.keys().map(|n| n + 1));
            }
        }
        let mut prices = Vec::new();
        let mut shared: Option<Vec<u32>> = None;
        let mut uncertain = base_traits.is_none();
        for form in choices {
            let costume = form > 5;
            let asc = form.saturating_sub(1);
            let cost = costs
                .and_then(|m| {
                    if costume {
                        m.costume.get(&form)
                    } else {
                        m.ascension.get(&asc)
                    }
                })
                .copied()
                .or(self.cost);
            prices.push(cost);
            let mut active = traits
                .and_then(|m| {
                    if costume {
                        m.costume.get(&form)
                    } else {
                        m.ascension.get(&asc)
                    }
                })
                .filter(|ids| !ids.is_empty())
                .or(base_traits)
                .cloned()
                .unwrap_or_default();
            if let Some(additions) = self.trait_add.get(&server).and_then(Option::as_ref) {
                for add in additions {
                    if add["startedAt"].as_u64().is_some_and(|v| now < v)
                        || add["endedAt"].as_u64().is_some_and(|v| v > 0 && now >= v)
                    {
                        continue;
                    }
                    let limit = add["limitCount"].as_i64().unwrap_or(-1);
                    if !costume && limit >= 0 && limit != i64::from(asc) {
                        continue;
                    }
                    if add["condType"] == "none"
                        && add["eventId"].as_u64() == Some(0)
                        && (!costume || limit < 0)
                    {
                        active.extend(
                            add["trait"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(|v| v.as_u64().and_then(|n| u32::try_from(n).ok())),
                        );
                    } else {
                        uncertain = true;
                    }
                }
            }
            active.sort_unstable();
            active.dedup();
            if let Some(previous) = &mut shared {
                uncertain |= *previous != active;
                previous.retain(|t| active.binary_search(t).is_ok());
            } else {
                shared = Some(active);
            }
        }
        let cost = prices
            .first()
            .copied()
            .flatten()
            .filter(|v| prices.iter().all(|p| *p == Some(*v)));
        FormFacts {
            cost,
            traits: shared.unwrap_or_default(),
            uncertain_traits: uncertain,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PlannerCe {
    #[serde(default)]
    pub id: u64,
    pub collection_no: u32,
    #[serde(default)]
    name: String,
    #[serde(rename = "name_cn")]
    name_cn: Option<String>,
    #[serde(rename = "name_tw")]
    name_tw: Option<String>,
    pub cost: Option<u32>,
    #[serde(default)]
    regions: HashMap<Server, Option<RegionBonuses>>,
    #[serde(default)]
    flag: String,
}

pub(crate) struct PlannerCatalog {
    pub servants: BTreeMap<u64, PlannerServant>,
    pub ces: BTreeMap<u64, PlannerCe>,
}

pub(crate) fn planner_catalog() -> Result<Arc<PlannerCatalog>, String> {
    static CACHE: CatalogCache<PlannerCatalog> = CatalogCache::new();
    CACHE.get_or_try_init(|| {
        let servants: Vec<PlannerServant> = catalog_json("servants.json")?;
        let ces: Vec<PlannerCe> = catalog_json("craft_essences.json")?;
        Ok(PlannerCatalog {
            servants: servants
                .into_iter()
                .filter(|s| matches!(s.kind.as_str(), "heroine" | "normal"))
                .map(|s| (s.id, s))
                .collect(),
            ces: ces.into_iter().map(|c| (c.id, c)).collect(),
        })
    })
}

fn trait_ids(v: &Value) -> Option<Vec<u32>> {
    v.as_array()?
        .iter()
        .map(|v| v["id"].as_u64()?.try_into().ok())
        .collect()
}

fn parse_effects(b: &Bonus, borrowed: bool, known: &mut bool) -> Vec<Effect> {
    let values = if borrowed {
        b.support_values.as_ref().unwrap_or(&b.values)
    } else {
        &b.values
    };
    if !values.iter().any(|v| v.percent.is_some_and(|p| p > 0.0)) {
        return vec![];
    }
    // These functions require a main-story or raid quest. The formation has
    // no quest context, even when the CE lists no EventId.
    if matches!(b.function_id, 8014 | 22974) {
        *known = false;
        return vec![];
    }
    let c = &b.conditions;
    let standard =
        c.is_null() && matches!(b.function_id, 90 | 91 | 93 | 96 | 97 | 98 | 5136 | 5607);
    let skill = &c["skill"];
    let func = &c["function"];
    let mut effects = Vec::new();
    if !standard
        && (!matches!(func["funcTargetType"].as_str(), Some("ptFull" | "self"))
            || func["funcquestTvals"]
                .as_array()
                .is_some_and(|a| !a.is_empty())
            || ["condQuestId", "condQuestPhase", "condLv"]
                .iter()
                .any(|k| skill[k].as_i64().unwrap_or(0) != 0)
            || c["extraPassive"].as_array().is_some_and(|a| !a.is_empty())
            || c["bindings"].as_array().is_some_and(|a| {
                a.iter().any(|v| {
                    ["eventId", "condQuestId", "condQuestPhase", "condLv"]
                        .iter()
                        .any(|k| v[k].as_i64().unwrap_or(0) != 0)
                        || v["releaseConditions"]
                            .as_array()
                            .is_some_and(|r| !r.is_empty())
                })
            }))
    {
        *known = false;
        return effects;
    }
    for value in values {
        let Some(p) = value.percent.filter(|p| *p > 0.0) else {
            continue;
        };
        if value.conditions.event_id != 0
            || value.conditions.extra.keys().any(|k| k != "Individuality")
        {
            *known = false;
            continue;
        }
        let (wearer_any, target_any) = if standard {
            (vec![], vec![])
        } else {
            let (Some(w), Some(t)) = (
                trait_ids(&skill["actIndividuality"]),
                trait_ids(&func["functvals"]),
            ) else {
                *known = false;
                continue;
            };
            (w, t)
        };
        let groups = func["overWriteTvalsList"]
            .as_array()
            .filter(|g| !g.is_empty())
            .or_else(|| func["script"]["overwriteTvals"].as_array());
        let Some(target_groups) = groups
            .into_iter()
            .flatten()
            .map(trait_ids)
            .collect::<Option<Vec<_>>>()
        else {
            *known = false;
            continue;
        };
        effects.push(Effect {
            rate: (p * 100.0).round() as u32,
            wearer_any,
            target_any: if target_groups.is_empty() {
                target_any
            } else {
                Vec::new()
            },
            target_groups,
            target_individuality: value
                .conditions
                .extra
                .get("Individuality")
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok())
                .filter(|n| *n != 0),
            self_only: func["funcTargetType"] == "self",
        });
    }
    effects
}

impl PlannerCe {
    pub fn display_name(&self, server: Server) -> &str {
        ce_display_name(
            server,
            &self.name,
            self.name_cn.as_deref(),
            self.name_tw.as_deref(),
        )
    }

    pub fn equipment(
        &self,
        root: Option<&Path>,
        server: Server,
        mlb: bool,
        borrowed: bool,
    ) -> (Equipment, bool) {
        let Some(mut region) = self.regions.get(&server).cloned().flatten() else {
            return (
                Equipment {
                    id: self.collection_no,
                    mlb,
                    cost: if borrowed { Some(0) } else { self.cost },
                    effects: vec![],
                    reward_eligible: false,
                },
                false,
            );
        };
        region.enrich_details(root, self.collection_no, server, &HashMap::new());
        let tier = if mlb && region.bond_bonuses.iter().any(|b| b.limit_break == 4) {
            4
        } else {
            0
        };
        let mut known = true;
        let effects = region
            .bond_bonuses
            .iter()
            .filter(|b| b.limit_break == tier)
            .flat_map(|b| parse_effects(b, borrowed, &mut known))
            .collect();
        // The compact catalog omits regular combat skills. Use the reviewed
        // reward-only families until the catalog can describe slot eligibility.
        // These ranges are 英霊逢魔 and 英霊極点, respectively.
        let reward_only = self.flag == "svtEquipManaExchange"
            || matches!(self.collection_no, 1973..=1979 | 2512..=2532);
        (
            Equipment {
                id: self.collection_no,
                mlb,
                cost: if borrowed { Some(0) } else { self.cost },
                reward_eligible: reward_only
                    && !region.bond_bonuses.is_empty()
                    && region.event_bonuses.is_empty(),
                effects,
            },
            known,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn mash_has_one_identity_and_distinct_regional_form_costs() {
        let s:PlannerServant=serde_json::from_value(json!({"id":800100,"collectionNo":1,"className":"shielder","type":"heroine","cost":0,
          "costOverrides":{"JP":{"costume":{"800190":16,"800210":16}},"CN":{"costume":{"800190":16}}},
          "traits":{"JP":[2],"CN":[2]},"traitOverrides":{"JP":{"costume":{"800190":[2,2849]}}}})).unwrap();
        assert_eq!(s.facts(Server::Jp, &[], 0).cost, None);
        for id in [1, 800140] {
            assert_eq!(s.facts(Server::Jp, &[id], 0).cost, Some(0));
        }
        assert_eq!(
            s.facts(Server::Jp, &[800190], 0),
            FormFacts {
                cost: Some(16),
                traits: vec![2, 2849],
                uncertain_traits: false
            }
        );
        assert_ne!(
            s.facts(Server::Jp, &[800210], 0).cost,
            s.facts(Server::Cn, &[800210], 0).cost
        );
        let mut old = s;
        old.cost = None;
        assert_eq!(old.facts(Server::Jp, &[1], 0).cost, None);
    }
    #[test]
    fn ordinary_mlb_and_support_values_replace_each_other_and_ignore_flat_points() {
        let c:PlannerCe=serde_json::from_value(json!({"id":1,"collectionNo":7,"cost":12,"regions":{"JP":{"bondBonuses":[
          {"functionId":90,"limitBreak":0,"values":[{"percent":1}],"supportValues":[{"percent":3}]},
          {"functionId":90,"limitBreak":4,"values":[{"percent":5},{"flat":50}],"supportValues":[{"percent":15}]}]}}})).unwrap();
        for (mlb, support, expected) in [
            (false, false, 100),
            (false, true, 300),
            (true, false, 500),
            (true, true, 1500),
        ] {
            let (eq, known) = c.equipment(None, Server::Jp, mlb, support);
            assert!(known);
            assert_eq!(eq.effects.len(), 1);
            assert_eq!(eq.effects[0].rate, expected);
        }
    }

    #[test]
    fn verified_campaign_rewards_can_use_grand_reward_slot() {
        let reward: PlannerCe = serde_json::from_value(json!({
            "id": 9308100, "collectionNo": 1973, "flag": "svtEquipCampaign", "cost": 9,
            "regions": {"CN": {"bondBonuses": [
                {"functionId":90,"limitBreak":0,"values":[{"percent":10}]}
            ]}}
        }))
        .unwrap();
        let (equipment, _) = reward.equipment(None, Server::Cn, true, false);
        assert!(equipment.reward_eligible);
        assert_eq!(equipment.effects[0].rate, 1000);
        assert!(
            !reward
                .equipment(None, Server::Jp, true, false)
                .0
                .reward_eligible
        );

        let unverified = PlannerCe {
            collection_no: 1980,
            ..reward
        };
        let (equipment, _) = unverified.equipment(None, Server::Cn, true, false);
        assert!(!equipment.reward_eligible);
        assert_eq!(equipment.effects[0].rate, 1000);
    }
}

#[derive(Deserialize)]
struct RegionalVariants {
    id: u32,
    variants: Vec<VariantGroup>,
}
#[derive(Deserialize)]
struct VariantGroup {
    ids: Vec<u32>,
}

pub(crate) fn regional_forms(server: Server) -> Result<Arc<BTreeMap<u32, Vec<Vec<u32>>>>, String> {
    static CN: CatalogCache<BTreeMap<u32, Vec<Vec<u32>>>> = CatalogCache::new();
    static JP: CatalogCache<BTreeMap<u32, Vec<Vec<u32>>>> = CatalogCache::new();
    let (cache, name) = match server {
        Server::Cn => (&CN, "servants_variants_cn.json"),
        Server::Jp => (&JP, "servants_variants.json"),
        Server::Tw => return Err(format!("暂无{}抓包来源", server.label())),
    };
    cache.get_or_try_init(|| {
        let rows: Vec<RegionalVariants> = catalog_json(name)?;
        Ok(rows
            .into_iter()
            .map(|r| (r.id, r.variants.into_iter().map(|v| v.ids).collect()))
            .collect())
    })
}
