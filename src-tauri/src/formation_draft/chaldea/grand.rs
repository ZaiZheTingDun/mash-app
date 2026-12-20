//! Adapt the compiled recording to Mash's per-turn Grand Battle strategy.
use super::*;
use crate::{
    default_grand_card_priority, default_grand_np_card, AdvancedBattleScene, AdvancedBattleTurn,
    GrandAttackMode, GrandClass, GrandServantConfig,
};

pub(super) fn configure(project: &mut Project, class: GrandClass) {
    project.advanced_mode = true;
    project.grand_class = class;

    // Chaldea marks Grand servants but has no Mash roles. Use formation order
    // and the selected class's role definitions. Never promote an unmarked unit.
    let roles = crate::runner::grand_strategy(class).definition().roles;
    project.grand_servants = project
        .slots
        .iter()
        .enumerate()
        .filter_map(|(i, slot)| {
            let support = slot.kind == "support";
            let id = if support {
                project
                    .support_servant_id
                    .filter(|_| project.support_grand_mode)
            } else {
                slot.servant_id.filter(|_| slot.owned_grand_mode)
            }?;
            Some(GrandServantConfig {
                member_id: Some(slot.id.clone()),
                slot_index: i as u32,
                servant_id: Some(id),
                is_support: support,
                np_card: default_grand_np_card(),
                priority: default_grand_card_priority(),
                role: None,
                lancer_role: None,
            })
        })
        .take(roles.len())
        .collect();
}

// Grand battles use a single wave, regardless of normal-mode grouping.
pub(super) fn scene(turns: Vec<ResolvedTurn>) -> AdvancedBattleScene {
    AdvancedBattleScene {
        id: new_id(),
        enemy_target: None,
        main_output: None,
        // The recording already contains its own swaps.
        grand_auto_order_change: Some(false),
        command_conditions: vec![],
        control_actions: vec![],
        turns: turns.into_iter().map(grand_turn).collect(),
        startup_actions: vec![],
        rules: vec![],
    }
}

fn grand_turn(turn: ResolvedTurn) -> AdvancedBattleTurn {
    let mut actions = turn.actions;
    // The Grand scene's enemyTarget is shared by all turns. A recorded
    // attack target applies to this turn only, after the last skill.
    if turn.enemy_target.is_some() {
        actions.push(Action::EnemyTarget {
            id: new_id(),
            target: turn.enemy_target,
        });
    }
    // An empty recording inherits the Grand strategy. Padding a partial recording
    // with blank normal rows leaves only command cards eligible to fill the gaps.
    let (attack_mode, attack_priority) = if turn.attacks.is_empty() {
        (GrandAttackMode::Grand, Vec::new())
    } else {
        (
            GrandAttackMode::Normal,
            normal_attack_priority(turn.attacks),
        )
    };
    AdvancedBattleTurn {
        id: new_id(),
        actions,
        attack_mode,
        attack_priority,
        grand_card_strategy: None,
    }
}
