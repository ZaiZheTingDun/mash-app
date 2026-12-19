use super::*;

struct Replay {
    events: Vec<&'static str>,
    case: &'static str,
}

impl SkillIo for Replay {
    fn press(&mut self, _: Point, retry: bool) -> bool {
        if retry {
            self.events.push("retry");
        }
        self.events.push("skill");
        self.case != "cancel"
    }
    fn confirm(
        &mut self,
        _: &str,
        expected: SkillPostTapExpectation,
    ) -> AutomationResult<Option<SkillPostTapOutcome>> {
        self.events.push("confirm");
        if self.case == "option" {
            assert!(matches!(
                expected,
                SkillPostTapExpectation::SelectionDialog(_)
            ));
        }
        Ok(match self.case {
            "used" => Some(SkillPostTapOutcome::AlreadyUsed),
            "unconfirmed" | "cancel_confirm" => None,
            "plain" => Some(SkillPostTapOutcome::ProceedWithoutDialog),
            _ => Some(SkillPostTapOutcome::Confirmed),
        })
    }
    fn choose(&mut self, _: &crate::SkillSelection, _: &str) -> bool {
        self.events.push("option");
        true
    }
    fn wait_target(&mut self, visible: bool) -> AutomationResult<bool> {
        if visible {
            self.events.push("visible");
            Ok(self.case != "cancel_target"
                && (self.case != "late" || self.events.contains(&"retry")))
        } else {
            self.events.push("hidden");
            Ok(self.case != "stuck")
        }
    }
    fn target(&mut self, _: Point) -> bool {
        self.events.push("target");
        true
    }
    fn wait_activation(&mut self) -> AutomationResult<bool> {
        self.events.push("activation");
        Ok(self.case != "no_activation")
    }
    fn finish(&mut self, _: bool) -> AutomationResult<bool> {
        self.events.extend(["skip", "attack"]);
        Ok(self.case != "no_attack")
    }
    fn fail(&mut self, _: &str, _: &str) -> bool {
        self.events.push("fail");
        false
    }
}

fn replay(start: SkillStart, case: &'static str, verify: bool, ok: bool, expected: &str) {
    let selection = crate::SkillSelection {
        selection_type: "SelectAddInfo".into(),
        index: 0,
        option_count: Some(2),
        label: None,
    };
    let mut io = Replay {
        events: vec![],
        case,
    };
    let skill = OrdinarySkill {
        start,
        label: "技能",
        target: matches!(case, "cancel_target" | "late" | "stuck" | "option")
            .then_some(Point::new(0.5, 0.3)),
        selection: (case == "option").then_some(&selection),
    };
    assert_eq!(skill.play(&mut io, verify).unwrap(), ok, "{case}");
    assert_eq!(io.events.join(" "), expected, "{case}");
}

#[test]
fn servant_skills_only_retry_before_confirming_a_target() {
    let actor = SkillStart::Servant(Point::new(0.1, 0.2));
    for (case, verify, ok, steps) in [
        ("cancel_confirm", false, false, "skill confirm fail"),
        (
            "cancel_confirm",
            true,
            false,
            "skill confirm retry skill confirm fail",
        ),
        ("cancel_target", false, false, "skill confirm visible fail"),
        (
            "cancel_target",
            true,
            false,
            "skill confirm visible retry skill confirm visible fail",
        ),
        ("plain", false, true, "skill confirm skip attack"),
        ("plain", true, true, "skill confirm activation skip attack"),
        ("late", false, false, "skill confirm visible fail"),
        (
            "late",
            true,
            true,
            "skill confirm visible retry skill confirm visible target hidden skip attack",
        ),
        ("unconfirmed", false, false, "skill confirm fail"),
        (
            "unconfirmed",
            true,
            false,
            "skill confirm retry skill confirm fail",
        ),
        ("no_activation", false, true, "skill confirm skip attack"),
        (
            "no_activation",
            true,
            false,
            "skill confirm activation retry skill confirm activation fail",
        ),
        ("no_attack", false, false, "skill confirm skip attack fail"),
        (
            "no_attack",
            true,
            false,
            "skill confirm activation skip attack fail",
        ),
    ] {
        replay(actor, case, verify, ok, steps);
    }
    for verify in [false, true] {
        replay(actor, "used", verify, true, "skill confirm");
        replay(
            actor,
            "stuck",
            verify,
            false,
            "skill confirm visible target hidden fail",
        );
        replay(actor, "cancel", verify, false, "skill fail");
    }
}

#[test]
fn master_skips_observed_activation_and_never_replays_after_a_dialog_or_target() {
    use SkillPostTapOutcome::*;
    for verify in [false, true] {
        replay(
            SkillStart::Master(ProceedWithoutDialog),
            "plain",
            verify,
            true,
            "skip attack",
        );
        replay(
            SkillStart::Master(Confirmed),
            "cancel_target",
            verify,
            false,
            "visible fail",
        );
        replay(
            SkillStart::Master(ProceedWithoutDialog),
            "stuck",
            verify,
            false,
            "visible target hidden fail",
        );
    }
    replay(
        SkillStart::Master(Confirmed),
        "no_activation",
        true,
        false,
        "activation fail",
    );
}

#[test]
fn servant_option_precedes_target_and_skip_waits_for_closure() {
    for verify in [false, true] {
        replay(
            SkillStart::Servant(Point::new(0.1, 0.2)),
            "option",
            verify,
            true,
            "skill confirm option visible target hidden skip attack",
        );
    }
}
