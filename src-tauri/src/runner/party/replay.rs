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
        let hand = NormalSubmission {
            prepared: self.executed_turn_key == Some(key),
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
    replay_completed_turn(members, original_members, Some(turn), None, np_use_counts);
}

fn replay_completed_turn(
    members: &mut [Option<PartyMemberRuntime>; 6],
    original_members: &[Option<PartyMemberRuntime>; 6],
    turn: Option<&BattleTurn>,
    submitted: Option<&[usize]>,
    np_use_counts: &mut HashMap<PartyMemberRuntime, u32>,
) {
    if let Some(slots) = submitted {
        // An earlier NP may have removed a later NP's owner. Its replacement
        // did not play the card that was selected for the old occupant.
        let owners = frontline_party_members(members);
        for &slot in slots {
            if owners[slot] == members[slot] {
                apply_np_slot_lineup_change(members, slot, np_use_counts);
            }
        }
    } else if let Some(turn) = turn {
        // Starting in a later wave gives no observations for prior waves.
        for card in &turn.attack_priority {
            apply_attack_card_member_lineup_change(members, card, np_use_counts);
        }
    }
    if let Some(turn) = turn {
        for action in turn_preparation_actions(turn) {
            if let Some(resolved) =
                resolve_available_member_action(members, original_members, action)
            {
                apply_party_member_lineup_change_at(
                    members,
                    &resolved,
                    ChangeOrderTiming::EndOfTurn,
                );
            }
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
        for turn_index in 0..completed + usize::from(current) {
            let key = (scene_index, turn_index);
            let submission = battle.normal_submissions.get(&key);
            // Only infer preparation from the plan for turns we never observed.
            // A hand taken over after Attack can have NPs but no preparation.
            let prepared = submission.map_or(
                turn_index < completed || battle.executed_turn_key == Some(key),
                |hand| hand.prepared,
            );
            let prepared_turn = scene.turns.get(turn_index).filter(|_| prepared);
            if let Some(turn) = prepared_turn {
                for action in turn_preparation_actions(turn) {
                    if let Some(resolved) =
                        resolve_available_member_action(&members, &original_members, action)
                    {
                        apply_party_member_lineup_change(&mut members, &resolved);
                    }
                }
            }

            if turn_index < completed {
                replay_completed_turn(
                    &mut members,
                    &original_members,
                    prepared_turn,
                    submission.and_then(|hand| hand.np_slots.as_deref()),
                    &mut np_use_counts,
                );
            }
        }
    }
    members
}
