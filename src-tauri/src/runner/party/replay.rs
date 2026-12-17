use super::*;

pub(crate) fn skipped_action_log_meta(action: &Action) -> ActionLogMeta {
    let servant_id = match action {
        Action::Servant {
            servant_id,
            target_servant_id,
            ..
        } => (*servant_id).or(*target_servant_id),
        Action::Equipment {
            target_servant_id, ..
        }
        | Action::CommandSpell {
            target_servant_id, ..
        } => *target_servant_id,
        Action::EnemyTarget { .. } => None,
    };
    ActionLogMeta::SkippedAction { servant_id }
}

pub(crate) fn advanced_startup_flow_actions(
    scene: &AdvancedBattleScene,
    control_count: usize,
    startup_control_count: usize,
    completed_turn_count: usize,
    auto_order_change: Option<&Action>,
) -> Vec<Action> {
    let control_count = control_count.min(scene.control_actions.len());
    let startup_control_count = startup_control_count.min(control_count);
    let mut actions = Vec::new();
    if let Some(action) = auto_order_change {
        actions.push(action.clone());
    }
    actions.extend(
        scene
            .control_actions
            .iter()
            .take(startup_control_count)
            .cloned(),
    );
    let mut remaining_control_actions = scene
        .control_actions
        .iter()
        .skip(startup_control_count)
        .take(control_count.saturating_sub(startup_control_count));
    for turn_index in 0..completed_turn_count {
        let Some(turn_actions) = advanced_turn_actions(scene, turn_index) else {
            break;
        };
        actions.extend(turn_actions.iter().cloned());
        if let Some(control_action) = remaining_control_actions.next() {
            actions.push(control_action.clone());
        }
    }
    actions.extend(remaining_control_actions.cloned());
    actions
}

pub(crate) fn advanced_turn_actions(
    scene: &AdvancedBattleScene,
    turn_index: usize,
) -> Option<&[Action]> {
    if scene.turns.is_empty() {
        return (turn_index == 0).then_some(scene.startup_actions.as_slice());
    }
    scene
        .turns
        .get(turn_index)
        .map(|turn| turn.actions.as_slice())
}

#[cfg(test)]
pub(crate) fn normal_current_party_ids_from(
    ids: [Option<u32>; 6],
    scenes: &[BattleScene],
    current_scene_index: usize,
    current_turn_index: usize,
    executed_turn_key: Option<(usize, usize)>,
) -> [Option<u32>; 3] {
    let mut members: [Option<PartyMemberRuntime>; 6] = [None, None, None, None, None, None];
    for (slot_index, servant_id) in ids.into_iter().enumerate() {
        members[slot_index] = servant_id.map(|servant_id| PartyMemberRuntime {
            member_id: None,
            slot_index,
            servant_id: Some(servant_id),
            is_support: false,
        });
    }
    let mut battle = BattleState::new();
    battle.current_scene_index = current_scene_index;
    battle.current_turn_index = current_turn_index;
    battle.executed_turn_key = executed_turn_key;
    if let Some(turn) = executed_turn_key.and_then(|(s, t)| scenes.get(s)?.turns.get(t)) {
        battle
            .applied_actions
            .extend(turn.preparation_actions.iter().cloned().enumerate());
    }
    let full = normal_current_party_members_from(members, scenes, &battle);
    let ids = party_member_ids(&full);
    [ids[0], ids[1], ids[2]]
}

impl BattleState {
    pub(in crate::runner) fn record_normal_submission(
        &mut self,
        scenes: &[BattleScene],
        picks: &[Pick],
        mut np_slots: Option<Vec<usize>>,
    ) {
        // Badge order is spatial. Respect observed taps. Preselected NPs
        // precede them and use configured priority only as a tie-breaker.
        let key = (self.current_scene_index, self.current_turn_index);
        let turn = normal_turn_for_current_scene(scenes, key.0, key.1);
        if let Some(slots) = &mut np_slots {
            slots.sort_by_key(|&slot| {
                // Re-entry can clear a selection, so use the last observed tap.
                if let Some(index) = picks
                    .iter()
                    .rposition(|p| matches!(p, Pick::Np { slot: i, .. } if *i as usize == slot))
                {
                    return (1, index);
                }
                let priority = turn.and_then(|turn| {
                    turn.attack_priority
                        .iter()
                        .position(|c| configured_np_slot(c) == Some(slot))
                });
                (0, priority.unwrap_or(usize::MAX))
            });
        }
        let actions = std::mem::take(&mut self.applied_actions);
        let hand = NormalSubmission {
            preparation: (self.executed_turn_key == Some(key))
                .then(|| actions.into_values().collect()),
            np_slots,
        };
        if self.last_screen_scene.is_some() {
            self.normal_submissions.entry(key).or_insert(hand);
        } else {
            // Preserve even a confirmed empty list without writing to wave one.
            self.pending_takeover.get_or_insert(hand);
        }
    }
}

/// Configuration previews (including MCP) have no submitted hand.
pub(crate) fn apply_completed_turn_lineup_changes(
    members: &mut [Option<PartyMemberRuntime>; 6],
    original_members: &[Option<PartyMemberRuntime>; 6],
    turn: &BattleTurn,
    np_use_counts: &mut HashMap<PartyMemberRuntime, u32>,
) {
    for card in &turn.attack_priority {
        apply_attack_card_member_lineup_change(members, card, np_use_counts);
    }
    for action in turn_preparation_actions(turn) {
        if let Some(resolved) = resolve_available_member_action(members, original_members, action) {
            apply_party_member_lineup_change_at(members, &resolved, ChangeOrderTiming::EndOfTurn);
        }
    }
}

fn replay_submitted_turn(
    members: &mut [Option<PartyMemberRuntime>; 6],
    turn: Option<&BattleTurn>,
    hand: &NormalSubmission,
    np_use_counts: &mut HashMap<PartyMemberRuntime, u32>,
) {
    // Bind each delayed effect at cast time, before a swap or NP can
    // replace its caster. Original party slots also distinguish supports.
    let mut delayed = Vec::new();
    for action in hand.preparation.iter().flatten() {
        if let Some((slot, effect)) =
            skill_lineup_effect(members, action, ChangeOrderTiming::EndOfTurn)
        {
            if let Some(owner) = &members[slot] {
                delayed.push((owner.slot_index, effect));
            }
        }
        apply_party_member_lineup_change(members, action);
    }
    if let Some(slots) = &hand.np_slots {
        // An earlier NP can remove a later NP's owner.
        let owners = frontline_party_members(members);
        for &slot in slots {
            if owners[slot] == members[slot] {
                apply_np_slot_lineup_change(members, slot, np_use_counts);
            }
        }
    } else if let Some(turn) = turn.filter(|_| hand.preparation.is_some()) {
        // A chain without readable slots retains the existing NP fallback.
        for card in &turn.attack_priority {
            apply_attack_card_member_lineup_change(members, card, np_use_counts);
        }
    }
    for (owner, effect) in delayed {
        if let Some(slot) = members[..3]
            .iter()
            .position(|m| m.as_ref().is_some_and(|m| m.slot_index == owner))
        {
            apply_member_change_order_effect(members, slot, effect);
        }
    }
}

pub(crate) fn normal_current_party_members_from(
    mut members: [Option<PartyMemberRuntime>; 6],
    scenes: &[BattleScene],
    battle: &BattleState,
) -> [Option<PartyMemberRuntime>; 6] {
    let original_members = members.clone();
    let mut np_use_counts: HashMap<PartyMemberRuntime, u32> = HashMap::new();
    for (scene_index, scene) in scenes
        .iter()
        .enumerate()
        .take(battle.current_scene_index + 1)
    {
        // Clear a wave early or reuse its last attack past the configured
        // turns: only the observed turns completed, and prep never repeats.
        let current = scene_index == battle.current_scene_index;
        let completed = if current {
            battle.current_turn_index
        } else {
            battle
                .normal_submissions
                .range((scene_index, 0)..=(scene_index, usize::MAX))
                .next_back()
                .map_or(scene.turns.len(), |(&(_, last), _)| last + 1)
        };
        for turn_index in 0..completed {
            let turn = scene.turns.get(turn_index);
            if let Some(hand) = battle.normal_submissions.get(&(scene_index, turn_index)) {
                replay_submitted_turn(&mut members, turn, hand, &mut np_use_counts);
            } else if let Some(turn) = turn {
                // Only infer actions from the plan for unobserved earlier turns.
                for action in turn_preparation_actions(turn) {
                    if let Some(resolved) =
                        resolve_available_member_action(&members, &original_members, action)
                    {
                        apply_party_member_lineup_change(&mut members, &resolved);
                    }
                }
                apply_completed_turn_lineup_changes(
                    &mut members,
                    &original_members,
                    turn,
                    &mut np_use_counts,
                );
            }
        }
        if current && battle.executed_turn_key == Some((scene_index, completed)) {
            for action in battle.applied_actions.values() {
                apply_party_member_lineup_change(&mut members, action);
            }
        }
    }
    members
}
