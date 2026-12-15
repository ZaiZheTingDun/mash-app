use super::*;

struct Replay {
    events: Vec<&'static str>,
    case: &'static str,
}

impl SkillIo for Replay {
    fn press(
        &mut self,
        _: &OrdinarySkill<'_>,
        retry: Option<&SkillPress>,
    ) -> AutomationResult<Option<SkillPress>> {
        if retry.is_some() {
            self.events.push("retry");
        }
        self.events.push("skill");
        Ok((self.case != "cancel").then_some(SkillPress::Servant(None)))
    }
    fn confirm(
        &mut self,
        _: &OrdinarySkill<'_>,
        expected: SkillPostTapExpectation,
        _: &SkillPress,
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
            "option_target" | "option_stuck" => Some(SkillPostTapOutcome::Observed(expected)),
            "cancel_confirm" | "frozen" => None,
            "unconfirmed" => Some(SkillPostTapOutcome::Unchanged),
            "lost" if !self.events.contains(&"retry") => Some(SkillPostTapOutcome::Unchanged),
            "lost" => Some(SkillPostTapOutcome::Observed(expected)),
            "plain" | "direct_target" | "option" => Some(SkillPostTapOutcome::Observed(expected)),
            _ => Some(SkillPostTapOutcome::Confirmed),
        })
    }
    fn choose(
        &mut self,
        _: &crate::SkillSelection,
        _: bool,
    ) -> AutomationResult<Option<SkillPostTapExpectation>> {
        self.events.push("option");
        if self.case == "option_target" {
            return Ok(Some(SkillPostTapExpectation::TargetPicker));
        }
        if self.case == "option_stuck" {
            return Ok(None);
        }
        Ok(Some(SkillPostTapExpectation::SelectionDialog(
            SelectionDialogKind::AddInfo,
        )))
    }
    fn wait_target(&mut self, clicked: Option<Point>) -> AutomationResult<bool> {
        if clicked.is_none() {
            self.events.push("visible");
            Ok(self.case != "cancel_target"
                && (self.case != "late" || self.events.contains(&"retry")))
        } else {
            self.events.push("hidden");
            Ok(self.case != "stuck")
        }
    }
    fn target(&mut self, _: Point) -> AutomationResult<bool> {
        self.events.push("target");
        Ok(true)
    }
    fn wait_activation(&mut self, _: &SkillPress) -> AutomationResult<bool> {
        self.events.push("activation");
        Ok(self.case != "no_activation")
    }
    fn finish(&mut self) -> AutomationResult<bool> {
        self.events.extend(["skip", "attack"]);
        Ok(self.case != "no_attack")
    }
    fn fail(&mut self, _: &str, _: &str) -> SkillResult {
        self.events.push("fail");
        SkillResult::Failed
    }
}

fn replay(actor: SkillActor, case: &'static str, verify: bool, ok: bool, expected: &str) {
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
        actor,
        label: "技能",
        button: Point::new(0.1, 0.2),
        target: matches!(
            case,
            "cancel_target"
                | "late"
                | "stuck"
                | "option"
                | "direct_target"
                | "option_target"
                | "option_stuck"
        )
        .then_some(Point::new(0.5, 0.3)),
        selection: case.starts_with("option").then_some(&selection),
    };
    let result = if !ok {
        SkillResult::Failed
    } else if case == "used" {
        SkillResult::AlreadyUsed
    } else {
        SkillResult::Applied
    };
    assert_eq!(skill.play(&mut io, verify).unwrap(), result, "{case}");
    assert_eq!(io.events.join(" "), expected, "{case}");
}

#[test]
fn ordinary_skills_only_retry_before_confirming_a_target() {
    // A generic unchanged HUD never authorizes reopening the master panel.
    for case in ["lost", "unconfirmed"] {
        replay(SkillActor::Master, case, true, false, "skill confirm fail");
    }
    replay(
        SkillActor::Servant,
        "lost",
        true,
        true,
        "skill confirm retry skill confirm skip attack",
    );
    replay(
        SkillActor::Servant,
        "unconfirmed",
        true,
        false,
        "skill confirm retry skill confirm fail",
    );
    for actor in [SkillActor::Servant, SkillActor::Master] {
        for (case, verify, ok, steps) in [
            ("cancel_confirm", false, false, "skill confirm fail"),
            ("cancel_confirm", true, false, "skill confirm fail"),
            ("frozen", true, false, "skill confirm fail"),
            ("cancel_target", false, false, "skill confirm visible fail"),
            ("cancel_target", true, false, "skill confirm visible fail"),
            ("plain", false, true, "skill confirm skip attack"),
            ("plain", true, true, "skill confirm skip attack"),
            (
                "direct_target",
                true,
                true,
                "skill confirm target hidden skip attack",
            ),
            ("dialog", true, true, "skill confirm activation skip attack"),
            ("late", false, false, "skill confirm visible fail"),
            ("late", true, false, "skill confirm visible fail"),
            ("unconfirmed", false, false, "skill confirm fail"),
            ("no_activation", false, true, "skill confirm skip attack"),
            (
                "no_activation",
                true,
                false,
                "skill confirm activation fail",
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
}

#[test]
fn servant_option_precedes_target_and_skip_waits_for_closure() {
    replay(
        SkillActor::Servant,
        "option_stuck",
        true,
        false,
        "skill confirm option fail",
    );
    replay(
        SkillActor::Servant,
        "option_target",
        true,
        true,
        "skill confirm option target hidden skip attack",
    );
    for verify in [false, true] {
        replay(
            SkillActor::Servant,
            "option",
            verify,
            true,
            "skill confirm option visible target hidden skip attack",
        );
    }
}
