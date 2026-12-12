use super::*;

#[test]
fn grand_auto_main_exquisite_damage_puts_np_last() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card(0, Some(10), Some("q"), None),
        command_card(1, Some(10), Some("a"), None),
        command_card(2, Some(20), Some("b"), None),
        command_card(3, Some(30), Some("q"), None),
        command_card(4, Some(30), Some("a"), None),
    ];
    let nps = vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)];
    let grands = vec![grand_config(10, "buster", "damage")];
    let picks = choose_advanced_auto_picks(
        &scene,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &grands,
        &GrandCardStrategy::default(),
    );

    assert_eq!(pick_labels(&picks), vec!["C0", "C1", "NP0"]);
}

#[test]
fn grand_auto_main_np_color_chain_places_np_last() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card(0, Some(10), Some("b"), None),
        command_card(1, Some(10), Some("b"), None),
        command_card(2, Some(20), Some("a"), None),
        command_card(3, Some(30), Some("q"), None),
        command_card(4, Some(30), Some("a"), None),
    ];
    let nps = vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)];
    let grands = vec![grand_config(10, "buster", "np")];
    let picks = choose_advanced_auto_picks(
        &scene,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &grands,
        &GrandCardStrategy::default(),
    );

    assert_eq!(pick_labels(&picks), vec!["C0", "C1", "NP0"]);
}

#[test]
fn grand_auto_fallback_uses_deputy_np_as_overcharge_before_main_np() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card(0, Some(10), Some("a"), None),
        command_card(1, Some(20), Some("q"), None),
        command_card(2, Some(30), Some("b"), None),
        command_card(3, Some(30), Some("b"), None),
        command_card(4, Some(30), Some("b"), None),
    ];
    let nps = vec![np_slot(0, true), np_slot(1, true), np_slot(2, false)];
    let grands = vec![
        grand_config(10, "arts", "np"),
        grand_config(20, "quick", "damage"),
    ];
    let picks = choose_advanced_auto_picks(
        &scene,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &grands,
        &GrandCardStrategy::default(),
    );

    assert_eq!(pick_labels(&picks), vec!["NP1", "C0", "NP0"]);
}

/// Reproduces the real-world Iori (id 405, buster NP) hand:
/// front [405, 7, 8] with hand [a/8, a/405, a/8, b/7, a/7] and NP1
/// (slot 0) ready. The hand can form a tier-3 "same-color arts +
/// has main 405" combo, but main NP is buster and only 1 buster
/// card is available, so the NP cannot fit any same-color chain.
/// Pre-fix the picker chose the all-arts combo and let the ready
/// main NP rot. With the new "main NP ready" tier, the picker must
/// include NP0 in the final picks.
#[test]
fn grand_auto_fires_ready_main_np_when_color_does_not_fit_same_color_chain() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card(0, Some(8), Some("a"), None),
        command_card(1, Some(405), Some("a"), None),
        command_card(2, Some(8), Some("a"), None),
        command_card(3, Some(7), Some("b"), None),
        command_card(4, Some(7), Some("a"), None),
    ];
    let nps = vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)];
    let grands = vec![grand_config(405, "buster", "damage")];
    let picks = choose_advanced_auto_picks(
        &scene,
        &cards,
        &nps,
        &[Some(405), Some(7), Some(8)],
        &[false, false, false],
        &grands,
        &GrandCardStrategy::default(),
    );

    assert!(
        picks
            .iter()
            .any(|pick| matches!(pick, Pick::Np { slot: 0, .. })),
        "picker dropped the ready main NP: {:?}",
        pick_labels(&picks)
    );
}

/// A ready main NP must outrank a deputy three-card same-color
/// chain, even though tier-4 deputy chains used to score above any
/// non-main combo. Front party: [10 (main), 20 (deputy), 30].
/// Hand contains a clean three-arts deputy chain plus the main NP
/// alone with no support cards from main, so the ONLY way to fire
/// the main NP is to give up the deputy chain.
#[test]
fn grand_auto_main_np_outranks_deputy_three_card_chain() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card(0, Some(20), Some("a"), None),
        command_card(1, Some(20), Some("a"), None),
        command_card(2, Some(20), Some("a"), None),
        command_card(3, Some(30), Some("b"), None),
        command_card(4, Some(30), Some("q"), None),
    ];
    let nps = vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)];
    let grands = vec![
        grand_config(10, "buster", "damage"),
        grand_config_at(1, 20, "arts", "np"),
    ];
    let picks = choose_advanced_auto_picks(
        &scene,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &grands,
        &GrandCardStrategy::default(),
    );

    assert!(
        picks
            .iter()
            .any(|pick| matches!(pick, Pick::Np { slot: 0, .. })),
        "main NP was not fired: {:?}",
        pick_labels(&picks)
    );
}

#[test]
fn grand_auto_respects_custom_exquisite_brave_chain_priority_order() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card(0, Some(20), Some("a"), None),
        command_card(1, Some(20), Some("b"), None),
        command_card(2, Some(20), Some("q"), None),
        command_card(3, Some(30), Some("a"), None),
        command_card(4, Some(30), Some("q"), None),
    ];
    let nps = vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)];
    let grands = vec![
        grand_config(10, "buster", "damage"),
        grand_config_at(1, 20, "arts", "np"),
    ];
    let strategy = GrandCardStrategy {
        chain_priority: vec![
            GrandChainPriorityItem::DeputyBraveChain,
            GrandChainPriorityItem::MainReadyNp,
            GrandChainPriorityItem::MainBraveChain,
            GrandChainPriorityItem::MainColorChain,
            GrandChainPriorityItem::DeputyColorChain,
            GrandChainPriorityItem::Fallback,
        ],
        custom_rules: Vec::new(),
    };
    let picks = choose_advanced_auto_picks(
        &scene,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &grands,
        &strategy,
    );

    assert_eq!(pick_labels(&picks), vec!["C1", "C0", "C2"]);
}

#[test]
fn berserker_grand_auto_main_np_color_chain_clicks_np_last() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card(0, Some(20), Some("b"), None),
        command_card(1, Some(30), Some("b"), None),
        command_card(2, Some(10), Some("a"), None),
        command_card(3, Some(30), Some("q"), None),
        command_card(4, Some(20), Some("a"), None),
    ];
    let nps = vec![np_slot(0, true), np_slot(1, false), np_slot(2, false)];
    let grands = vec![grand_config(10, "buster", "damage")];
    let picks = choose_advanced_auto_picks_with_grand_class(
        &scene,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &grands,
        &GrandCardStrategy::default(),
        GrandClass::Berserker,
    );

    assert_eq!(pick_labels(&picks), vec!["C0", "C1", "NP0"]);
}

/// A ready DEPUTY NP, on its own, must NOT outrank a main same-
/// color chain (tier 3). Only the main NP gets the priority bump,
/// because the user expectation of "fire NP instead of charging
/// it" is specifically about the main output.
#[test]
fn grand_auto_deputy_ready_np_does_not_outrank_main_same_color_chain() {
    let scene = empty_advanced_scene();
    let cards = vec![
        command_card(0, Some(10), Some("a"), None),
        command_card(1, Some(10), Some("a"), None),
        command_card(2, Some(30), Some("a"), None),
        command_card(3, Some(30), Some("b"), None),
        command_card(4, Some(30), Some("q"), None),
    ];
    let nps = vec![np_slot(0, false), np_slot(1, true), np_slot(2, false)];
    let grands = vec![
        grand_config(10, "arts", "np"),
        grand_config_at(1, 20, "buster", "damage"),
    ];
    let picks = choose_advanced_auto_picks(
        &scene,
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &grands,
        &GrandCardStrategy::default(),
    );

    let labels = pick_labels(&picks);
    assert!(
        !labels.iter().any(|label| label == "NP1"),
        "deputy NP should not displace main same-color chain: {:?}",
        labels
    );
}
