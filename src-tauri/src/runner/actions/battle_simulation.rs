//! Drive production turn execution with a virtual screen and clock. Each
//! accepted tap schedules changes relative to that tap. No change simulates
//! input accepted by the touch backend but missed by the game.

use super::*;
use crate::screen::{CvError, SkillCursor, SkillFrame};
use serde_json::{json, Value};
use std::collections::VecDeque;

type Change = (u64, &'static str);
type Step = (Point, Vec<Change>);

pub(in crate::runner) fn frames() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../sidecar/cv-code/tests/test_data/battle_simulation.json"
        )))
        .unwrap()
    })
}

struct Game {
    origin: Instant,
    ms: u64,
    stream: &'static str,
    spells: SpellProgress,
    applied: Vec<(usize, Action)>,
    screen: &'static str,
    changes: VecDeque<Change>,
    steps: VecDeque<Step>,
    taps: Vec<(u64, Point)>,
    verify: bool,
    cancel_at: Option<u64>,
    cursor: Option<SkillCursor>,
    frozen_until: u64,
    errors: usize,
    mark_error: Option<CvError>,
    failure: Option<String>,
    fail_tap: Option<usize>,
    reads: usize,
    requested_picker: bool,
    last_frame: Option<u64>,
    marked_at: Option<u64>,
    messages: std::cell::RefCell<Vec<String>>,
}

impl Game {
    fn new(verify: bool, steps: impl IntoIterator<Item = Step>) -> Self {
        Self {
            origin: Instant::now(),
            ms: 0,
            stream: "sim",
            spells: Default::default(),
            applied: vec![],
            screen: "menu",
            changes: VecDeque::new(),
            steps: steps.into_iter().collect(),
            taps: vec![],
            verify,
            cancel_at: None,
            cursor: None,
            frozen_until: 0,
            errors: 0,
            mark_error: None,
            failure: None,
            fail_tap: None,
            reads: 0,
            requested_picker: false,
            last_frame: None,
            marked_at: None,
            messages: Default::default(),
        }
    }

    fn advance(&mut self, ms: u64) {
        self.ms += ms;
        assert!(self.ms <= 60_000, "runaway wait on {}", self.screen);
        while self.changes.front().is_some_and(|(at, _)| *at <= self.ms) {
            self.screen = self.changes.pop_front().unwrap().1;
        }
    }

    fn run(&mut self, actions: Value) -> bool {
        let turn = serde_json::from_value(json!({"id":"t1","preparationActions":actions})).unwrap();
        SkillExecutor { io: self }
            .execute_turn_skills(&turn)
            .unwrap()
    }

    fn completes(&mut self, actions: Value) {
        assert!(
            self.run(actions),
            "at {}ms on {}: {:?}, taps={:?}",
            self.ms,
            self.screen,
            self.failure,
            self.taps
        );
        assert!(self.failure.is_none(), "{:?}", self.failure);
        assert!(self.steps.is_empty(), "missing taps: {:?}", self.steps);
        assert_eq!(self.screen, "menu", "returned before HUD recovery");
    }

    fn snapshot(&self, req: &Value) -> SkillFrame {
        // Animation and transient slot/button cues are synthetic. The
        // remaining cues are checked against real images by pytest.
        let key = match self.screen {
            "animation" | "cooldown" | "sealed" | "other_icon" | "reset" => "menu",
            "target_missing_title" => "target",
            "choice_disabled" | "choice_title_glitch" => "choice",
            "spell_menu" | "spell_blocked" | "spell_restore" | "spell_disabled" => "spell_confirm",
            "master_sliding" | "master_title_glitch" => "master",
            "swap_unknown" => "swap_both",
            "swap_empty" => "swap_front",
            "swap_waiting_back" | "swap_dim" => "swap_both",
            key => key,
        };
        let case = &frames()["frames"][key];
        let mut frame: SkillFrame = serde_json::from_value(case["result"].clone())
            .unwrap_or_else(|e| panic!("invalid frame {key}: {e}"));
        if self.screen == "animation" {
            frame
                .elements
                .values_mut()
                .for_each(|visible| *visible = false);
        }
        if self.screen == "target_missing_title" {
            frame.elements.remove(TARGET_PICKER_TITLE_ELEMENT);
        }
        if matches!(self.screen, "choice_title_glitch" | "master_title_glitch") {
            frame
                .elements
                .insert(TARGET_PICKER_TITLE_ELEMENT.into(), true);
        }
        // A probe never provides extra information that the caller did not
        // request. This catches missing title/close checks in the real query.
        frame.elements.retain(|name, _| {
            req["elements"]
                .as_array()
                .is_some_and(|list| list.iter().any(|e| e == name))
        });
        if req["enemyTarget"] == true {
            let enemy = ENEMY_TARGETS[1];
            let switched = self
                .taps
                .iter()
                .any(|(_, p)| (p.x, p.y) == (enemy.x, enemy.y));
            frame.enemy_target = Some(crate::screen::EnemyTargetProbe {
                layout: Some(3),
                visible: [true, true, true, false, false, false],
                selected: Some(if switched { 2 } else { 1 }),
                wave: Some(1),
            });
        }
        if req["commandSpell"] == true {
            use crate::screen::SpellDialog::*;
            let state = match self.screen {
                "spell_menu" | "spell_blocked" => Menu,
                "spell_confirm" | "spell_disabled" => NpRelease,
                "spell_restore" => Restore,
                "spell_target" => Target,
                _ => Unknown,
            };
            frame.command_spell = Some(crate::screen::CommandSpellProbe {
                state,
                enabled: Some(self.screen != "spell_disabled"),
                menu_enabled: [Some(self.screen != "spell_blocked"); 2],
            });
        }
        if req["excludeSpellTarget"] == true
            && frame.elements.get(TARGET_PICKER_TITLE_ELEMENT) == Some(&true)
        {
            frame.spell_target = Some(self.screen == "spell_target");
        }
        if req["dialog"].is_null() {
            frame.dialog = None;
        } else {
            assert_eq!(req["dialog"], frames()["common"]["dialog"]);
        }
        if req["masterPanel"] != true || self.screen == "master_sliding" {
            frame.master_panel = None;
        }
        if req["selection"].is_null() {
            frame.selection = None;
            frame.selection_sample = None;
        } else if frame.selection.is_some() {
            for field in ["templateKey", "region"] {
                assert_eq!(req["selection"][field], case["probe"]["selection"][field]);
            }
            if !req["selection"]["option"].is_null() && frame.selection == Some(true) {
                frame.selection_enabled = match self.screen {
                    "choice_disabled" => Some(false),
                    "choice" | "choice_title_glitch" | "skill_add_info_settled" => Some(true),
                    _ => None,
                };
            }
        }
        if !req["skillIcon"].is_null() && key == "menu" {
            frame.skill_icon = Some(crate::screen::SkillIconProbe {
                state: match self.screen {
                    "cooldown" | "other_icon" => SkillIconState::Cooldown,
                    "menu" | "reset" => SkillIconState::Ready,
                    _ => SkillIconState::Unknown,
                },
                sample: [if self.screen == "other_icon" {
                    170
                } else {
                    100
                }; 32],
            });
        }
        if req["slot"].is_null() {
            frame.slot = None;
        } else {
            // The real front-only capture contains no back SELECT marker.
            // Synthesize the opposite probe on this same layout.
            if matches!(self.screen, "swap_front" | "swap_35_front") && !req["frontSlot"].is_null()
            {
                assert_eq!(req["frontSlot"], case["probe"]["slot"]);
                let slot = frame.slot.as_mut().unwrap();
                slot.selected = false;
                slot.front_selected = Some(true);
                slot.confirm_enabled = Some(false);
                return frame;
            }
            if self.screen == "swap_both" && req["frontSlot"].is_null() {
                assert_eq!(req["slot"], case["probe"]["frontSlot"]);
                return frame;
            }
            if self.screen == "swap_unknown" {
                frame.slot.as_mut().unwrap().confirm_enabled = None;
            }
            for field in ["slot", "frontSlot"] {
                assert_eq!(req[field], case["probe"][field], "{field} on {key}");
            }
            if self.screen == "swap_dim" {
                frame.slot.as_mut().unwrap().confirm_enabled = Some(false);
            }
            if matches!(self.screen, "swap_empty" | "swap_waiting_back") {
                let slot = frame.slot.as_mut().unwrap();
                slot.selected = false;
                slot.bright_count = 0;
                slot.sample_lumas = vec![40.];
                slot.confirm_enabled = slot.confirm_enabled.map(|_| false);
            }
        }
        frame
    }
}

impl SkillDevice for Game {
    fn now(&self) -> Instant {
        self.origin + Duration::from_millis(self.ms)
    }

    fn sleep(&mut self, delay: Duration) {
        self.advance(delay.as_millis() as u64);
    }

    fn is_cancelled(&self) -> bool {
        self.cancel_at.is_some_and(|at| self.ms >= at)
    }

    fn verify(&self) -> bool {
        self.verify
    }
    fn record_lineup_action(&mut self, index: usize, action: &Action) {
        self.applied.push((index, action.clone()));
    }

    fn spells(&mut self) -> &mut SpellProgress {
        &mut self.spells
    }
    fn cursor(&mut self) -> &mut Option<SkillCursor> {
        &mut self.cursor
    }

    fn probe(&mut self, req: Value) -> Result<SkillFrame, CvError> {
        self.reads += 1;
        self.requested_picker |= req["excludeSpellTarget"] == true
            || req["commandSpell"] == true
            || req["elements"]
                .as_array()
                .is_some_and(|elements| elements.iter().any(|e| e == TARGET_PICKER_TITLE_ELEMENT));
        assert!(self.reads < 500, "polling without progress");
        // New frame every 10 ms. Repeated reads must observe the same
        // cursor until time advances, including the last frame before a tap.
        let stream = self.stream;
        let cursor = |ms| SkillCursor {
            stream_id: stream.into(),
            decoded_at_ms: (ms > 0).then_some(ms),
            frame_id: ms / 10 + 1,
        };
        if req["cursorOnly"] == true || (req.get("after").is_none() && !req["skillIcon"].is_null())
        {
            self.marked_at = Some(self.ms);
            if let Some(error) = self.mark_error.take() {
                self.last_frame = None;
                return Err(error);
            }
            self.last_frame = Some(cursor(self.ms).frame_id);
            return Ok(SkillFrame {
                frame: Some(cursor(self.ms)),
                ..self.snapshot(&req)
            });
        }
        if let Some(after) = req.get("after") {
            assert_eq!(after["frameId"].as_u64(), self.last_frame);
            if self.last_frame.is_some() {
                assert_eq!(after["streamId"], self.cursor.as_ref().unwrap().stream_id);
            }
            if self.ms < self.frozen_until || self.screen == "frozen" {
                self.advance(100);
                return Ok(SkillFrame::default());
            }
            if after["frameId"].as_u64() == Some(cursor(self.ms).frame_id) {
                self.advance(10);
            }
        }
        if self.errors > 0 {
            self.errors -= 1;
            return Err(CvError::Other("temporary read failure".into()));
        }
        let mut frame = self.snapshot(&req);
        if req.get("after").is_some() {
            self.last_frame = Some(cursor(self.ms).frame_id);
        }
        frame.frame = Some(cursor(self.ms));
        Ok(frame)
    }

    fn try_tap(&mut self, point: Point) -> Result<(), String> {
        assert!(!self.is_cancelled(), "input after cancellation: {point:?}");
        let marked = self.marked_at.take();
        if (point.x, point.y) != (SKIP.x, SKIP.y) {
            if marked.is_none() {
                // Servant retries and enemy taps reuse the validated frame.
                assert!(SERVANT_SKILLS
                    .iter()
                    .flatten()
                    .chain(ENEMY_TARGETS.iter())
                    .any(|p| (p.x, p.y) == (point.x, point.y)));
                assert_eq!(self.last_frame, Some(self.ms / 10 + 1));
            } else {
                assert_eq!(marked, Some(self.ms), "tap without pre-input cursor");
            }
            assert_eq!(self.cursor.as_ref().map(|c| c.frame_id), self.last_frame);
        }
        self.taps.push((self.ms, point));
        let (expected, changes) = self
            .steps
            .pop_front()
            .unwrap_or_else(|| panic!("unexpected tap on {}: {:?}", self.screen, self.taps));
        assert_eq!(
            (point.x, point.y),
            (expected.x, expected.y),
            "wrong tap on {}: {:?}",
            self.screen,
            self.taps
        );
        if self.fail_tap == Some(self.taps.len()) {
            return Err("touch transport error".into());
        }
        if !changes.is_empty() {
            assert!(
                self.changes.is_empty(),
                "input before transition: {:?}",
                self.changes
            );
            self.changes.extend(
                changes
                    .into_iter()
                    .map(|(delay, screen)| (self.ms + delay, screen)),
            );
            self.advance(0);
        }
        Ok(())
    }

    fn failed(&mut self, message: &str) {
        self.failure = Some(message.into());
    }
    fn log(&self, _: &str, _: LogLevel, message: &str) {
        self.messages.borrow_mut().push(message.to_owned());
    }
    fn emit_action(&self, _: &str, _: ActionLogMeta) {}
    fn emit_skill_tap_debug(&self, _: &str, _: Point) {}
}

const SKILL: Point = SERVANT_SKILLS[0][0];
const TARGET: Point = SKILL_TARGETS[1];
const SKIP: Point = SKIP_ANIMATION_BUTTON;

fn servant(target: bool) -> Value {
    json!({"id":"s1", "type":"servant", "servant":"servant_1", "skill":"skill_1",
           "target":target.then_some("servant_2")})
}

fn animation() -> Vec<Change> {
    vec![(0, "animation"), (500, "menu")]
}

#[test]
fn single_hidden_menu_observation_is_enough_even_with_verification() {
    // The first two polls are at 10 and 310 ms. By the next fresh frame
    // (320 ms) the HUD is back. A second wait for disappearance must fail.
    let mut game = Game::new(
        true,
        [
            (SKILL, vec![(300, "animation"), (320, "menu")]),
            (SKIP, vec![]),
        ],
    );
    game.completes(json!([servant(false)]));
}

#[test]
fn confirmed_activation_and_already_used_both_release_the_next_skill() {
    let second = json!({"type":"servant", "id":"s2","servant":"servant_1","skill":"skill_2"});
    for verify in [false, true] {
        let mut game = Game::new(
            verify,
            [
                (SKILL, vec![(0, "used")]),
                (SKIP, vec![(100, "menu")]),
                (SERVANT_SKILLS[0][1], vec![(100, "confirm")]),
                (SKILL_USE_CONFIRM_POINT, animation()),
                (SKIP, vec![]),
            ],
        );
        game.completes(json!([servant(false), second]));
    }
}

fn delayed_target(delay: u64, verify: bool, screen: &'static str) {
    let mut game = Game::new(
        verify,
        [
            (SKILL, vec![(delay, screen)]),
            (TARGET, animation()),
            (SKIP, vec![]),
        ],
    );
    game.completes(json!([servant(true)]));
    assert!(game.taps[1].0 >= delay);
}

#[test]
fn all_servers_wait_for_target_then_resume_after_animation() {
    for screen in ["target", "tw_target", "jp_target"] {
        for verify in [true, false] {
            delayed_target(1800, verify, screen);
        }
    }
}

#[test]
fn late_target_keeps_the_original_observation_budget() {
    delayed_target(2300, false, "target");
}

#[test]
fn late_target_does_not_repeat_the_skill() {
    delayed_target(2300, true, "target");
}

#[test]
fn an_unreadable_picker_never_authorizes_a_target_or_replaying_the_skill() {
    for verify in [false, true] {
        let mut game = Game::new(
            verify,
            [
                (SKILL, vec![(100, "confirm")]),
                (SKILL_USE_CONFIRM_POINT, vec![(100, "target_missing_title")]),
            ],
        );
        assert!(!game.run(json!([servant(true)])));
        assert!(game.steps.is_empty());
        assert!(game.requested_picker);
        assert!(game
            .failure
            .as_deref()
            .unwrap()
            .contains("目标选择框出现超时"));
        assert!((15_000..17_000).contains(&game.ms));

        let mut recovered = Game::new(
            verify,
            [
                (SKILL, vec![(100, "target_missing_title"), (2700, "target")]),
                (TARGET, animation()),
                (SKIP, vec![]),
            ],
        );
        recovered.completes(json!([servant(true)]));
        assert!(recovered.taps[1].0 >= 2700);
    }
}

fn lost_confirmation(verify: bool) {
    let mut game = Game::new(
        verify,
        [
            (SKILL, vec![(300, "confirm")]),
            (SKILL_USE_CONFIRM_POINT, vec![]),
            (SKILL_USE_CONFIRM_POINT, animation()),
            (SKIP, vec![]),
        ],
    );
    game.completes(json!([servant(false)]));
}

#[test]
fn only_retry_the_missed_confirmation_when_verified() {
    lost_confirmation(true);
}

#[test]
fn missed_confirmation_with_default_settings_waits_without_retrying() {
    let mut game = Game::new(
        false,
        [
            (SKILL, vec![(300, "confirm")]),
            (SKILL_USE_CONFIRM_POINT, vec![]),
        ],
    );
    assert!(!game.run(json!([servant(false)])));
    assert_eq!(game.taps.len(), 2);
}

#[test]
fn missed_skill_and_missed_target_retry_only_the_current_step() {
    let mut game = Game::new(
        true,
        [
            (SKILL, vec![]),
            (SKILL, vec![(50, "target")]),
            (TARGET, vec![]),
            (TARGET, animation()),
            (SKIP, vec![]),
        ],
    );
    game.completes(json!([servant(true)]));
    assert!(game.taps[1].0 >= 2000);
    assert!(game.taps[3].0 >= game.taps[2].0 + 2000);
}

#[test]
fn frozen_stream_does_not_authorize_another_skill_tap() {
    let mut game = Game::new(true, [(SKILL, vec![])]);
    game.frozen_until = 30_000;
    assert!(!game.run(json!([servant(false)])));
    assert_eq!(game.taps.len(), 1);
    assert!(game.ms < game.frozen_until);
}

#[test]
fn frame_loss_and_recoverable_probe_errors_allow_progress() {
    let mut game = Game::new(
        true,
        [
            (SKILL, vec![(1200, "target")]),
            (TARGET, animation()),
            (SKIP, vec![]),
        ],
    );
    game.frozen_until = 350;
    game.errors = 2;
    game.completes(json!([servant(true)]));
    assert_eq!(game.errors, 0);
}

#[test]
fn cancellation_while_waiting_does_not_send_another_tap() {
    let mut game = Game::new(true, [(SKILL, vec![(600, "target")])]);
    game.cancel_at = Some(350);
    assert!(!game.run(json!([servant(true)])));
    assert_eq!(game.taps.len(), 1);
}

#[test]
fn seeded_missed_inputs_and_delays_resume_without_repeating_accepted_steps() {
    // A small deterministic generator keeps every CI run reproducible.
    for seed in 1..=64u32 {
        let mut state = seed.wrapping_mul(0x9E37_79B9);
        let mut draw = |bound: u64| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (u64::from(state) * bound) >> 32
        };
        let pause = draw(400);
        let errors = draw(3) as usize;
        let missed_skill = draw(2) == 1;
        let missed_target = draw(2) == 1;
        let mut steps = vec![];
        if missed_skill {
            steps.push((SKILL, vec![]));
        }
        steps.push((SKILL, vec![(draw(1800), "target")]));
        if missed_target {
            steps.push((TARGET, vec![]));
        }
        steps.push((
            TARGET,
            vec![(draw(1200), "animation"), (1500 + draw(4000), "menu")],
        ));
        steps.push((SKIP, vec![]));
        eprintln!("seed={seed}, stream_pause_ms={pause}, errors={errors}, steps={steps:?}");
        let mut game = Game::new(true, steps);
        game.frozen_until = pause;
        game.errors = errors;
        game.completes(json!([servant(true)]));
    }
}

mod command_spells;
mod dialogs;
mod master;
mod recording;

#[test]
fn feedback_records_timing_without_requiring_a_decode_timestamp() {
    let mut game = Game::new(true, [(SKILL, animation()), (SKIP, vec![])]);
    game.completes(json!([servant(false)]));
    let log = game.messages.borrow().join("\n");
    for expected in [
        "sent=",
        "returned=",
        "decoded_at_ms: None",
        "decodedAtMs=Some(",
        "step=ActivationStart observed=Complete",
    ] {
        assert!(log.contains(expected), "{log}");
    }
    assert!(game.taps[1].0 < 500);
}

#[test]
fn unexpected_picker_does_not_authorize_another_skill_or_hide_a_timeout() {
    let mut game = Game::new(true, [(SKILL, vec![(0, "choice")])]);
    assert!(!game.run(json!([servant(true)])));
    assert_eq!(game.taps.len(), 1);
    assert!(game.failure.as_deref().unwrap().contains("尚未确认"));
    assert!(game
        .messages
        .borrow()
        .iter()
        .any(|m| m.contains("retried=false")));
}

#[test]
fn two_matching_cooldown_frames_allow_next_action_after_missing_animation() {
    for verify in [false, true] {
        let mut game = Game::new(
            verify,
            [
                (SKILL, vec![(0, "cooldown"), (420, "menu")]),
                (SKIP, vec![]),
                (SERVANT_SKILLS[0][1], animation()),
                (SKIP, vec![]),
            ],
        );
        let mut second = servant(false);
        second["skill"] = json!("skill_2");
        game.completes(json!([servant(false), second]));
        assert!(game.taps[1].0 >= 300 && game.taps[1].0 < 420);
    }
}

#[test]
fn changed_or_unreadable_icon_neither_retries_nor_confirms() {
    for changes in [
        vec![(0, "other_icon")],
        vec![(0, "sealed")],
        vec![(0, "cooldown"), (150, "reset")],
    ] {
        let mut game = Game::new(true, [(SKILL, changes)]);
        assert!(!game.run(json!([servant(false)])));
        assert_eq!(game.taps.len(), 1);
    }
}

#[test]
fn disabled_option_never_authorizes_a_tap() {
    let mut game = Game::new(true, [(SERVANT_SKILLS[0][1], vec![(0, "choice_disabled")])]);
    assert!(!game.run(
        json!([{"id":"disabled","type":"servant","servant":"servant_1","skill":"skill_2",
        "skillSelection":{"type":"commandTypeSelfTreasureDevice","index":2,"optionCount":3}}])
    ));
    assert_eq!(game.taps.len(), 1);
}

/// Exercise the production preparation loop and return its actual spell
/// checkpoint to the hand replay. An interruption occurs after the decision.
pub(in crate::runner) fn prepare_interrupted_turn(battle: &mut BattleState) {
    let turn = json!([
        {"type":"enemyTarget","id":"e","target":"enemy_2"},
        servant(false),
        {"type":"commandSpell","id":"np","spell":"np_release","target":"servant_2"},
        {"type":"equipment","id":"swap","skill":"skill_3","orderChange":{"front":"servant_2","back":"servant_4"}}
    ]);
    let mut game = Game::new(
        true,
        [
            (ENEMY_TARGETS[1], vec![]),
            (SKILL, animation()),
            (SKIP, vec![]),
            (COMMAND_SPELL_BUTTON, vec![(0, "spell_menu")]),
            (COMMAND_SPELL_OPTIONS[0], vec![(0, "spell_confirm")]),
            (COMMAND_SPELL_CONFIRM, vec![(3500, "spell_target")]),
            (TARGET, animation()),
            (SKIP, vec![]),
            (EQUIPMENT_BUTTON, vec![(0, "master")]),
            (EQUIPMENT_SKILLS[2], vec![(0, "swap_empty")]),
            (ORDER_CHANGE_SLOTS[1], vec![(0, "swap_front")]),
            (ORDER_CHANGE_SLOTS[3], vec![(0, "swap_both")]),
            (ORDER_CHANGE_CONFIRM, animation()),
        ],
    );
    game.spells = std::mem::take(&mut battle.spells);
    game.cancel_at = Some(2100);
    assert!(!game.run(turn.clone()));
    assert_eq!(game.taps.len(), 6);
    game.stream = "second decoder";
    game.cancel_at = None;
    game.completes(turn);
    assert_eq!(game.taps.len(), 13);
    assert!(matches!(
        game.applied.as_slice(),
        [(1, Action::Servant { .. }), (3, Action::Equipment { .. })]
    ));
    battle.applied_actions.extend(game.applied);
    battle.spells = game.spells;
    battle.executed_turn_key = Some((battle.current_scene_index, battle.current_turn_index));
}

#[test]
fn required_template_failure_before_a_servant_tap_propagates_without_input() {
    for verify in [false, true] {
        let turn = serde_json::from_value(json!({
            "id": "t1", "preparationActions": [servant(false)]
        }))
        .unwrap();
        let mut game = Game::new(verify, []);
        game.mark_error = Some(CvError::TemplateLoad {
            message: "missing template".into(),
            key: Some(SKILL_USE_DIALOG_TEMPLATE.into()),
            path: None,
        });
        let result = SkillExecutor { io: &mut game }.execute_turn_skills(&turn);
        assert!(matches!(
            result,
            Err(crate::automation_error::AutomationError::Cv(CvError::TemplateLoad {key, ..}))
                if key.as_deref() == Some(SKILL_USE_DIALOG_TEMPLATE)
        ));
        assert_eq!(game.reads, 1);
        assert!(game.taps.is_empty());
    }
}

#[test]
fn transient_cursor_failure_allows_the_first_servant_tap() {
    let mut game = Game::new(true, [(SKILL, animation()), (SKIP, vec![])]);
    game.mark_error = Some(CvError::Other("temporary read failure".into()));
    game.completes(json!([servant(false)]));
}
