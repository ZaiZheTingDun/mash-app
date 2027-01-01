use super::*;
use crate::runner::tests::{command_card, minimal_run_config_json, np_slot, pick_labels};
use serde_json::json;
use std::cell::{Cell, RefCell};

#[derive(Default)]
struct Replay {
    fallback_reads: Cell<usize>,
    skips: RefCell<Vec<SkippedCode>>,
    submitted: Vec<Pick>,
}

impl NormalAttackIo for Replay {
    fn scene_priority(&self) -> Option<&[AttackCard]> {
        self.fallback_reads.set(self.fallback_reads.get() + 1);
        None
    }

    fn skipped(&self, skip: SkippedCode) {
        self.skips.borrow_mut().push(skip);
    }

    fn submit(
        &mut self,
        picks: &[Pick],
        cards: &[CommandCardMatch],
        party: &[Option<u32>; 3],
    ) -> AutomationResult<()> {
        assert!(self.submitted.is_empty());
        for pick in picks {
            let Pick::Card {
                slot,
                point,
                servant_id,
                ..
            } = pick
            else {
                continue;
            };
            let card = cards.iter().find(|card| card.slot == *slot).unwrap();
            assert!(party.contains(servant_id));
            assert_eq!((point.x, point.y), (card.x, card.y));
        }
        self.submitted.extend_from_slice(picks);
        Ok(())
    }

    #[cfg(dev)]
    fn decision_span(&self) -> tracing::Span {
        tracing::Span::none()
    }
}

#[test]
fn normal_attack_submits_the_reserved_code_after_strict_skip_or_color_fallback() {
    let scenes: Vec<BattleScene> = serde_json::from_value(json!([{
        "id":"wave", "turns":[{"id":"turn", "attackPriority":[
            {"id":"r1", "card":"servant_1_buster", "commandCodeId":1},
            {"id":"r2", "card":"servant_1_buster", "commandCodeId":2},
            {"id":"a", "card":"servant_1_arts"},
            {"id":"q", "card":"servant_1_quick"}
        ]}]
    }]))
    .unwrap();
    let mut cards = [
        command_card(0, Some(42), Some("b"), Some(100)),
        command_card(1, Some(42), Some("b"), Some(10)),
        command_card(2, Some(42), Some("a"), None),
        command_card(3, Some(42), Some("q"), None),
        command_card(4, Some(99), Some("q"), None),
    ];
    for card in &mut cards {
        card.x = (card.slot as f64 + 0.5) / 5.0;
        card.y = 0.75;
    }
    cards[0].command_code = Some(crate::screen::CommandCodeMatch {
        id: 2,
        score: 0.91,
        region: cards[0].card_region,
    });
    let mut config: RunConfig = serde_json::from_value(minimal_run_config_json()).unwrap();
    assert_eq!(config.command_code_mode, CommandCodeMode::Strict);
    let battle = BattleState::new();
    for mode in [CommandCodeMode::Strict, CommandCodeMode::Prefer] {
        config.command_code_mode = mode;
        let decision = decision::AttackDecision::resolve(&config, &battle, &scenes, None);
        let read = decision.recognition();
        assert_eq!(read.ids, [1, 2]);
        assert!(read.recognize_command_cards);
        let AttackRules::Normal(Some(turn)) = decision.rules else {
            panic!("missing normal turn")
        };
        let mut replay = Replay::default();
        NormalAttackHand {
            cards: &cards,
            nps: &[],
            party_ids: &[Some(42), Some(99), None],
            party_supports: &[false; 3],
            preferences: decision.preferences,
        }
        .play(&mut replay, Some(&turn.attack_priority))
        .unwrap();
        assert_eq!(replay.fallback_reads.get(), 0);
        let slots = replay
            .submitted
            .iter()
            .map(|pick| {
                let Pick::Card { slot, .. } = pick else {
                    unreachable!()
                };
                slot + 1
            })
            .collect::<Vec<_>>();
        let skips = replay.skips.into_inner();
        if mode == CommandCodeMode::Strict {
            assert_eq!(slots, [4, 1, 3]);
            assert_eq!(skips.len(), 1);
            assert_eq!(
                (
                    skips[0].id,
                    skips[0].source.as_str(),
                    skips[0].suit.as_deref()
                ),
                (1, "第 1 手", Some("b"))
            );
        } else {
            assert_eq!(slots, [2, 1, 3]);
            assert!(skips.is_empty());
            assert!(matches!(
                replay.submitted[0],
                Pick::Card {
                    code_match: Some((1, CommandCodeOutcome::ColorFallback)),
                    ..
                }
            ));
        }
        assert!(matches!(
            replay.submitted[1],
            Pick::Card {
                code_match: Some((2, CommandCodeOutcome::Matched)),
                ..
            }
        ));
    }
}

#[test]
fn normal_attack_replays_the_previous_np_before_matching_the_replacements_command_code() {
    let mut config = minimal_run_config_json();
    config["servantSelections"] = json!([
        {"slotIndex":0,"servantId":16,"memberId":"arash"},
        {"slotIndex":2,"servantId":30,"memberId":"ally"},
        {"slotIndex":3,"servantId":10,"memberId":"own"}
    ]);
    config["supportServantId"] = json!(10);
    config["supportMemberId"] = json!("support");
    config["supportSlotIndex"] = json!(1);
    let config: RunConfig = serde_json::from_value(config).unwrap();
    let scenes: Vec<BattleScene> = serde_json::from_value(json!([{
        "id":"wave", "turns":[
            {"id":"before","attackPriority":[
                {"id":"retire","card":"servant_1_np"},
                {"id":"support","card":"servant_2_arts"},
                {"id":"ally","card":"servant_3_buster"}
            ]},
            {"id":"after","attackPriority":[
                {"id":"own","card":"servant_1_buster","commandCodeId":2},
                {"id":"support","card":"servant_2_buster"},
                {"id":"ally","card":"servant_3_quick"}
            ]}
        ]
    }]))
    .unwrap();
    let mut battle = BattleState::new();
    let mut play = |index, cards: &[CommandCardMatch], nps: &[NoblePhantasmMatch]| {
        battle.current_turn_index = index;
        battle.executed_turn_key = Some((battle.current_scene_index, index));
        let decision = decision::AttackDecision::resolve(&config, &battle, &scenes, None);
        let read = decision.recognition();
        assert!(read.recognize_command_cards);
        assert_eq!(read.recognize_noble_phantasms, !nps.is_empty());
        let AttackRules::Normal(Some(turn)) = decision.rules else {
            panic!("missing normal turn")
        };
        // Rebuild from the original party on each attack, just as the runner does.
        let members = normal_current_party_members_from(
            build_party_members(&config),
            &scenes,
            battle.current_scene_index,
            battle.current_turn_index,
            battle.executed_turn_key,
        );
        let (party_ids, party_supports) =
            frontline_party_ids_and_supports(&frontline_party_members(&members));
        assert_eq!(party_supports, [false, true, false]);
        let mut replay = Replay::default();
        NormalAttackHand {
            cards,
            nps,
            party_ids: &party_ids,
            party_supports: &party_supports,
            preferences: decision.preferences,
        }
        .play(&mut replay, Some(&turn.attack_priority))
        .unwrap();
        assert!(replay.skips.into_inner().is_empty());
        (party_ids, read.ids, replay.submitted)
    };

    let card = |slot, servant, support, suit: &str| {
        let mut card = command_card(slot, Some(servant), Some(suit), None);
        card.is_support = support;
        card.x = (slot as f64 + 0.5) / 5.0;
        card.y = 0.75;
        card
    };
    let before = [
        card(0, 16, false, "b"),
        card(1, 30, false, "b"),
        card(2, 16, false, "a"),
        card(3, 10, true, "a"),
        card(4, 30, false, "q"),
    ];
    let nps = [np_slot(0, true), np_slot(1, false), np_slot(2, false)];
    let (front, codes, picks) = play(0, &before, &nps);
    assert_eq!(front, [Some(16), Some(10), Some(30)]);
    assert!(codes.is_empty());
    assert_eq!(pick_labels(&picks), ["NP0", "C3", "C1"]);

    // The support has the same code. The replacement's earlier Buster has no code.
    let mut after = [
        card(0, 10, false, "b"),
        card(1, 10, true, "b"),
        card(2, 30, false, "q"),
        card(3, 10, true, "a"),
        card(4, 10, false, "b"),
    ];
    for slot in [1, 4] {
        after[slot].command_code = Some(crate::screen::CommandCodeMatch {
            id: 2,
            score: 0.91,
            region: after[slot].card_region,
        });
    }
    let (front, codes, picks) = play(1, &after, &[]);
    assert_eq!(front, [Some(10), Some(10), Some(30)]);
    assert_eq!(codes, [2]);
    assert_eq!(pick_labels(&picks), ["C4", "C1", "C2"]);
    assert!(matches!(
        picks[0],
        Pick::Card {
            code_match: Some((2, CommandCodeOutcome::Matched)),
            ..
        }
    ));
}

#[test]
fn retry_samples_only_nps_that_survived_the_initial_priority_walk() {
    use selection_runtime::should_sample_np_gauge;

    let scenes: Vec<BattleScene> = serde_json::from_value(json!([{
        "id":"wave", "turns":[{"id":"turn", "attackPriority":[
            {"id":"np","card":"servant_1_np"}
        ]}]
    }]))
    .unwrap();
    let config: RunConfig = serde_json::from_value(minimal_run_config_json()).unwrap();
    let mode = config.noble_phantasm_detection_mode;
    let decision = decision::AttackDecision::resolve(&config, &BattleState::new(), &scenes, None);
    assert!(should_sample_np_gauge(mode, None, || decision.requires_np()));

    for (percent, touko_title, expected, retry_needs_np) in [
        (0, false, ["C0", "C1", "C2"], false),
        (0, true, ["NP0", "C0", "C1"], true),
        (90, false, ["C0", "C1", "C2"], false),
        (100, false, ["NP0", "C0", "C1"], true),
    ] {
        let cards = (0..5)
            .map(|slot| command_card(slot, Some(42), Some("a"), None))
            .collect::<Vec<_>>();
        let party_ids = [Some(42), None, None];
        let mut nps = [
            np_slot(0, percent >= 100),
            np_slot(1, false),
            np_slot(2, false),
        ];
        nps[0].gauge_sequence_value = Some(percent.to_string());
        nps[0].gauge_sequence_accepted = Some(true);
        let candidates = touko_candidates(&nps);
        apply_touko_matches(&mut nps, &candidates, if touko_title { &[0] } else { &[] });
        let mut replay = Replay::default();
        NormalAttackHand {
            cards: &cards,
            nps: &nps,
            party_ids: &party_ids,
            party_supports: &[false; 3],
            preferences: decision.preferences,
        }
        .play(&mut replay, Some(&scenes[0].turns[0].attack_priority))
        .unwrap();
        let plan = AttackRetryPlan {
            picks: replay.submitted,
            cards,
            party_ids,
        };
        assert_eq!(pick_labels(&plan.picks), expected);
        let sample = should_sample_np_gauge(mode, Some(&plan), || decision.requires_np());
        assert_eq!(sample, retry_needs_np);
        assert!(!should_sample_np_gauge(
            NoblePhantasmDetectionMode::Card,
            Some(&plan),
            || decision.requires_np()
        ));
        let refreshed = plan
            .retry_nps(|| {
                assert!(sample, "a command-only retry must not read the gauge cache");
                Ok(Some((0..3).map(|slot| np_slot(slot, false)).collect()))
            })
            .unwrap()
            .unwrap();
        assert_eq!(!refreshed.is_empty(), retry_needs_np);
        let picks = refresh_retry_picks_for_np_state(&plan.picks, &plan.cards, &refreshed, false);
        if retry_needs_np {
            assert_eq!(pick_labels(&picks), ["C2", "C0", "C1"]);
        } else {
            assert_eq!(pick_labels(&picks), expected);
        }
    }
}

#[test]
fn normal_attack_without_priority_exhausts_actionable_cards_before_stunned_cards() {
    let mut cards = [
        command_card(0, Some(42), Some("b"), None),
        command_card(1, Some(42), Some("q"), None),
        command_card(2, Some(42), Some("a"), None),
    ];
    cards[0].is_stunned = true;
    let mut replay = Replay::default();
    NormalAttackHand {
        cards: &cards,
        nps: &[],
        party_ids: &[Some(42), None, None],
        party_supports: &[false; 3],
        preferences: AttackPreferences {
            prefer_crit: false,
            code_mode: CommandCodeMode::Strict,
        },
    }
    .play(&mut replay, None)
    .unwrap();
    assert_eq!(replay.fallback_reads.get(), 1);
    assert_eq!(pick_labels(&replay.submitted), ["C1", "C2", "C0"]);
}
