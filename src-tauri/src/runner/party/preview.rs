//! Read-only editor projections. Each position refers to an original project slot.
//! Neither a projected attack nor the projection itself enters the live battle.

use super::*;
use crate::{AdvancedBattleTurn, GrandAttackMode};

type PartyOrder = [Option<usize>; 6];

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ScenePartyPreview {
    controls: Vec<PartyOrder>,
    turns: Vec<TurnPartyPreview>,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct TurnPartyPreview {
    start: PartyOrder,
    /// State before each preparation row, then the state for appending a row.
    actions: Vec<PartyOrder>,
    attack: PartyOrder,
    control_count: usize,
}

struct Preview {
    original: [Option<PartyMemberRuntime>; 6],
    party: ObservedPartyState,
}

impl Preview {
    fn new(config: &RunConfig) -> Self {
        let original = build_party_members(config);
        Self {
            party: ObservedPartyState::new(original.clone()),
            original,
        }
    }

    fn order(&self) -> PartyOrder {
        self.party
            .members
            .each_ref()
            .map(|m| m.as_ref().map(|member| member.slot_index))
    }

    fn prepare(&mut self, actions: &[Action], control_count: usize) -> TurnPartyPreview {
        let start = self.order();
        let mut rows = Vec::with_capacity(actions.len() + 1);
        for action in actions {
            rows.push(self.order());
            self.party.replay_action(&self.original, action);
        }
        let attack = self.order();
        rows.push(attack);
        TurnPartyPreview {
            start,
            actions: rows,
            attack,
            control_count,
        }
    }

    fn control(&mut self, actions: &[Action], rows: &mut Vec<PartyOrder>) {
        let index = rows.len();
        // The extra snapshot is the insertion point for a new control action.
        if index <= actions.len() {
            rows.push(self.order());
        }
        if let Some(action) = actions.get(index) {
            self.party.replay_action(&self.original, action);
        }
    }

    fn finish_grand_turn(&mut self, turn: &AdvancedBattleTurn) {
        match turn.attack_mode {
            GrandAttackMode::Grand => self.party.finish_planned_attack(&[]),
            GrandAttackMode::Normal => {
                let priority = grand_attack_priority(&self.party.members, &turn.attack_priority);
                self.party.finish_planned_attack(&priority);
            }
        }
    }
}

pub(crate) fn normal_party_preview(
    config: &RunConfig,
    scenes: &[BattleScene],
) -> Vec<ScenePartyPreview> {
    let mut preview = Preview::new(config);
    let mut result = Vec::with_capacity(scenes.len());
    for scene in scenes {
        let mut turns = Vec::with_capacity(scene.turns.len());
        for turn in &scene.turns {
            turns.push(preview.prepare(&turn.preparation_actions, 0));
            preview.party.finish_normal_turn(turn);
        }
        result.push(ScenePartyPreview {
            controls: Vec::new(),
            turns,
        });
    }
    result
}

pub(crate) fn grand_party_preview(
    config: &RunConfig,
    scenes: &[AdvancedBattleScene],
) -> Vec<ScenePartyPreview> {
    let mut preview = Preview::new(config);
    let servants = config.grand_servants_for_party(&preview.original);
    let mut result = Vec::with_capacity(scenes.len());
    for scene in scenes {
        let mut turns = Vec::with_capacity(scene.turns.len());
        let actions = &scene.control_actions;
        let mut controls = Vec::with_capacity(actions.len() + 1);
        // Assume the first hand starts the sequence. Extra waiting turns and the
        // target of a hand-dependent automatic swap are only known at runtime.
        let early_start = grand_startup_can_run_before_attack(scene, &servants);
        preview.control(actions, &mut controls);
        for (index, turn) in scene.turns.iter().enumerate() {
            let mut rows = preview.prepare(&turn.actions, controls.len().min(actions.len()));
            // Starting in Battle reaches the already-started Attack branch on
            // Turn 1. Starting on the hand goes directly to card selection.
            if index > 0 || early_start {
                preview.control(actions, &mut controls);
            }
            rows.attack = preview.order();
            turns.push(rows);
            preview.finish_grand_turn(turn);
        }
        // Controls can outlast the preparation list. Only the attack repeats.
        while controls.len() < actions.len() {
            preview.control(actions, &mut controls);
            if let Some(last) = scene.turns.last() {
                preview.finish_grand_turn(last);
            }
        }
        if controls.len() == actions.len() {
            controls.push(preview.order());
        }
        result.push(ScenePartyPreview { controls, turns });
    }
    result
}

#[cfg(test)]
mod tests;
