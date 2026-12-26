//! Translate one profile's immutable capture, regional catalog and project.
use super::*;
use crate::bond_team_autofill::rules::{
    bond_cap, bond_state, BondState, Effect, Equipment, Member,
};
use crate::bond_team_autofill::{Copy, Slot, SolveInput};
use crate::commands::catalog::{
    autofill::{PlannerCatalog, PlannerServant},
    display_class_name,
};
use crate::packet_capture::AccountInventory;
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Materials<'a> {
    pub inventory: &'a AccountInventory,
    pub catalog: &'a PlannerCatalog,
    pub forms: &'a BTreeMap<u32, Vec<Vec<u32>>>,
    pub ce_root: Option<&'a Path>,
    pub server: Server,
    pub now: u64,
}

pub(super) struct Prepared {
    pub input: SolveInput,
    pub bonds: BTreeMap<u32, PreviewBond>,
    pub exclusions: BTreeMap<u32, Option<u32>>,
    pub borrowed_ce_ids: Vec<Vec<u32>>,
    pub warnings: BTreeSet<String>,
    pub blockers: BTreeSet<String>,
    pub forms: Vec<FormControl>,
    pub tiers: Vec<String>,
    pub reward_tiers: Vec<String>,
    pub uncertain: BTreeSet<u32>,
    pub grand_complete: bool,
    pub cost_known: bool,
    pub cap: Option<u32>,
}

#[derive(Clone, Copy)]
struct LockedPosition {
    index: usize,
    reward: bool,
}

impl LockedPosition {
    fn assign(self, slots: &mut [Slot], copy: Copy) {
        let slot = &mut slots[self.index];
        if self.reward {
            slot.reward = Some(copy);
        } else {
            slot.equipment = Some(copy);
        }
    }

    fn label(self) -> String {
        let kind = if self.reward {
            "报酬提升礼装"
        } else {
            "礼装"
        };
        format!("第 {} 位{kind}", self.index + 1)
    }
}

fn forms_for<'a>(groups: &'a [Vec<u32>], id: u32, key: Option<&str>) -> &'a [u32] {
    key.and_then(|k| k.split_once(':'))
        .and_then(|(base, idx)| {
            if base.parse::<u32>().ok() != Some(id) {
                return None;
            }
            groups.get(idx.parse::<usize>().ok()?.checked_sub(1)?)
        })
        .map_or(&[], Vec::as_slice)
}

impl Materials<'_> {
    fn bond(&self, id: u32, servant: Option<&PlannerServant>, prefs: &Preferences) -> PreviewBond {
        let progress = servant.and_then(|s| self.inventory.bonds.get(&s.id));
        let captured = progress.and_then(|b| b.rank);
        let exceed = progress.and_then(|b| b.exceed);
        let corrected = prefs.overrides.get(&id).copied();
        let rank = corrected.or(captured);
        let cap = bond_cap(id == 1, captured, exceed);
        PreviewBond {
            captured,
            rank,
            cap,
            manual: corrected.is_some(),
            state: bond_state(rank, cap),
        }
    }

    fn member(
        &self,
        s: &PlannerServant,
        configured: Option<&str>,
        answers: &Confirmations,
        out: &mut Prepared,
        bond: PreviewBond,
    ) -> Option<Member> {
        let id = s.collection_no;
        let groups = self.forms.get(&id).map_or(&[][..], Vec::as_slice);
        // A saved Mash without a variant (including the legacy base key "1")
        // uses the ordinary form. Only an unoccupied slot may take the preview override.
        let variant_key = if id == 1 {
            Some(configured.filter(|key| *key != "1").unwrap_or("1:1"))
        } else {
            configured
        };
        let configured_forms = forms_for(groups, id, variant_key);
        // The base appearance is still known if a partial pack lacks the variant list.
        let configured_forms =
            if id == 1 && variant_key == Some("1:1") && configured_forms.is_empty() {
                &[1][..]
            } else {
                configured_forms
            };
        let mut variant = variant_key.map(str::to_owned);
        let mut facts = s.facts(self.server, configured_forms, self.now);
        if id != 1 && facts.cost.is_none() && configured_forms.is_empty() {
            let options: Vec<_> = groups
                .iter()
                .enumerate()
                .filter_map(|(i, g)| {
                    let cost = s.facts(self.server, g, self.now).cost?;
                    Some(FormOption {
                        variant: format!("{id}:{}", i + 1),
                        cost,
                    })
                })
                .collect();
            if !options.is_empty() {
                if let Some(key) = answers
                    .forms
                    .get(&id)
                    .filter(|k| options.iter().any(|o| o.variant == **k))
                {
                    variant = Some(key.clone());
                    facts = s.facts(self.server, forms_for(groups, id, Some(key)), self.now);
                }
                if !out.forms.iter().any(|f| f.member == id) {
                    out.forms.push(FormControl {
                        member: id,
                        options,
                    })
                }
            }
        }
        let cost = facts.cost?;
        if facts.uncertain_traits {
            out.uncertain.insert(id);
        }
        Some(Member {
            id,
            variant,
            cost,
            class: display_class_name(&s.class_name),
            traits: facts.traits,
            earning: bond.state,
            guidance: bond.rank.is_some_and(|r| r >= 15),
        })
    }

    #[cfg(test)]
    pub fn prepare(&self, project: &Project, answers: &Confirmations) -> Prepared {
        self.prepare_with(project, answers, &Preferences::default())
    }

    pub fn prepare_with(
        &self,
        project: &Project,
        answers: &Confirmations,
        prefs: &Preferences,
    ) -> Prepared {
        let cap = self.inventory.cost_max.and_then(|v| u32::try_from(v).ok());
        let support = project
            .slots
            .iter()
            .position(|s| s.kind == "support")
            .unwrap_or(usize::MAX);
        let mut out = Prepared {
            input: SolveInput {
                cap: cap.unwrap_or_default(),
                grand: project.advanced_mode.then_some(project.grand_class),
                support,
                priority: project
                    .slots
                    .iter()
                    .enumerate()
                    .filter_map(|(i, slot)| {
                        (slot.kind != "support"
                            && answers.priority_members.iter().any(|m| {
                                m.slot_id == slot.id && Some(m.servant_id) == slot.servant_id
                            }))
                        .then_some(i)
                    })
                    .collect(),
                borrowed: vec![],
                members: vec![],
                crowned: BTreeSet::new(),
                copies: vec![],
                slots: project
                    .slots
                    .iter()
                    .map(|s| Slot {
                        id: s.id.clone(),
                        empty_mode: s.empty_grand_mode,
                        ..Default::default()
                    })
                    .collect(),
            },
            borrowed_ce_ids: Vec::new(),
            bonds: BTreeMap::new(),
            // Even a servant missing from this capture must remain removable.
            exclusions: prefs.excluded.iter().map(|&id| (id, None)).collect(),
            cap,
            grand_complete: self.inventory.grand_complete,
            cost_known: true,
            warnings: self.inventory.warnings.clone(),
            blockers: BTreeSet::new(),
            forms: vec![],
            tiers: vec![],
            reward_tiers: vec![],
            uncertain: BTreeSet::new(),
        };
        if cap.is_none() {
            out.blockers
                .insert("抓包缺少账号 Cost 上限，请切换同服登录抓包".into());
        }
        let mut bag = BTreeMap::<u32, Vec<(u64, Option<bool>)>>::new();
        let mut owned = BTreeMap::new();
        let mut missing = Vec::new();
        for (&instance, card) in &self.inventory.cards {
            if let Some(s) = self.catalog.servants.get(&card.master_id) {
                let id = s.collection_no;
                let std::collections::btree_map::Entry::Vacant(entry) = owned.entry(id) else {
                    continue;
                };
                entry.insert(s);
                if let Some(cost) = out.exclusions.get_mut(&id) {
                    *cost = s
                        .facts(self.server, if id == 1 { &[1] } else { &[] }, self.now)
                        .cost;
                    continue;
                }
                if project
                    .slots
                    .iter()
                    .any(|slot| slot.kind != "support" && slot.servant_id == Some(s.collection_no))
                {
                    continue;
                }
                let variant =
                    if s.collection_no == 1 && answers.forms.get(&1).is_some_and(|v| v == "1:3") {
                        Some("1:3")
                    } else {
                        None
                    };
                let bond = self.bond(id, Some(s), prefs);
                out.bonds.insert(id, bond);
                if let Some(m) = self.member(s, variant, answers, &mut out, bond) {
                    if self.inventory.grand_masters.contains(&s.id) {
                        out.input.crowned.insert(m.id);
                    }
                    out.input.members.push(m)
                } else {
                    missing.push(s.collection_no)
                }
            } else if let Some(ce) = self.catalog.ces.get(&card.master_id) {
                bag.entry(ce.collection_no)
                    .or_default()
                    .push((instance, card.limit_count.map(|n| n >= 4)));
            }
        }
        if !missing.is_empty() {
            out.warnings.insert(format!(
                "从者 {} 的 Cost 待核实，已从候选中略过。可确认形态或更新素材后重算",
                ids(&missing)
            ));
        }
        for (i, slot) in project.slots.iter().enumerate() {
            let borrowed = i == support;
            let (id, variant) = if borrowed {
                (
                    project.support_servant_id,
                    project.support_servant_variant_key.as_deref(),
                )
            } else {
                (slot.servant_id, slot.servant_variant_key.as_deref())
            };
            let Some(id) = id else { continue };
            if !borrowed && !owned.contains_key(&id) {
                out.blockers.insert(format!(
                    "第 {} 位从者 #{id} 的持有状态待核实，请切换抓包",
                    i + 1
                ));
            }
            let servant = owned.get(&id).copied().or_else(|| {
                self.catalog
                    .servants
                    .values()
                    .find(|s| s.collection_no == id)
            });
            let bond = (!borrowed).then(|| self.bond(id, servant, prefs));
            let configured = if let Some(bond) = bond {
                out.bonds.insert(id, bond);
                servant.and_then(|s| self.member(s, variant, answers, &mut out, bond))
            } else {
                servant.map(|s| {
                    let groups = self.forms.get(&id).map_or(&[][..], Vec::as_slice);
                    let facts = s.facts(self.server, forms_for(groups, id, variant), self.now);
                    // Borrowed members never consume owned Cost or grant Guidance.
                    Member {
                        id,
                        variant: variant.map(str::to_owned),
                        cost: 0,
                        class: display_class_name(&s.class_name),
                        traits: facts.traits,
                        earning: BondState::Capped,
                        guidance: false,
                    }
                })
            };
            if configured.is_none() && !borrowed {
                out.cost_known = false;
                out.blockers.insert(format!(
                    "第 {} 位从者 #{id} 的 Cost 待核实，请确认形态或更新素材",
                    i + 1
                ));
            }
            // Keep the seat occupied even when its facts are missing.
            out.input.slots[i].member = Some(configured.unwrap_or_else(|| Member {
                id,
                variant: variant.map(str::to_owned),
                cost: 0,
                class: String::new(),
                traits: vec![],
                earning: bond.map_or(BondState::Capped, |b| b.state),
                guidance: bond.and_then(|b| b.rank).is_some_and(|r| r >= 15),
            }));
        }
        self.equipment(project, answers, bag, &mut out);
        out
    }

    fn equipment(
        &self,
        project: &Project,
        answers: &Confirmations,
        mut bag: BTreeMap<u32, Vec<(u64, Option<bool>)>>,
        out: &mut Prepared,
    ) {
        let by_id: BTreeMap<_, _> = self
            .catalog
            .ces
            .values()
            .map(|c| (c.collection_no, c))
            .collect();
        let label = |id: u32| match by_id.get(&id).map(|ce| ce.display_name(self.server)) {
            Some(name) if !name.is_empty() => format!("礼装「{name}」"),
            _ => format!("礼装 #{id}"),
        };
        let mut locked = BTreeMap::<u32, Vec<LockedPosition>>::new();
        for (i, s) in project.slots.iter().enumerate() {
            if i == out.input.support {
                let requirements = if project.support_grand_mode {
                    GRAND_AUTOFILL_CE_SLOTS
                        .into_iter()
                        .map(|index| {
                            (
                                &project.support_grand_craft_essence_id_lists[index],
                                project.support_grand_craft_essence_mlb_required[index],
                            )
                        })
                        .collect::<Vec<_>>()
                } else {
                    vec![(&s.craft_essence_ids, s.craft_essence_mlb_required)]
                };
                for (ids, mlb) in requirements {
                    if ids.is_empty() {
                        continue;
                    }
                    let mut alternatives = vec![];
                    for id in ids {
                        for &tier in if mlb { &[true][..] } else { &[false, true][..] } {
                            let eq = by_id
                                .get(id)
                                .map(|ce| ce.equipment(self.ce_root, self.server, tier, true));
                            if !eq.as_ref().is_some_and(|(_, known)| *known) {
                                out.warnings
                                    .insert(format!("助战{}有待核实效果", label(*id)));
                            }
                            alternatives.push(eq.map_or_else(Vec::new, |(e, _)| e.effects));
                        }
                    }
                    if alternatives.windows(2).any(|p| p[0] != p[1]) {
                        out.warnings
                            .insert("助战礼装有多个可能结果，仅计共同确认的加成".into());
                    }
                    for effect in common_effects(&alternatives) {
                        out.input.borrowed.push(effect);
                        out.borrowed_ce_ids.push(ids.clone());
                    }
                }
            } else {
                if let Some(id) = s.craft_essence_id {
                    locked.entry(id).or_default().push(LockedPosition {
                        index: i,
                        reward: false,
                    });
                }
                if s.owned_grand_mode && s.servant_id.is_some() {
                    out.input.slots[i].reward_open = true;
                    if let Some(id) = s.owned_grand_craft_essence_id {
                        locked.entry(id).or_default().push(LockedPosition {
                            index: i,
                            reward: true,
                        });
                    }
                }
            }
        }
        for &id in locked.keys() {
            bag.entry(id).or_default();
        }
        for (id, items) in bag {
            let positions = locked.get(&id).map_or(&[][..], Vec::as_slice);
            let ce = by_id.get(&id);
            let tiers = [false, true]
                .map(|tier| ce.map(|ce| ce.equipment(self.ce_root, self.server, tier, false)));
            let price = ce.and_then(|ce| ce.cost);
            if price.is_none() {
                if !positions.iter().any(|position| !position.reward) {
                    out.warnings.insert(format!(
                        "{}缺少普通礼装位所需的 Cost，更新素材后可重新计算",
                        label(id)
                    ));
                } else {
                    out.cost_known = false;
                    out.blockers
                        .insert(format!("已装备{}缺少 Cost，请更新素材", label(id)));
                }
            }
            if items.len() < positions.len() {
                out.blockers
                    .insert(format!("已装备{}副本不足，请切换抓包", label(id)));
            }
            if tiers.iter().flatten().any(|(_, known)| !*known) {
                out.warnings
                    .insert(format!("{}的部分效果待核实", label(id)));
            }
            let mut available = items;
            let mut undecided = vec![];
            let make = |tier: bool| {
                tiers[usize::from(tier)]
                    .as_ref()
                    .map(|(e, _)| e.clone())
                    .unwrap_or_else(|| Equipment {
                        id,
                        mlb: tier,
                        cost: price,
                        ..Default::default()
                    })
            };
            for &position in positions {
                let s = &project.slots[position.index];
                let (saved, confirmed, controls) = if position.reward {
                    (
                        s.owned_grand_craft_essence_mlb,
                        &answers.reward_tiers,
                        &mut out.reward_tiers,
                    )
                } else {
                    (s.owned_craft_essence_mlb, &answers.tiers, &mut out.tiers)
                };
                let tier = saved.or_else(|| confirmed.get(&s.id).copied());
                if saved.is_none()
                    && (tier.is_some()
                        || (available.iter().any(|(_, t)| *t == Some(true))
                            && available.iter().any(|(_, t)| *t == Some(false))))
                    && make(false).effects != make(true).effects
                {
                    controls.push(s.id.clone());
                }
                if let Some(tier) = tier {
                    let item = available
                        .iter()
                        .position(|(_, t)| *t == Some(tier))
                        .or_else(|| available.iter().position(|(_, t)| t.is_none()));
                    if item.is_none() {
                        out.blockers.insert(format!(
                            "{}档位与库存不符，请重新确认或切换抓包",
                            position.label()
                        ));
                    }
                    let instance = item.map_or(0, |idx| available.remove(idx).0);
                    position.assign(
                        &mut out.input.slots,
                        Copy {
                            instance,
                            equipment: make(tier),
                        },
                    );
                } else {
                    undecided.push(position);
                }
            }
            let mut uncertain_reservations = 0;
            for position in undecided {
                let ordinary = available.iter().any(|(_, t)| *t == Some(false));
                let mlb = available.iter().any(|(_, t)| *t == Some(true));
                let unknown = available.iter().any(|(_, t)| t.is_none());
                let ambiguous =
                    unknown || (ordinary && mlb && make(false).effects != make(true).effects);
                let mut equipment = make(mlb && !ordinary && !unknown);
                let instance = if ambiguous {
                    uncertain_reservations += 1;
                    equipment.effects = common_effects(&[make(false).effects, make(true).effects]);
                    out.warnings
                        .insert(format!("{}档位待定，仅计已确认收益", position.label()));
                    let controls = if position.reward {
                        &mut out.reward_tiers
                    } else {
                        &mut out.tiers
                    };
                    let id = &project.slots[position.index].id;
                    if !controls.contains(id) {
                        controls.push(id.clone());
                    }
                    0
                } else if let Some(idx) = available
                    .iter()
                    .position(|(_, t)| *t == Some(equipment.mlb))
                {
                    available.remove(idx).0
                } else {
                    0
                };
                position.assign(
                    &mut out.input.slots,
                    Copy {
                        instance,
                        equipment,
                    },
                );
            }
            // Only offer confirmed MLB copies that remain under every assignment of locked tiers.
            let equipment = make(true);
            if (price.is_some() || equipment.reward_eligible) && !equipment.effects.is_empty() {
                out.input.copies.extend(
                    available
                        .iter()
                        .filter(|(_, t)| *t == Some(true))
                        .skip(uncertain_reservations)
                        .map(|(instance, _)| Copy {
                            instance: *instance,
                            equipment: equipment.clone(),
                        }),
                );
            }
            if available.iter().any(|(_, t)| t.is_none())
                && (!make(false).effects.is_empty() || !equipment.effects.is_empty())
            {
                out.warnings
                    .insert(format!("{}有未确认档位的副本，未用于新增装备", label(id)));
            }
        }
    }
}

fn ids(ids: &[u32]) -> String {
    ids.iter()
        .map(|n| format!("#{n}"))
        .collect::<Vec<_>>()
        .join("、")
}

/// Intersection over possible tiers/allow-list entries, including multiplicity.
fn common_effects(alternatives: &[Vec<Effect>]) -> Vec<Effect> {
    let Some((first, rest)) = alternatives.split_first() else {
        return vec![];
    };
    let mut result = first.clone();
    for other in rest {
        let mut available = other.clone();
        result.retain_mut(|e| {
            let same = |o: &Effect| {
                e.self_only == o.self_only
                    && e.wearer_any == o.wearer_any
                    && e.target_any == o.target_any
                    && e.target_groups == o.target_groups
                    && e.target_individuality == o.target_individuality
            };
            if let Some(i) = available.iter().position(same) {
                e.rate = e.rate.min(available.remove(i).rate);
                true
            } else {
                false
            }
        });
    }
    result
}
