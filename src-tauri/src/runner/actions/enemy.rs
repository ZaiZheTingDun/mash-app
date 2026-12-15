//! An enemy marker is optional evidence. A missed selection may be retried
//! only while the same other slot is still selected on the same enemy HUD.
use super::*;
use crate::screen::{EnemyTargetProbe, SkillFrame};
use serde_json::json;

fn enemy_feedback(
    original: Option<&EnemyTargetProbe>,
    frame: &SkillFrame,
    slot: u8,
) -> Observation {
    if frame.battle_dialog_open() {
        return Observation::Unexpected;
    }
    let Some(current) = &frame.enemy_target else {
        return Observation::Unknown;
    };
    if !frame.battle_ready() || current.layout.is_none() {
        return Observation::Unknown;
    }
    if let Some(first) = original {
        if first.wave.zip(current.wave).is_some_and(|(a, b)| a != b)
            || first.layout.is_some_and(|l| Some(l) != current.layout)
            || (first.layout.is_some() && first.visible != current.visible)
        {
            return Observation::Unexpected;
        }
    }
    if current.selected == Some(slot) {
        return Observation::Complete;
    }
    let Some((first, other)) = original.zip(current.selected) else {
        return Observation::Unknown;
    };
    if first.selected != Some(other) {
        // A marker actually moved. Never repeat the original input, even
        // if animation briefly restores the initial selected slot.
        return Observation::Progressing;
    }
    if current.visible[usize::from(slot - 1)]
        && (1..=6).contains(&other)
        && current.visible[usize::from(other - 1)]
        && first.layout == current.layout
        && matches!(first.layout, Some(3 | 6))
        && first.wave == current.wave
        && matches!(first.wave, Some(1..))
        && frame.visible(BATTLE_DIALOG_CLOSE_ELEMENT) == Some(false)
    {
        Observation::Unchanged
    } else {
        Observation::Unknown
    }
}

impl<D: SkillDevice> SkillExecutor<'_, D> {
    fn enemy_frame(&mut self) -> AutomationResult<Option<SkillFrame>> {
        let mut req = self.skill_frame_request(
            &[BATTLE_ACTION_MENU_ELEMENT, ATTACK_BUTTON_ELEMENT],
            false,
            None,
        );
        req["enemyTarget"] = json!(true);
        let frame = self.read_skill_frame(req)?;
        if let Some(probe) = frame.as_ref().and_then(|f| f.enemy_target.as_ref()) {
            self.emit_local_debug("Battle", &format!("选敌反馈 {probe:?}"));
        }
        Ok(frame)
    }

    pub(super) fn select_enemy_target(&mut self, target: Option<&str>) -> AutomationResult<bool> {
        let Some(slot) = target
            .and_then(|s| s.strip_prefix("enemy_"))
            .and_then(|s| s.parse::<u8>().ok())
            .filter(|n| (1..=6).contains(n))
        else {
            return Ok(true);
        };
        let Some(point) = enemy_target_position(target) else {
            return Ok(true);
        };
        if self.io.is_cancelled() {
            return Ok(false);
        }
        let before = self.enemy_frame()?;
        let original = before.as_ref().and_then(|f| f.enemy_target.as_ref());
        if before.as_ref().is_some_and(|f| f.battle_dialog_open())
            || original.is_some_and(|p| p.layout == Some(3) && slot > 3)
        {
            self.emit_warn(
                "Battle",
                &format!("当前画面不适用敌方目标 {slot}，跳过选敌"),
            );
            return Ok(true);
        }
        if original.is_some_and(|p| p.selected == Some(slot)) {
            return Ok(true);
        }

        // Preserve the configured first tap when the optional marker is
        // unreadable. A missing baseline cannot authorize a second tap.
        let mut retry = StepRetry::new(before.as_ref().and_then(|f| f.frame.as_ref()));
        self.emit("Battle", &format!("选择敌方目标 {slot}"));
        if !self.tap_marked_skill(point) {
            return Ok(false);
        }
        let start = self.io.now();
        let mut deadline = start + BATTLE_HUD_READ_TIMEOUT;
        let mut last = original.and_then(|p| p.selected);
        while self.io.now() < deadline && !self.io.is_cancelled() {
            let frame = self.enemy_frame()?;
            let now = self.io.now();
            if self.io.is_cancelled() || now >= deadline {
                break;
            }
            if let Some(frame) = frame {
                if let Some(marker) = frame.enemy_target.as_ref().and_then(|p| p.selected) {
                    last = Some(marker);
                }
                let state = enemy_feedback(original, &frame, slot);
                match state {
                    Observation::Complete => return Ok(true),
                    Observation::Unexpected => {
                        self.emit_debug("Battle", "敌方布局、波次或画面已变化，不再选取原目标");
                        return Ok(true);
                    }
                    _ => {}
                }
                if retry.due(
                    state,
                    frame.frame.as_ref(),
                    now.duration_since(start),
                    SKILL_ACTIVATION_START_TIMEOUT,
                ) {
                    self.emit(
                        "Battle",
                        &format!("同一波次仍选中其他敌人，补选目标 {slot}"),
                    );
                    if !self.tap_marked_skill(point) {
                        return Ok(false);
                    }
                    deadline = self.io.now() + SKILL_ACTIVATION_START_TIMEOUT;
                }
            } else {
                retry.missing();
            }
            self.io
                .sleep(SKILL_POLL_INTERVAL.min(deadline.saturating_duration_since(self.io.now())));
        }
        if !self.io.is_cancelled() {
            let last = last.map_or_else(|| "不明".to_owned(), |v| v.to_string());
            let status = if retry.retried() {
                "已补选一次"
            } else {
                "未补选"
            };
            self.emit_warn(
                "Battle",
                &format!("未确认选中敌方目标 {slot}，最后可见标记为 {last}，{status}，继续执行"),
            );
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::{CvError, SkillCursor};
    use std::{cell::RefCell, collections::VecDeque};

    struct Game {
        origin: Instant,
        elapsed: Duration,
        cancel_at: Option<Duration>,
        frames: VecDeque<SkillFrame>,
        cursor: Option<SkillCursor>,
        spells: SpellProgress,
        inputs: Vec<(Duration, usize)>,
        warnings: RefCell<Vec<String>>,
    }

    fn frame(id: u64, layout: u8, selected: Option<u8>) -> SkillFrame {
        let visible: [bool; 6] = std::array::from_fn(|i| i < usize::from(layout));
        serde_json::from_value(json!({
            "frame":{"streamId":"s","frameId":id},
            "elements":{"battle_action_menu":true,"attack_button":true,"battle_dialog_close_button":false},
            "enemyTarget":{"layout":layout,"selected":selected,"visible":visible,"wave":1}
        })).unwrap()
    }

    impl Game {
        fn new(frames: impl IntoIterator<Item = SkillFrame>) -> Self {
            Self {
                origin: Instant::now(),
                elapsed: Duration::ZERO,
                cancel_at: None,
                frames: frames.into_iter().collect(),
                cursor: None,
                spells: SpellProgress::default(),
                inputs: Vec::new(),
                warnings: RefCell::new(Vec::new()),
            }
        }

        fn select(&mut self, value: Option<&str>) {
            SkillExecutor { io: self }
                .select_enemy_target(value)
                .unwrap();
        }
    }

    impl SkillDevice for Game {
        fn now(&self) -> Instant {
            self.origin + self.elapsed
        }
        fn sleep(&mut self, d: Duration) {
            assert!(d > Duration::ZERO);
            self.elapsed += d;
            assert!(self.elapsed <= Duration::from_secs(6));
        }
        fn is_cancelled(&self) -> bool {
            self.cancel_at.is_some_and(|at| self.elapsed >= at)
        }
        fn verify(&self) -> bool {
            false
        }
        fn spells(&mut self) -> &mut SpellProgress {
            &mut self.spells
        }
        fn cursor(&mut self) -> &mut Option<SkillCursor> {
            &mut self.cursor
        }
        fn probe(&mut self, req: serde_json::Value) -> Result<SkillFrame, CvError> {
            assert_eq!(req["enemyTarget"], true);
            assert_eq!(req["after"], json!(self.cursor));
            for name in [
                BATTLE_ACTION_MENU_ELEMENT,
                ATTACK_BUTTON_ELEMENT,
                BATTLE_DIALOG_CLOSE_ELEMENT,
            ] {
                assert!(req["elements"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|e| e == name));
            }
            Ok(self.frames.pop_front().unwrap_or_default())
        }
        fn try_tap(&mut self, p: Point) -> Result<(), String> {
            assert!(!self.is_cancelled());
            let i = ENEMY_TARGETS
                .iter()
                .position(|v| v.x == p.x && v.y == p.y)
                .unwrap();
            self.inputs.push((self.elapsed, i + 1));
            Ok(())
        }
        fn failed(&mut self, message: &str) {
            panic!("selection interrupted automation: {message}")
        }
        fn log(&self, _: &str, level: LogLevel, message: &str) {
            if level == LogLevel::Warn {
                self.warnings.borrow_mut().push(message.into());
            }
        }
        fn emit_action(&self, _: &str, _: ActionLogMeta) {}
        fn emit_skill_tap_debug(&self, _: &str, _: Point) {}
    }

    #[test]
    fn invalid_unconfigured_and_already_selected_targets_skip_inputs() {
        let mut game = Game::new([frame(1, 3, Some(2))]);
        for target in [None, Some("enemy_0"), Some("enemy_7"), Some("servant_1")] {
            game.select(target);
        }
        assert!(game.cursor.is_none());
        game.select(Some("enemy_2"));
        assert!(game.inputs.is_empty());
        assert_eq!(game.elapsed, Duration::ZERO);
    }

    #[test]
    fn independent_preparation_actions_can_select_both_rows() {
        let turn: BattleTurn = serde_json::from_value(json!({
            "id":"a", "preparationActions":[
              {"type":"enemyTarget","id":"r1","target":"enemy_2"},
              {"type":"enemyTarget","id":"r2","target":"enemy_5"}
            ]
        }))
        .unwrap();
        let mut game = Game::new([
            frame(1, 6, Some(5)),
            frame(2, 6, Some(2)),
            frame(3, 6, Some(2)),
            frame(4, 6, Some(5)),
        ]);
        assert!(SkillExecutor { io: &mut game }
            .execute_turn_skills(&turn)
            .unwrap());
        assert_eq!(
            game.inputs
                .iter()
                .map(|(_, slot)| *slot)
                .collect::<Vec<_>>(),
            [2, 5]
        );
        assert!(game.frames.is_empty());
        assert!(game.warnings.borrow().is_empty());
    }

    #[test]
    fn missing_marker_recovers_without_repeating_the_input() {
        let mut game = Game::new([
            frame(1, 3, Some(3)),
            frame(2, 3, None),
            SkillFrame::default(),
            frame(5, 3, Some(2)),
        ]);
        game.select(Some("enemy_2"));
        assert_eq!(game.inputs, [(Duration::ZERO, 2)]);
        assert!(game.warnings.borrow().is_empty());
        let mut game = Game::new((1..=15).map(|id| frame(id, 3, None)));
        game.select(Some("enemy_1"));
        assert_eq!(game.inputs, [(Duration::ZERO, 1)]);
        assert!(game.warnings.borrow()[0].contains("未确认"));
    }

    #[test]
    fn still_selected_other_enemy_authorizes_only_one_retry() {
        let mut game = Game::new((1..=23).map(|id| frame(id, 6, Some(3))));
        game.select(Some("enemy_6"));
        assert_eq!(game.inputs.len(), 2);
        assert!(game.inputs[1].0 >= SKILL_ACTIVATION_START_TIMEOUT);
        assert!(game.inputs.iter().all(|(_, slot)| *slot == 6));
        assert!(game.warnings.borrow()[0].contains("已补选一次"));
    }

    #[test]
    fn a_gap_clears_the_evidence_until_two_new_frames() {
        // Frame 9 would be the first eligible retry at 2.1 s.
        for gap in [SkillFrame::default(), frame(8, 3, Some(2))] {
            let mut frames: Vec<_> = (1..=11).map(|id| frame(id, 3, Some(2))).collect();
            frames[8] = gap;
            frames[10] = frame(11, 3, Some(1));
            let mut game = Game::new(frames);
            game.select(Some("enemy_1"));
            assert_eq!(game.inputs.len(), 1);
            assert!(game.warnings.borrow().is_empty());
        }
    }

    #[test]
    fn target_exit_wave_layout_marker_motion_and_reconnect_retire_the_tap() {
        for changed in 0..6 {
            let mut frames: Vec<_> = (1..=16).map(|id| frame(id, 6, Some(1))).collect();
            let probe = frames[2].enemy_target.as_mut().unwrap();
            match changed {
                0 => probe.wave = Some(2),
                1 => probe.visible[4] = false,
                2 => probe.layout = Some(3),
                3 => probe.selected = Some(2),
                4 => frames[2].frame.as_mut().unwrap().stream_id = "other".into(),
                _ => frames[0].enemy_target.as_mut().unwrap().wave = None,
            }
            let mut game = Game::new(frames);
            game.select(Some("enemy_5"));
            assert_eq!(game.inputs.len(), 1, "change {changed}");
        }
    }

    #[test]
    fn stopped_wait_never_posts_a_retry() {
        let mut game = Game::new((1..=20).map(|id| frame(id, 3, Some(2))));
        game.cancel_at = Some(Duration::from_secs(2));
        game.select(Some("enemy_1"));
        assert_eq!(game.inputs, [(Duration::ZERO, 1)]);
        assert!(game.warnings.borrow().is_empty());
    }

    #[test]
    fn known_modal_or_wrong_row_never_receives_an_initial_tap() {
        let mut closed = frame(2, 6, Some(1));
        closed
            .elements
            .insert(BATTLE_DIALOG_CLOSE_ELEMENT.into(), true);
        let mut game = Game::new([frame(1, 3, Some(3)), closed]);
        game.select(Some("enemy_6"));
        game.select(Some("enemy_2"));
        assert!(game.inputs.is_empty());
    }

    #[test]
    fn advanced_scene_reentry_does_not_read_or_select_the_enemy_twice() {
        let scenes: Vec<AdvancedBattleScene> =
            serde_json::from_value(json!([{"id":"s","enemyTarget":"enemy_5"}])).unwrap();
        let mut game = Game::new([frame(1, 6, Some(2)), frame(2, 6, Some(5))]);
        for first in [true, false] {
            game.select(advanced_enemy_target_for_current_scene(&scenes, 0, first));
        }
        assert_eq!(game.inputs, [(Duration::ZERO, 5)]);
        assert_eq!(game.elapsed, Duration::ZERO);
    }

    #[test]
    fn delayed_feedback_after_recovery_continues_without_a_further_tap() {
        let mut game = Game::new(
            (1..=9)
                .map(|id| frame(id, 6, Some(3)))
                .chain([frame(10, 6, None), frame(11, 6, Some(6))]),
        );
        game.select(Some("enemy_6"));
        assert_eq!(game.inputs.len(), 2);
        assert!(game.warnings.borrow().is_empty());
    }
}
