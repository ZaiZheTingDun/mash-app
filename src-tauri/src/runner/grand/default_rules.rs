use super::*;

fn filler_slot() -> RuleSlot {
    with_candidate_priority(
        slot(RuleOwner::Any, RuleKind::Command, RuleColor::Any),
        RuleCandidatePriority::MainDeputyOtherThenBusterArtsQuick,
    )
}

fn dual_np_rule(same_color: bool, color_set_baq: bool) -> GrandCardRule {
    GrandCardRule {
        slots: [
            slot(RuleOwner::MainGrand, RuleKind::Np, RuleColor::Any),
            slot(RuleOwner::DeputyGrand, RuleKind::Np, RuleColor::Any),
            filler_slot(),
        ],
        same_color,
        color_set_baq,
        include: Vec::new(),
        exclude: Vec::new(),
        target_role: Some(GrandRole::Main),
    }
}

fn main_brave_rule(same_color: bool, color_set_baq: bool) -> GrandCardRule {
    GrandCardRule {
        slots: [
            slot(RuleOwner::MainGrand, RuleKind::Np, RuleColor::Any),
            slot(RuleOwner::MainGrand, RuleKind::Command, RuleColor::Any),
            slot(RuleOwner::MainGrand, RuleKind::Command, RuleColor::Any),
        ],
        same_color,
        color_set_baq,
        include: Vec::new(),
        exclude: Vec::new(),
        target_role: Some(GrandRole::Main),
    }
}

fn single_np_rule(
    owner: RuleOwner,
    role: GrandRole,
    same_color: bool,
    color_set_baq: bool,
) -> GrandCardRule {
    GrandCardRule {
        slots: [
            slot(owner, RuleKind::Np, RuleColor::Any),
            filler_slot(),
            filler_slot(),
        ],
        same_color,
        color_set_baq,
        include: Vec::new(),
        exclude: Vec::new(),
        target_role: Some(role),
    }
}

fn command_cards_rule(same_color: bool, color_set_baq: bool) -> GrandCardRule {
    GrandCardRule {
        slots: [filler_slot(), filler_slot(), filler_slot()],
        same_color,
        color_set_baq,
        include: Vec::new(),
        exclude: Vec::new(),
        target_role: None,
    }
}

pub(super) fn default_built_in_rules() -> Vec<GrandCardRule> {
    vec![
        dual_np_rule(true, false),
        dual_np_rule(false, true),
        dual_np_rule(false, false),
        main_brave_rule(true, false),
        main_brave_rule(false, true),
        main_brave_rule(false, false),
        single_np_rule(RuleOwner::MainGrand, GrandRole::Main, true, false),
        single_np_rule(RuleOwner::MainGrand, GrandRole::Main, false, true),
        single_np_rule(RuleOwner::MainGrand, GrandRole::Main, false, false),
        single_np_rule(RuleOwner::DeputyGrand, GrandRole::Deputy, true, false),
        single_np_rule(RuleOwner::DeputyGrand, GrandRole::Deputy, false, true),
        single_np_rule(RuleOwner::DeputyGrand, GrandRole::Deputy, false, false),
        command_cards_rule(true, false),
        command_cards_rule(false, true),
        command_cards_rule(false, false),
    ]
}
