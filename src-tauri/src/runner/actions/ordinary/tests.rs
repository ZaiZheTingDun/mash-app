use super::*;
use crate::screen::MasterSkillFrame;
use master::tests::hud;

struct Replay {
    events: Vec<&'static str>,
    case: &'static str,
    start: Instant,
    ms: u64,
    taps: Vec<Point>,
}

impl Replay {
    fn new(case: &'static str) -> Self {
        Self {
            events: vec![],
            case,
            start: Instant::now(),
            ms: 0,
            taps: vec![],
        }
    }
    fn tried(&self) -> bool {
        self.events.contains(&"skill")
    }
    fn retried(&self) -> bool {
        self.events.contains(&"retry")
    }
}

impl PanelIo for Replay {
    fn now(&self) -> Instant {
        self.start + Duration::from_millis(self.ms)
    }
    fn cancelled(&self) -> bool {
        (self.case == "stopped" && self.events.contains(&"confirm"))
            || (self.case == "stop_picker" && self.events.contains(&"visible"))
            || (self.case == "stop_swap" && self.events.contains(&"wait_order"))
    }
    fn wait(&mut self, delay: Duration) {
        self.ms += delay.as_millis() as u64;
    }
    fn read_panel(&mut self) -> AutomationResult<Option<MasterSkillFrame>> {
        let toggles = self.events.iter().filter(|e| **e == "toggle").count();
        let open = match self.case {
            "closed" => !self.tried() || toggles > 0,
            "initially_closed" => toggles > 0,
            "lost_switch" | "lost_both" => toggles > 1,
            "never_opens" => false,
            "no_frames" => return Ok(None),
            _ => true,
        };
        let mut f = hud(self.ms, open);
        if self.tried() {
            match self.case {
                "late_target" if self.ms >= 2700 => f.target = Some(true),
                "late_activation" => f.menu = Some(false),
                "late_dialog" => f.dialog.as_mut().unwrap().found = true,
                "late_swap" => f.order_change = Some(true),
                _ => {}
            }
        }
        Ok(Some(f))
    }
    fn toggle(&mut self) {
        self.events.push("toggle");
        self.taps.push(EQUIPMENT_BUTTON);
    }
}

impl SkillIo for Replay {
    fn press(&mut self, skill: &OrdinarySkill<'_>, retry: bool) -> bool {
        if retry {
            self.events.push("retry");
        }
        self.events.push("skill");
        self.taps.push(skill.button);
        self.case != "cancel"
    }
    fn confirm(
        &mut self,
        _: &OrdinarySkill<'_>,
        expected: SkillPostTapExpectation,
    ) -> AutomationResult<Option<SkillPostTapOutcome>> {
        let first = !self.events.contains(&"confirm");
        self.events.push("confirm");
        if self.case == "option" {
            assert!(matches!(
                expected,
                SkillPostTapExpectation::SelectionDialog(_)
            ));
        }
        self.ms += 2500;
        Ok(match self.case {
            "used" => Some(SkillPostTapOutcome::AlreadyUsed),
            "unconfirmed" | "cancel_confirm" | "stopped" | "lost_both" => None,
            "closed" | "open" | "late_target" | "late_swap" | "late_dialog" | "late_activation"
                if first =>
            {
                None
            }
            "plain" | "closed" | "open" | "initially_closed" => {
                Some(SkillPostTapOutcome::ProceedWithoutDialog)
            }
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
            Ok(self.case != "cancel_target" && (self.case != "late" || self.retried()))
        } else {
            self.events.push("hidden");
            Ok(self.case != "stuck")
        }
    }
    fn target(&mut self, point: Point) -> bool {
        self.events.push("target");
        self.taps.push(point);
        true
    }
    fn wait_activation(&mut self) -> AutomationResult<bool> {
        self.events.push("activation");
        Ok(self.case != "no_activation")
    }
    fn wait_order_change(&mut self) -> AutomationResult<bool> {
        self.events.push("wait_order");
        Ok(self.case != "slow_swap" || self.retried())
    }
    fn order_change(&mut self, _: &crate::OrderChangeSelection) -> AutomationResult<bool> {
        self.events.push("swap");
        Ok(self.case != "stuck_swap")
    }
    fn finish(&mut self) -> AutomationResult<bool> {
        self.events.extend(["skip", "attack"]);
        Ok(self.case != "no_attack")
    }
    fn fail(&mut self, _: &str, _: &str) -> SkillExecution {
        self.events.push("fail");
        SkillExecution::Failed
    }
}

fn replay(actor: SkillActor<'_>, case: &'static str, verify: bool, ok: bool, expected: &str) {
    let selection = crate::SkillSelection {
        selection_type: "SelectAddInfo".into(),
        index: 0,
        option_count: Some(2),
        label: None,
    };
    let mut io = Replay::new(case);
    let skill = OrdinarySkill {
        actor,
        button: EQUIPMENT_SKILLS[1],
        label: "技能",
        target: matches!(
            case,
            "stop_picker"
                | "cancel_target"
                | "late"
                | "stuck"
                | "option"
                | "closed"
                | "open"
                | "late_target"
        )
        .then_some(SKILL_TARGETS[1]),
        selection: (case == "option").then_some(&selection),
    };
    let outcome = if case == "used" {
        SkillExecution::AlreadyUsed
    } else if ok {
        SkillExecution::Applied
    } else {
        SkillExecution::Failed
    };
    assert_eq!(skill.play(&mut io, verify).unwrap(), outcome, "{case}");
    assert_eq!(io.events.join(" "), expected, "{case}");
    if matches!(case, "closed" | "open") {
        let mut points = vec![skill.button];
        if case == "closed" {
            points.push(EQUIPMENT_BUTTON);
        }
        points.extend([skill.button, SKILL_TARGETS[1]]);
        assert_eq!(
            io.taps.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>(),
            points.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>()
        );
    }
}

#[test]
fn servant_skills_only_retry_before_confirming_a_target() {
    let actor = SkillActor::Servant;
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
fn retry_reopens_the_closed_panel_after_no_skill_response() {
    for verify in [false, true] {
        for (case, expected) in [
            (
                "open",
                "skill confirm retry skill confirm visible target hidden skip attack",
            ),
            (
                "closed",
                "skill confirm toggle retry skill confirm visible target hidden skip attack",
            ),
            ("initially_closed", "toggle skill confirm skip attack"),
            (
                "late",
                "skill confirm visible retry skill confirm visible target hidden skip attack",
            ),
            (
                "late_target",
                "skill confirm visible target hidden skip attack",
            ),
            ("late_activation", "skill confirm skip attack"),
            ("plain", "skill confirm skip attack"),
            ("used", "skill confirm"),
        ] {
            replay(SkillActor::Master, case, verify, true, expected);
        }
        for (case, expected) in [
            (
                "cancel_target",
                "skill confirm visible retry skill confirm visible fail",
            ),
            ("stuck", "skill confirm visible target hidden fail"),
            ("unconfirmed", "skill confirm retry skill confirm fail"),
            ("stopped", "skill confirm"),
            ("stop_picker", "skill confirm visible"),
            ("never_opens", "toggle toggle fail"),
            ("lost_both", "toggle toggle retry skill confirm fail"),
            ("no_frames", "fail"),
        ] {
            replay(SkillActor::Master, case, verify, false, expected);
        }
    }
}

#[test]
fn confirmation_and_animation_use_the_common_finish_path() {
    for (case, verify, ok, expected) in [
        (
            "lost_switch",
            false,
            true,
            "toggle toggle retry skill confirm skip attack",
        ),
        (
            "lost_switch",
            true,
            true,
            "toggle toggle retry skill confirm activation skip attack",
        ),
        (
            "late_dialog",
            false,
            true,
            "skill confirm confirm skip attack",
        ),
        (
            "no_activation",
            true,
            false,
            "skill confirm activation retry skill confirm activation fail",
        ),
        ("no_activation", false, true, "skill confirm skip attack"),
        (
            "no_attack",
            true,
            false,
            "skill confirm activation skip attack fail",
        ),
        ("no_attack", false, false, "skill confirm skip attack fail"),
    ] {
        replay(SkillActor::Master, case, verify, ok, expected);
    }
}

#[test]
fn order_change_retries_only_before_slot_selection() {
    let change: crate::OrderChangeSelection =
        serde_json::from_str(r#"{"front":"servant_1","back":"servant_4"}"#).unwrap();
    for verify in [true, false] {
        for (case, ok, expected) in [
            (
                "slow_swap",
                true,
                "skill confirm wait_order retry skill confirm wait_order swap",
            ),
            ("late_swap", true, "skill confirm wait_order swap"),
            ("stuck_swap", false, "skill confirm wait_order swap fail"),
            ("stop_swap", false, "skill confirm wait_order"),
            ("used", true, "skill confirm"),
        ] {
            replay(SkillActor::OrderChange(&change), case, verify, ok, expected);
        }
    }
}

#[test]
fn servant_option_precedes_target_and_skip_waits_for_closure() {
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
