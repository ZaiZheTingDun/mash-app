//! Timed short taps for the manually opened lottery screen.

use super::LotteryDrawPosition;
use crate::automation_control::{AutomationControl, ControlError};
use crate::touch::TouchBackend;
use std::time::Duration;

const DEFAULT_POINT: LotteryDrawPosition = LotteryDrawPosition {
    x: 630.0 / 1920.0,
    y: 655.0 / 1080.0,
};
const MIN_DELAY_MS: u64 = 400;
const MAX_DELAY_MS: u64 = 600;

fn tap_point((width, height): (u32, u32), point: Option<LotteryDrawPosition>) -> (u32, u32) {
    let point = point.unwrap_or(DEFAULT_POINT);
    let scale = |position: f64, length: u32| {
        ((position * f64::from(length)).round() as u32).min(length.saturating_sub(1))
    };
    (scale(point.x, width), scale(point.y, height))
}

fn next_delay() -> Duration {
    let sample = uuid::Uuid::new_v4().as_u128();
    let span = MAX_DELAY_MS - MIN_DELAY_MS + 1;
    Duration::from_millis(MIN_DELAY_MS + (sample % u128::from(span)) as u64)
}

pub(super) fn run(
    touch: &mut dyn TouchBackend,
    screen_size: (u32, u32),
    point: Option<LotteryDrawPosition>,
    control: &AutomationControl,
) -> Result<(), String> {
    let (x, y) = tap_point(screen_size, point);
    repeat_taps(control, || touch.tap(x, y), next_delay)
}

pub(super) fn repeat_taps(
    control: &AutomationControl,
    tap: impl FnMut() -> Result<(), String>,
    delay: impl Fn() -> Duration,
) -> Result<(), String> {
    repeat_taps_with_wait(control, tap, || control.wait(delay()))
}

fn repeat_taps_with_wait(
    control: &AutomationControl,
    mut tap: impl FnMut() -> Result<(), String>,
    mut wait: impl FnMut() -> Result<(), ControlError>,
) -> Result<(), String> {
    while control.checkpoint().is_ok() {
        tap()?;
        if wait().is_err() {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::OPERATION;
    use super::*;
    use crate::automation_control::run::AutomationRun;
    use crate::automation_control::ControlPhase;
    use crate::control_signal::Waiting;
    use crate::device::android::landscape_size;
    use crate::device_operation::DeviceOperationCoordinator;
    use std::sync::mpsc;
    use std::time::Instant;

    const INTERVAL: Duration = Duration::from_millis(500);
    const TIMEOUT: Duration = Duration::from_secs(5);

    fn test_run() -> AutomationRun {
        let lease = DeviceOperationCoordinator::default()
            .reserve(OPERATION)
            .unwrap();
        let run = AutomationRun::new(lease);
        run.control().set_test_time(Duration::ZERO);
        run
    }

    fn expect_wait(waits: &mpsc::Receiver<Waiting>, remaining_ms: Option<u64>) {
        let expected = Waiting::Change(remaining_ms.map(Duration::from_millis));
        let deadline = Instant::now() + TIMEOUT;
        // The worker can wake more than once at the same simulated instant.
        while waits
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap()
            != expected
        {
            assert!(Instant::now() < deadline, "expected {expected:?}");
        }
    }

    #[test]
    fn scales_the_reference_point_using_landscape_dimensions() {
        assert_eq!(tap_point(landscape_size((1080, 1920)), None), (630, 655));
        assert_eq!(tap_point(landscape_size((1280, 720)), None), (420, 437));
    }

    #[test]
    fn scales_a_selected_point_and_keeps_screen_edges_addressable() {
        let point = Some(LotteryDrawPosition { x: 0.75, y: 0.25 });
        assert_eq!(tap_point((1920, 1080), point), (1440, 270));
        assert_eq!(tap_point((1280, 720), point), (960, 180));
        assert_eq!(
            tap_point((1280, 720), Some(LotteryDrawPosition { x: 0.0, y: 1.0 })),
            (0, 719)
        );
    }

    #[test]
    fn delays_stay_inside_the_configured_range() {
        let bounds = Duration::from_millis(400)..=Duration::from_millis(600);
        for _ in 0..100 {
            assert!(bounds.contains(&next_delay()));
        }
    }

    #[test]
    fn pause_preserves_the_sampled_interval_and_stop_interrupts_the_next_one() {
        let run = test_run();
        let control = run.control();
        let waits = run.lease().cancellation().signal().observe_waits();
        let (send, calls) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            repeat_taps(
                &run.control(),
                || {
                    send.send("tap").unwrap();
                    Ok(())
                },
                || {
                    send.send("sample").unwrap();
                    INTERVAL
                },
            )
            .unwrap();
            send.send("stopped").unwrap();
        });

        expect_wait(&waits, Some(500));
        assert_eq!(calls.try_iter().collect::<Vec<_>>(), ["tap", "sample"]);
        control.set_test_time(Duration::from_millis(200));
        control.request_pause().unwrap();
        expect_wait(&waits, None);
        control.set_test_time(Duration::from_millis(20_200));
        control.request_resume().unwrap();
        expect_wait(&waits, Some(300));
        control.set_test_time(Duration::from_millis(20_499));
        expect_wait(&waits, Some(1));
        assert_eq!(calls.try_recv(), Err(mpsc::TryRecvError::Empty));

        control.set_test_time(Duration::from_millis(20_500));
        expect_wait(&waits, Some(500));
        assert_eq!(calls.try_iter().collect::<Vec<_>>(), ["tap", "sample"]);
        control.request_stop();
        assert_eq!(calls.recv_timeout(TIMEOUT).unwrap(), "stopped");
        worker.join().unwrap();
    }

    #[test]
    fn pause_after_an_expired_interval_holds_the_next_tap_without_resampling() {
        let run = test_run();
        let control = run.control();
        let waits = run.lease().cancellation().signal().observe_waits();
        let (send, calls) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let control = run.control();
            let mut taps = 0;
            let result = repeat_taps_with_wait(
                &control,
                || {
                    taps += 1;
                    send.send("tap").unwrap();
                    match taps {
                        1 => Ok(()),
                        2 => {
                            assert_eq!(control.snapshot().phase, ControlPhase::Ready);
                            Err("touch failed".into())
                        }
                        _ => panic!("retried a failed tap"),
                    }
                },
                || {
                    send.send("sample").unwrap();
                    control.wait(INTERVAL)?;
                    // Pause after the first interval returns, before the next checkpoint.
                    control.request_pause()
                },
            );
            assert_eq!(result, Err("touch failed".into()));
            send.send("failed").unwrap();
        });

        expect_wait(&waits, Some(500));
        assert_eq!(calls.try_iter().collect::<Vec<_>>(), ["tap", "sample"]);
        control.set_test_time(INTERVAL);
        expect_wait(&waits, None);
        assert_eq!(calls.try_recv(), Err(mpsc::TryRecvError::Empty));
        // No further clock advance is needed to dispatch the second tap.
        control.request_resume().unwrap();
        assert_eq!(calls.recv_timeout(TIMEOUT).unwrap(), "tap");
        assert_eq!(calls.recv_timeout(TIMEOUT).unwrap(), "failed");
        worker.join().unwrap();
    }
}
