use super::*;

const SWITCH_INTERVAL: Duration = Duration::from_millis(1200);
const MAX_SWITCH_TAPS: u8 = 1 + 3;
const SPEED_TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Default, Clone, Copy)]
pub(in crate::runner) struct BattleSpeedWait {
    started: Option<Instant>,
    last_tap: Option<Instant>,
    taps: u8,
}

#[derive(PartialEq, Eq, Debug)]
enum Speed {
    Normal,
    Double,
    Unreadable,
}

#[derive(PartialEq, Eq, Debug)]
enum SpeedAction {
    Wait,
    Switch,
    Ready,
    ContinueAtCurrentSpeed,
}

impl BattleSpeedWait {
    // Each poll starts on an Attack observation from the main loop. Recheck
    // the page before acting on a slow or inconclusive speed reading.
    fn poll(
        &mut self,
        now: Instant,
        speed: Speed,
        recheck: impl FnOnce() -> AutomationResult<Option<Speed>>,
    ) -> AutomationResult<SpeedAction> {
        if speed == Speed::Double {
            return Ok(SpeedAction::Ready);
        }
        let elapsed = now.duration_since(*self.started.get_or_insert(now));
        if self
            .last_tap
            .is_some_and(|at| now.duration_since(at) < SWITCH_INTERVAL)
        {
            return Ok(SpeedAction::Wait);
        }
        let exhausted = self.taps >= MAX_SWITCH_TAPS || elapsed >= SPEED_TIMEOUT;
        if !exhausted && speed != Speed::Normal {
            return Ok(SpeedAction::Wait);
        }
        Ok(match recheck()? {
            None => SpeedAction::Wait,
            Some(Speed::Double) => SpeedAction::Ready,
            Some(_) if exhausted => SpeedAction::ContinueAtCurrentSpeed,
            Some(Speed::Normal) => SpeedAction::Switch,
            Some(Speed::Unreadable) => SpeedAction::Wait,
        })
    }

    fn tapped(&mut self, now: Instant) {
        self.taps += 1;
        self.last_tap = Some(now);
    }
}

impl Runner {
    fn read_battle_speed(&mut self) -> AutomationResult<Speed> {
        for (element, speed) in [
            (ATTACK_SCREEN_SPEED_2_ELEMENT, Speed::Double),
            (ATTACK_SCREEN_SPEED_1_ELEMENT, Speed::Normal),
        ] {
            match self
                .sidecar()
                .find_element_by_name(None, ATTACK_SCREEN, element)
                .recoverable()?
            {
                Ok(hit) if hit.found => return Ok(speed),
                Ok(_) => {}
                Err(err) => {
                    self.emit_debug("Attack", &format!("检测战斗速度失败：{err}"));
                    return Ok(Speed::Unreadable);
                }
            }
        }
        Ok(Speed::Unreadable)
    }

    pub(super) fn poll_battle_speed(&mut self) -> AutomationResult<bool> {
        let speed = self.read_battle_speed()?;
        let mut wait = self.battle.speed_wait;
        let action = wait.poll(Instant::now(), speed, || {
            match self.sidecar().detect(None).recoverable()? {
                Ok(Screen::Attack) => self.read_battle_speed().map(Some),
                _ => Ok(None),
            }
        })?;
        if self.is_cancelled() {
            return Ok(false);
        }
        self.battle.speed_wait = wait;
        match action {
            SpeedAction::Wait => Ok(false),
            SpeedAction::Switch => {
                self.emit("Attack", "检测到战斗速度为一级，现在切换为二级。");
                if self.tap_at("Attack", ATTACK_SCREEN_SPEED_BUTTON) {
                    self.battle.speed_wait.tapped(Instant::now());
                }
                Ok(false)
            }
            SpeedAction::Ready => Ok(true),
            SpeedAction::ContinueAtCurrentSpeed => {
                self.emit("Attack", "未确认切换至二倍速，按当前速度继续选卡。");
                Ok(true)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use SpeedAction::*;

    #[test]
    fn swallowed_taps_are_spaced_and_bounded_until_submission() {
        let mut battle = BattleState::new();
        battle.transition(BattleFlowEvent::AttackScreenDetected);
        let mut now = Instant::now();
        for _ in 0..4 {
            let wait = &mut battle.speed_wait;
            assert_eq!(
                wait.poll(now, Speed::Normal, || Ok(Some(Speed::Normal)))
                    .unwrap(),
                Switch
            );
            wait.tapped(now);
            now += Duration::from_millis(1200);
            assert_eq!(
                wait.poll(now - Duration::from_millis(1), Speed::Normal, || panic!())
                    .unwrap(),
                Wait
            );
            // A transient Unknown during the recheck hands control back to the engine.
            assert_eq!(wait.poll(now, Speed::Normal, || Ok(None)).unwrap(), Wait);
            battle.transition(BattleFlowEvent::AttackScreenDetected);
        }
        assert_eq!(
            battle
                .speed_wait
                .poll(now, Speed::Normal, || Ok(Some(Speed::Normal)))
                .unwrap(),
            ContinueAtCurrentSpeed
        );
        assert!(
            battle
                .transition(BattleFlowEvent::AttackCardsSubmitted { at: now })
                .accepted
        );
        assert_eq!(battle.speed_wait.taps, 0);
        assert!(battle.speed_wait.started.is_none());
        assert!(battle.speed_wait.last_tap.is_none());
    }

    #[test]
    fn switch_requires_two_normal_readings_on_attack() {
        let mut wait = BattleSpeedWait::default();
        let now = Instant::now();
        assert_eq!(wait.poll(now, Speed::Double, || panic!()).unwrap(), Ready);
        assert_eq!(wait.poll(now, Speed::Normal, || Ok(None)).unwrap(), Wait);
        assert_eq!(
            wait.poll(now, Speed::Normal, || Ok(Some(Speed::Unreadable)))
                .unwrap(),
            Wait
        );
        assert_eq!(
            wait.poll(now, Speed::Normal, || Ok(Some(Speed::Double)))
                .unwrap(),
            Ready
        );
        wait.tapped(now);
        assert_eq!(wait.poll(now, Speed::Double, || panic!()).unwrap(), Ready);
    }

    #[test]
    fn unreadable_speed_times_out_only_on_confirmed_attack_page() {
        let mut wait = BattleSpeedWait::default();
        let now = Instant::now();
        assert_eq!(
            wait.poll(now, Speed::Unreadable, || panic!()).unwrap(),
            Wait
        );
        let deadline = now + SPEED_TIMEOUT;
        assert_eq!(
            wait.poll(deadline, Speed::Unreadable, || Ok(None)).unwrap(),
            Wait
        );
        assert_eq!(
            wait.poll(deadline, Speed::Unreadable, || Ok(Some(Speed::Unreadable)))
                .unwrap(),
            ContinueAtCurrentSpeed
        );
    }
}
