//! Adapt the compiled recording to Mash's per-turn Grand Battle strategy.
use super::*;
use crate::{
    default_grand_card_priority, default_grand_np_card, AdvancedBattleScene, AdvancedBattleTurn,
    GrandCardRuleConfig, GrandCardRuleSlotConfig, GrandCardStrategy, GrandClass,
    GrandServantConfig,
};

pub(crate) fn apply_grand_mode(entry: &mut projects::ConfigExportEntry, class: GrandClass) {
    let project = &mut entry.project;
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

    // Grand battles have one wave. Keep every recorded turn in playback order.
    let scenes = std::mem::take(&mut entry.battle_scenes);
    if let Some(first) = scenes.first() {
        entry.advanced_battle_scenes = vec![AdvancedBattleScene {
            id: first.id.clone(),
            enemy_target: None,
            main_output: None,
            // The recording already contains its own swaps.
            grand_auto_order_change: Some(false),
            command_conditions: vec![],
            control_actions: vec![],
            turns: scenes
                .into_iter()
                .flat_map(|scene| scene.turns)
                .map(|turn| grand_turn(project, turn))
                .collect(),
            startup_actions: vec![],
            rules: vec![],
        }];
    }
}

fn grand_turn(project: &Project, turn: BattleTurn) -> AdvancedBattleTurn {
    let mut actions = turn.preparation_actions;
    // The Grand scene's enemyTarget is shared by all turns. A recorded
    // attack target applies to this turn only, after the last skill.
    if turn.enemy_target.is_some() {
        actions.push(Action::EnemyTarget {
            id: new_id(),
            target: turn.enemy_target,
        });
    }
    let grand_card_strategy = card_strategy(project, turn.attack_priority);
    AdvancedBattleTurn {
        id: turn.id,
        actions,
        grand_card_strategy,
    }
}

fn card_strategy(project: &Project, cards: Vec<AttackCard>) -> Option<GrandCardStrategy> {
    if cards.iter().all(|card| card.card.is_none()) {
        return None;
    }
    // battle_turn pads to three slots; blanks stay unrestricted.
    let slots = cards
        .into_iter()
        .map(|card| {
            let (kind, color) = match card.card.as_deref().and_then(|s| s.rsplit_once('_')) {
                Some((_, "np")) => ("np", "any"),
                Some((_, color)) => ("command", color),
                None => ("any", "any"),
            };
            // Use the original member even if the attack follows an order change.
            let slot_index = card
                .member_id
                .as_ref()
                .and_then(|id| project.slots.iter().position(|s| &s.id == id));
            GrandCardRuleSlotConfig {
                command_code_id: None,
                member_id: card.member_id,
                slot_index: slot_index.map(|i| i as u32),
                servant_id: card.servant_id,
                is_support: card.is_support,
                grand_servant: false,
                kind: kind.into(),
                color: color.into(),
            }
        })
        .collect();
    Some(GrandCardStrategy {
        custom_rules: vec![GrandCardRuleConfig {
            id: new_id(),
            name: "Chaldea 出卡".into(),
            slots,
        }],
        ..Default::default()
    })
}
