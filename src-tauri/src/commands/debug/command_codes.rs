use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

use crate::screen::{CommandCardMatch, CommandCardRead};

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandCardCheck {
    pub(super) servant_id: u32,
    pub(super) suit: CommandCardSuit,
    pub(super) command_code_id: u32,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum CommandCardSuit {
    A,
    B,
    Q,
}

impl CommandCardSuit {
    fn code(self) -> &'static str {
        match self {
            Self::A => "a",
            Self::B => "b",
            Self::Q => "q",
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CommandCardCheckResult {
    condition: CommandCardCheck,
    template_available: bool,
    matched_slots: Vec<u32>,
    unconfirmed_owner_slots: Vec<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum CommandCardScreen {
    Attack,
    Unknown,
    Other,
}

impl From<&str> for CommandCardScreen {
    fn from(label: &str) -> Self {
        match label {
            "Attack" => Self::Attack,
            "Unknown" => Self::Unknown,
            _ => Self::Other,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugCommandCards {
    pub(super) cards: Vec<CommandCardMatch>,
    checks: Vec<CommandCardCheckResult>,
    screen: CommandCardScreen,
}

impl DebugCommandCards {
    pub(super) fn non_attack() -> Self {
        Self {
            cards: Vec::new(),
            checks: Vec::new(),
            screen: CommandCardScreen::Other,
        }
    }

    pub(super) fn from_read(
        mut read: CommandCardRead,
        conditions: Vec<CommandCardCheck>,
        screen: CommandCardScreen,
    ) -> Self {
        let checks: Vec<_> = conditions
            .into_iter()
            .map(|condition| {
                let template_available = read
                    .loaded_command_code_ids
                    .contains(&condition.command_code_id);
                let mut matched_slots = Vec::new();
                let mut unconfirmed_owner_slots = Vec::new();
                for card in read.cards.iter().filter(|card| {
                    template_available
                        && card.suit.as_deref() == Some(condition.suit.code())
                        && card.command_code.as_ref().map(|code| code.id)
                            == Some(condition.command_code_id)
                }) {
                    match card.servant_id {
                        Some(id) if id == condition.servant_id => matched_slots.push(card.slot),
                        None => unconfirmed_owner_slots.push(card.slot),
                        _ => {}
                    }
                }
                CommandCardCheckResult {
                    condition,
                    template_available,
                    matched_slots,
                    unconfirmed_owner_slots,
                }
            })
            .collect();

        let reported_slots: BTreeSet<_> = checks
            .iter()
            .flat_map(|check| {
                check
                    .matched_slots
                    .iter()
                    .chain(&check.unconfirmed_owner_slots)
            })
            .copied()
            .collect();
        for card in &mut read.cards {
            if !reported_slots.contains(&card.slot) {
                card.command_code = None;
            }
        }
        Self {
            cards: read.cards,
            checks,
            screen,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn checks_require_the_same_slots_owner_suit_and_code() {
        let rect = json!({"x": 0.1, "y": 0.2, "w": 0.2, "h": 0.4});
        let cards: Vec<_> = [
            (Some(21), "b", 101),
            (Some(21), "b", 102),
            (Some(21), "q", 102),
            (Some(22), "b", 101),
            (None, "b", 101),
        ]
        .into_iter()
        .enumerate()
        .map(|(slot, (owner, suit, id))| {
            json!({
                "slot": slot, "x": 0.1, "y": 0.3, "cardRegion": rect, "faceRegion": rect,
                "suit": suit, "servantId": owner, "isStunned": false, "critChance": 90,
                "commandCode": {"id": id, "score": 0.92, "region": rect}
            })
        })
        .collect();
        let read = serde_json::from_value(json!({
            "cards": cards, "loadedCommandCodeIds": [101, 102]
        }))
        .unwrap();
        let conditions = [
            (21, CommandCardSuit::B, 101),
            (21, CommandCardSuit::Q, 102),
            (23, CommandCardSuit::B, 101),
            (21, CommandCardSuit::Q, 103),
        ]
        .into_iter()
        .map(|(servant_id, suit, command_code_id)| CommandCardCheck {
            servant_id,
            suit,
            command_code_id,
        })
        .collect();

        let result = DebugCommandCards::from_read(read, conditions, CommandCardScreen::Attack);
        assert_eq!(result.checks[0].matched_slots, [0]);
        assert_eq!(result.checks[1].matched_slots, [2]);
        assert!(result.checks[2].matched_slots.is_empty());
        assert_eq!(result.checks[2].unconfirmed_owner_slots, [4]);
        assert_eq!(result.cards[4].command_code.as_ref().unwrap().score, 0.92);
        assert!(result.checks[2].template_available);
        assert!(result.checks[3].matched_slots.is_empty());
        assert!(!result.checks[3].template_available);
        assert!(result.cards[0].command_code.is_some());
        assert!(result.cards[1].command_code.is_none());
        assert!(result.cards[3].command_code.is_none());
        assert_eq!(result.cards[1].crit_chance, Some(90));
    }

    #[test]
    fn known_non_attack_labels_skip_card_checks() {
        assert_eq!(CommandCardScreen::from("Battle"), CommandCardScreen::Other);
        assert_eq!(
            CommandCardScreen::from("CraftEssenceEnhancement"),
            CommandCardScreen::Other
        );
        let result = DebugCommandCards::non_attack();
        assert_eq!(result.screen, CommandCardScreen::Other);
        assert!(result.cards.is_empty());
        assert!(result.checks.is_empty());
    }

    #[test]
    fn legacy_cards_without_texture_information_remain_available() {
        let rect = json!({"x": 0.1, "y": 0.2, "w": 0.2, "h": 0.4});
        let read = serde_json::from_value(json!({"cards": [{
            "slot": 0, "x": 0.1, "y": 0.3, "cardRegion": rect, "faceRegion": rect,
            "suit": "a", "servantId": 21, "isStunned": false
        }]}))
        .unwrap();
        let result = DebugCommandCards::from_read(read, Vec::new(), "Unknown".into());
        assert_eq!(result.screen, CommandCardScreen::Unknown);
        assert_eq!(result.cards[0].servant_id, Some(21));
        assert!(result.checks.is_empty());
    }
}
