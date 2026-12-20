use super::*;
use crate::runner::tests::{command_card, frontline_member, grand_config};
use serde_json::json;

struct Replay {
    members: [Option<PartyMemberRuntime>; 6],
    hand: Vec<CommandCardMatch>,
    events: Vec<&'static str>,
    selected: Vec<u32>,
}

impl Replay {
    fn party(&self) -> Frontline {
        frontline_party_ids_and_supports(&frontline_party_members(&self.members))
    }
}

impl FollowupIo for Replay {
    fn members(&self, _: &AdvancedBattleScene) -> [Option<PartyMemberRuntime>; 6] {
        self.members.clone()
    }

    fn perform_actions(&mut self, turn: &BattleTurn) -> AutomationResult<bool> {
        self.events.push("skills");
        for action in &turn.preparation_actions {
            apply_party_member_lineup_change(&mut self.members, action);
        }
        Ok(true)
    }

    fn open_attack(&mut self, _: &str) -> AutomationResult<bool> {
        self.events.push("attack");
        Ok(true)
    }

    fn read_hand(&mut self, party: &[Option<u32>; 3]) -> AutomationResult<Option<AttackFrame>> {
        self.events.push("read");
        assert_eq!(*party, self.party().0);
        Ok(Some((self.hand.clone(), vec![])))
    }

    fn submit(
        &mut self,
        picks: &[Pick],
        cards: &[CommandCardMatch],
        party: &[Option<u32>; 3],
    ) -> AutomationResult<()> {
        self.events.push("tap");
        assert_eq!(*party, self.party().0);
        self.selected = picks
            .iter()
            .map(|pick| {
                let Pick::Card { slot, .. } = pick else {
                    panic!("unexpected NP")
                };
                *slot
            })
            .collect();
        assert!(matches!(
            picks[0],
            Pick::Card {
                code_match: Some((101, CommandCodeOutcome::Matched)),
                ..
            }
        ));
        assert_eq!(
            cards[self.selected[0] as usize]
                .command_code
                .as_ref()
                .unwrap()
                .id,
            101
        );
        Ok(())
    }

    fn skipped(&self, _: SkippedCode) {
        panic!("unexpected strict skip")
    }

    #[cfg(dev)]
    fn decision_span(&self) -> tracing::Span {
        tracing::Span::none()
    }
}

#[test]
fn startup_and_order_change_submit_the_code_from_each_new_hand() {
    let scene = serde_json::from_value(json!({"id":"wave"})).unwrap();
    let mut replay = Replay {
        members: [
            frontline_member("front", 0, 10, false),
            None,
            None,
            frontline_member("back", 3, 40, false),
            None,
            None,
        ],
        hand: vec![],
        events: vec![],
        selected: vec![],
    };
    for (action, owner, marked_slot) in [
        (
            json!({"id":"startup","type":"servant","servant":"servant_1","skill":"skill_1"}),
            10,
            0,
        ),
        (
            json!({"id":"swap","type":"equipment","skill":"skill_3",
            "orderChange":{"front":"servant_1","back":"servant_4"}}),
            40,
            2,
        ),
    ] {
        let turn =
            serde_json::from_value(json!({"id":"turn","preparationActions":[action]})).unwrap();
        let strategy = serde_json::from_value(json!({"customRules":[{
        "id":"code","name":"红红蓝","slots":[
            {"servantId":owner,"kind":"command","color":"buster","commandCodeId":101},
            {"servantId":owner,"kind":"command","color":"buster"},
            {"servantId":owner,"kind":"command","color":"arts"}
        ]}]}))
        .unwrap();
        replay.hand = ["b", "a", "b"]
            .iter()
            .enumerate()
            .map(|(slot, suit)| command_card(slot as u32, Some(owner), Some(suit), None))
            .collect();
        replay.hand[marked_slot].command_code = Some(crate::screen::CommandCodeMatch {
            id: 101,
            score: 1.0,
            region: replay.hand[marked_slot].card_region,
        });
        GrandFollowup {
            scene: &scene,
            attack: &GrandAttack::Strategy(strategy),
            servants: &[grand_config(40, "buster", "damage")],
            class: GrandClass::Saber,
            prefer_crit: false,
            code_mode: CommandCodeMode::Strict,
            allow_np: true,
        }
        .play(&mut replay, &turn, "返回攻击", |runner| runner.party())
        .unwrap();
        assert_eq!(replay.party().0[0], Some(owner));
        assert_eq!(
            replay.selected,
            [marked_slot as u32, 2 - marked_slot as u32, 1]
        );
    }
    assert_eq!(
        replay.events,
        ["skills", "attack", "read", "tap", "skills", "attack", "read", "tap"]
    );
}

mod decision;
mod opening;
