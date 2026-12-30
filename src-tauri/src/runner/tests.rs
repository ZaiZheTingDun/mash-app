use super::*;

mod advanced_rules;
mod ap_recovery;
mod attack_selection;
mod battle_flow;
mod battle_load;
mod card_recognition;
mod command_codes;
mod critical_attack;
mod grand_attack;
mod grand_classes;
mod grand_default;
mod grand_rules;
mod normal_attack;
mod np_recognition;
mod party_actions;
mod party_lineup;
mod results;
mod run_config;
mod scene_state;
mod skills;
mod startup;
mod support_ce;
mod support_filters;
mod support_scroll;
mod support_search;
mod turn_strategy;

/// Helper: assert two `f64` are approximately equal. The CE search
/// region math is just adds + multiplies on small constants, so the
/// epsilon is tight.
fn approx(a: f64, b: f64) {
    assert!(
        (a - b).abs() < 1e-9,
        "expected ≈{b}, got {a} (diff {})",
        (a - b).abs()
    );
}

fn rect() -> NormRect {
    NormRect {
        x: 0.0,
        y: 0.0,
        w: 0.1,
        h: 0.1,
    }
}

pub(crate) fn command_card(
    slot: u32,
    servant_id: Option<u32>,
    suit: Option<&str>,
    crit: Option<u32>,
) -> CommandCardMatch {
    command_card_with_state(slot, servant_id, false, false, suit, crit)
}

fn command_card_with_support(
    slot: u32,
    servant_id: Option<u32>,
    is_support: bool,
    suit: Option<&str>,
    crit: Option<u32>,
) -> CommandCardMatch {
    command_card_with_state(slot, servant_id, is_support, false, suit, crit)
}

fn command_card_with_state(
    slot: u32,
    servant_id: Option<u32>,
    is_support: bool,
    is_stunned: bool,
    suit: Option<&str>,
    crit: Option<u32>,
) -> CommandCardMatch {
    CommandCardMatch {
        slot,
        x: 0.0,
        y: 0.0,
        card_region: rect(),
        face_region: rect(),
        crit_digit_regions: None,
        crit_digit_reads: None,
        suit: suit.map(str::to_string),
        icon_score: None,
        icon_region: None,
        servant_id,
        is_support,
        is_stunned,
        ascension: None,
        face_score: None,
        crit_chance: crit,
        support_icon_score: None,
        support_icon_region: None,
        command_code: None,
    }
}

pub(crate) fn np_slot(slot: u32, ready: bool) -> NoblePhantasmMatch {
    NoblePhantasmMatch {
        slot,
        card_region: rect(),
        ready,
        edge_frac: 0.0,
        std_bgr: 0.0,
        edge_threshold: 0.0,
        card_ready: None,
        ready_source: None,
        gauge_digit_count: None,
        gauge_hundreds_visible: None,
        gauge_digit_model_labels: None,
        turn_count_model_label: None,
        gauge_sequence_value: None,
        gauge_sequence_confidence: None,
        gauge_sequence_accepted: None,
        turn_sequence_value: None,
        turn_sequence_confidence: None,
        turn_sequence_accepted: None,
        gauge_region: None,
        np_glow_region: None,
        np_glow_score: None,
        np_glow_ready: None,
    }
}

fn empty_advanced_scene() -> AdvancedBattleScene {
    AdvancedBattleScene {
        id: "advanced_scene_1".into(),
        enemy_target: None,
        main_output: None,
        grand_auto_order_change: None,
        command_conditions: Vec::new(),
        control_actions: Vec::new(),
        turns: Vec::new(),
        startup_actions: Vec::new(),
        rules: Vec::new(),
    }
}

fn normal_turn(preparation_actions: Vec<Action>, attack_priority: Vec<AttackCard>) -> BattleTurn {
    BattleTurn {
        id: "turn_1".into(),
        preparation_actions,
        servant_actions: Vec::new(),
        equipment_actions: Vec::new(),
        command_spell_actions: Vec::new(),
        enemy_target: None,
        attack_priority,
        attack_mode: AttackMode::Normal,
        critical_strategy: CriticalAttackStrategy::default(),
        advanced_card_strategy: AdvancedCardStrategy::default(),
    }
}

fn normal_scene(id: &str, turns: Vec<BattleTurn>) -> BattleScene {
    BattleScene {
        id: id.into(),
        turns,
        preparation_actions: Vec::new(),
        servant_actions: Vec::new(),
        equipment_actions: Vec::new(),
        command_spell_actions: Vec::new(),
        enemy_target: None,
        attack_priority: Vec::new(),
    }
}

pub(super) fn grand_config(
    servant_id: u32,
    np_card: &str,
    priority: &str,
) -> GrandServantRuntimeConfig {
    grand_config_at(0, servant_id, np_card, priority)
}

fn grand_config_at(
    slot_index: usize,
    servant_id: u32,
    np_card: &str,
    priority: &str,
) -> GrandServantRuntimeConfig {
    GrandServantRuntimeConfig {
        slot_index,
        servant_id,
        is_support: false,
        np_card: np_card.into(),
        priority: priority.into(),
        role: if servant_id == 20 { "deputy" } else { "main" }.into(),
    }
}

pub(super) fn pick_labels(picks: &[Pick]) -> Vec<String> {
    picks
        .iter()
        .map(|pick| match pick {
            Pick::Card { slot, .. } => format!("C{slot}"),
            Pick::Np { slot, .. } => format!("NP{slot}"),
        })
        .collect()
}

pub(super) fn frontline_member(
    member_id: &str,
    slot_index: usize,
    servant_id: u32,
    is_support: bool,
) -> Option<PartyMemberRuntime> {
    Some(PartyMemberRuntime {
        member_id: Some(member_id.into()),
        slot_index,
        servant_id: Some(servant_id),
        is_support,
    })
}

// --- RunConfig serde -----------------------------------------------

/// Build the smallest valid RunConfig JSON (omitting all
/// `#[serde(default)]` fields so the test exercises the defaults).
pub(super) fn minimal_run_config_json() -> serde_json::Value {
    serde_json::json!({
        "projectId": "p1",
        "partyOrder": null,
        "supportClassFilter": null,
        "supportServantName": null,
        "servantSelections": [],
        "maxSupportScrolls": 5,
    })
}

fn runtime_member(
    member_id: &str,
    slot_index: usize,
    servant_id: u32,
    is_support: bool,
) -> PartyMemberRuntime {
    PartyMemberRuntime {
        member_id: Some(member_id.into()),
        slot_index,
        servant_id: Some(servant_id),
        is_support,
    }
}

fn extra_picks(
    grand_class: GrandClass,
    cards: Vec<CommandCardMatch>,
    nps: Vec<NoblePhantasmMatch>,
    grands: Vec<GrandServantRuntimeConfig>,
) -> Vec<Pick> {
    choose_advanced_auto_picks_with_grand_class(
        &empty_advanced_scene(),
        &cards,
        &nps,
        &[Some(10), Some(20), Some(30)],
        &[false, false, false],
        &grands,
        &GrandCardStrategy::default(),
        grand_class,
    )
}

fn custom_rule_slot(servant_id: Option<u32>, kind: &str, color: &str) -> GrandCardRuleSlotConfig {
    GrandCardRuleSlotConfig {
        command_code_id: None,
        member_id: None,
        slot_index: None,
        servant_id,
        is_support: false,
        grand_servant: false,
        kind: kind.into(),
        color: color.into(),
    }
}

fn support_row(
    panel: Option<&str>,
    skills: Vec<Option<u32>>,
    append: Vec<Option<u32>>,
) -> SupportRowMatch {
    let region = NormRect {
        x: 0.1,
        y: 0.5,
        w: 0.4,
        h: 0.1,
    };
    SupportRowMatch {
        row_region: region,
        tap: Point::new(0.3, 0.55),
        name_text: "哈贝特洛特".into(),
        name_score: 1.0,
        name_matched_name: None,
        name_region: region,
        np_text: "为你纺织的时光之轮等级5".into(),
        np_score: 1.0,
        np_region: region,
        score_anchor: None,
        score_region: None,
        star_map_score: None,
        grand_star_map_score: None,
        score_text: None,
        score_confidence: None,
        np_matched_name: "为你纺织的时光之轮".into(),
        np_level: Some(5),
        servant_level: None,
        skill_panel: panel.map(str::to_string),
        skill_levels: skills,
        append_skill_levels: append,
        skill_level_diagnostics: Vec::new(),
    }
}

fn anchor_at_y(y: f64) -> NormRect {
    NormRect {
        x: 0.846,
        y,
        w: 0.079,
        h: 0.05,
    }
}

fn portrait_support_row(y: f64) -> SupportRowMatch {
    let mut row = support_row(None, vec![], vec![]);
    row.score_anchor = Some(anchor_at_y(y));
    row.row_region.y = y + 0.116;
    row.name_text.clear();
    row.name_score = 0.0;
    row.np_text.clear();
    row.np_matched_name.clear();
    row.np_score = 0.0;
    row.np_level = None;
    row
}
