//! Fixed positions, command-code reservations and fallback picks for a normal attack.

use super::*;

pub(super) struct NormalAttackHand<'a> {
    pub(super) cards: &'a [CommandCardMatch],
    pub(super) nps: &'a [NoblePhantasmMatch],
    pub(super) party_ids: &'a [Option<u32>; 3],
    pub(super) party_supports: &'a [bool; 3],
    pub(super) preferences: AttackPreferences,
}

pub(super) trait NormalAttackIo {
    fn scene_priority(&self) -> Option<&[AttackCard]>;
    fn skipped(&self, skip: SkippedCode);
    fn submit(
        &mut self,
        picks: &[Pick],
        cards: &[CommandCardMatch],
        party: &[Option<u32>; 3],
    ) -> AutomationResult<()>;
    #[cfg(dev)]
    fn decision_span(&self) -> tracing::Span;
}

impl NormalAttackIo for Runner {
    fn scene_priority(&self) -> Option<&[AttackCard]> {
        let priority = attack_priority_for_current_scene(
            self.advanced_mode,
            self.battle.scene_config_used,
            &self.scenes,
            self.battle.current_scene_index,
            self.battle.current_turn_index,
        );
        if priority.is_none() {
            self.emit("Attack", "场景未变更，按默认顺序补位");
        }
        priority
    }

    fn skipped(&self, skip: SkippedCode) {
        self.emit_skipped_code(skip)
    }

    fn submit(
        &mut self,
        picks: &[Pick],
        cards: &[CommandCardMatch],
        party: &[Option<u32>; 3],
    ) -> AutomationResult<()> {
        self.tap_picks("Attack", picks, cards, party)
    }

    #[cfg(dev)]
    fn decision_span(&self) -> tracing::Span {
        battle_span!(self, "battle.card_decision")
    }
}

impl NormalAttackHand<'_> {
    pub(super) fn play(
        &self,
        runner: &mut impl NormalAttackIo,
        priority_override: Option<&[AttackCard]>,
    ) -> AutomationResult<()> {
        let picks = {
            #[cfg(dev)]
            let _span = runner.decision_span().entered();
            let priority = priority_override.or_else(|| runner.scene_priority());
            self.choose(priority.unwrap_or_default(), &mut |skip| {
                runner.skipped(skip)
            })
        };
        runner.submit(&picks, self.cards, self.party_ids)
    }

    pub(super) fn choose(
        &self,
        priority: &[AttackCard],
        on_skip: &mut dyn FnMut(SkippedCode),
    ) -> Vec<Pick> {
        let actionable = actionable_command_cards(self.cards);
        let mut used_cards = HashSet::new();
        let mut picks = NormalAttackHand {
            cards: &actionable,
            ..*self
        }
        .priority_picks(priority, &mut used_cards, &mut HashSet::new(), on_skip);
        // Only the final positional fallback may include unable-to-act cards.
        for pool in [actionable.as_slice(), self.cards] {
            if picks.len() < 3 {
                fill_remaining(
                    &mut picks,
                    pool,
                    &mut used_cards,
                    self.preferences.prefer_crit,
                );
            }
        }
        picks
    }

    pub(super) fn priority_picks(
        &self,
        priority: &[AttackCard],
        used_cards: &mut HashSet<u32>,
        used_nps: &mut HashSet<u32>,
        on_skip: &mut dyn FnMut(SkippedCode),
    ) -> Vec<Pick> {
        let fixed = fixed_entries(priority);
        let mut chain = PriorityChain {
            picks: [None, None, None],
            used_cards,
            used_nps,
            on_skip,
        };
        chain.reserve_codes(self, &fixed);
        chain.fill_fixed(self, fixed);
        chain.fill_fallbacks(self, priority);
        fill_empty_pick_slots(
            &mut chain.picks[..priority.len().min(3)],
            self.cards,
            chain.used_cards,
            self.preferences.prefer_crit,
        );
        chain.picks.into_iter().flatten().collect()
    }

    fn command_pick(&self, name: &str, code: Option<u32>, used: &HashSet<u32>) -> Option<Pick> {
        let (position, kind) = parse_priority_card(name)?;
        let servant = self.party_ids[position - 1]?;
        let support = self.party_supports[position - 1];
        let suit = if kind == "all" {
            None
        } else {
            Some(suit_code(kind)?)
        };
        let card = self
            .cards
            .iter()
            .filter(|card| !card.is_stunned && !used.contains(&card.slot))
            .filter(|card| party_slot_matches_card(card, servant, support))
            .filter(|card| {
                card.suit
                    .as_deref()
                    .is_some_and(|s| suit.is_none_or(|wanted| wanted == s))
            })
            .filter(|card| {
                code.is_none_or(|id| card.command_code.as_ref().is_some_and(|m| m.id == id))
            })
            .min_by_key(|card| {
                command_card_preference_order(card, self.cards, self.preferences.prefer_crit)
            })?;
        Some(Pick::Card {
            slot: card.slot,
            point: Point::new(card.x, card.y),
            servant_id: card.servant_id,
            suit: card.suit.clone(),
            code_match: code.map(|id| (id, CommandCodeOutcome::Matched)),
            from_priority: Some(name.to_string()),
        })
    }
}

/// Only explicit empty rows inherit. An NP never replaces the last ordinary rule.
fn fixed_entries(priority: &[AttackCard]) -> [Option<&AttackCard>; 3] {
    let mut inherited = None;
    let mut fixed = [None; 3];
    for (index, entry) in priority.iter().take(3).enumerate() {
        fixed[index] = if let Some(card) = entry.card.as_deref() {
            if !priority_card_is_np(card) && parse_priority_card(card).is_some() {
                inherited = Some(entry);
            }
            Some(entry)
        } else if entry.member_id.is_some() || entry.servant_id.is_some() {
            // An explicitly bound member was unavailable at selection time.
            None
        } else {
            inherited
        };
    }
    fixed
}

struct PriorityChain<'a> {
    picks: [Option<Pick>; 3],
    used_cards: &'a mut HashSet<u32>,
    used_nps: &'a mut HashSet<u32>,
    on_skip: &'a mut dyn FnMut(SkippedCode),
}

impl PriorityChain<'_> {
    fn reserve_codes(&mut self, hand: &NormalAttackHand<'_>, fixed: &[Option<&AttackCard>; 3]) {
        if !fixed
            .iter()
            .flatten()
            .any(|entry| entry.command_code_id.is_some())
        {
            return;
        }
        // An unrestricted color can compete with a specific color. Keep the
        // first maximum, including its exact card order, across all six trials.
        let mut best_count = 0;
        let mut best_slots = self.used_cards.clone();
        for order in [
            [0, 1, 2],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ] {
            let mut reserved = self.used_cards.clone();
            let mut attempt = [None, None, None];
            let mut count = 0;
            for index in order {
                let Some(entry) = fixed[index] else { continue };
                let (Some(name), Some(code)) = (entry.card.as_deref(), entry.command_code_id)
                else {
                    continue;
                };
                if let Some(pick @ Pick::Card { slot, .. }) =
                    hand.command_pick(name, Some(code), &reserved)
                {
                    reserved.insert(slot);
                    attempt[index] = Some(pick);
                    count += 1;
                }
            }
            if count > best_count {
                best_count = count;
                best_slots = reserved;
                self.picks = attempt;
            }
        }
        *self.used_cards = best_slots;
    }

    fn fill_fixed(&mut self, hand: &NormalAttackHand<'_>, fixed: [Option<&AttackCard>; 3]) {
        for (index, entry) in fixed.into_iter().enumerate() {
            if self.picks[index].is_none() {
                if let Some(entry) = entry {
                    self.picks[index] = self.pick_entry(hand, entry, index);
                }
            }
        }
    }

    fn fill_fallbacks(&mut self, hand: &NormalAttackHand<'_>, priority: &[AttackCard]) {
        for (index, entry) in priority.iter().enumerate().skip(3) {
            while let Some(hole) = self.picks.iter().position(Option::is_none) {
                let Some(pick) = self.pick_entry(hand, entry, index) else {
                    break;
                };
                let is_np = matches!(pick, Pick::Np { .. });
                self.picks[hole] = Some(pick);
                if is_np {
                    break;
                }
            }
        }
    }

    fn pick_entry(
        &mut self,
        hand: &NormalAttackHand<'_>,
        entry: &AttackCard,
        index: usize,
    ) -> Option<Pick> {
        let name = entry.card.as_deref()?;
        let (position, kind) = parse_priority_card(name)?;
        if kind == "np" {
            let slot = (position - 1) as u32;
            let np = hand.nps.iter().find(|np| np.slot == slot && np.ready)?;
            return self.used_nps.insert(slot).then(|| Pick::Np {
                slot,
                point: rect_center(&np.card_region),
                from_priority: name.to_string(),
            });
        }
        let mut pick = hand
            .command_pick(name, entry.command_code_id, self.used_cards)
            .or_else(|| {
                entry.command_code_id?;
                hand.command_pick(name, None, self.used_cards)
            })?;
        if let Pick::Card {
            slot,
            code_match,
            suit,
            ..
        } = &mut pick
        {
            if let Some(id) = entry.command_code_id.filter(|_| code_match.is_none()) {
                if hand.preferences.code_mode == CommandCodeMode::Strict {
                    (self.on_skip)(SkippedCode {
                        id,
                        suit: suit.clone(),
                        source: if index < 3 {
                            format!("第 {} 手", index + 1)
                        } else {
                            format!("后备优先级第 {} 项", index + 1)
                        },
                    });
                    return None;
                }
                *code_match = Some((id, CommandCodeOutcome::ColorFallback));
            }
            self.used_cards.insert(*slot);
        }
        Some(pick)
    }
}

#[cfg(test)]
mod tests;
