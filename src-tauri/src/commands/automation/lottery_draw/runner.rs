//! Timed short taps for the manually opened lottery screen.

use super::LotteryDrawPosition;
use crate::device_operation::OperationCancellation;
use crate::touch::TouchBackend;
use std::time::Duration;

const DEFAULT_POINT: LotteryDrawPosition = LotteryDrawPosition {
    x: 630.0 / 1920.0,
    y: 655.0 / 1080.0,
};
const MIN_DELAY_MS: u64 = 400;
const MAX_DELAY_MS: u64 = 600;

pub(super) fn landscape_size((width, height): (u32, u32)) -> (u32, u32) {
    (width.max(height), width.min(height))
}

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
    cancellation: &OperationCancellation,
) -> Result<(), String> {
    let (x, y) = tap_point(screen_size, point);
    repeat_taps(cancellation, || touch.tap(x, y), next_delay)
}

fn repeat_taps(
    cancellation: &OperationCancellation,
    mut tap: impl FnMut() -> Result<(), String>,
    delay: impl Fn() -> Duration,
) -> Result<(), String> {
    while !cancellation.is_cancelled() {
        tap()?;
        cancellation.wait(delay());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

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
    fn waits_after_each_completed_tap_and_stops_before_the_next_one() {
        let cancellation = OperationCancellation::default();
        let calls = std::cell::RefCell::new(Vec::new());
        repeat_taps(
            &cancellation,
            || {
                calls.borrow_mut().push("tap completed");
                Ok(())
            },
            || {
                let mut calls = calls.borrow_mut();
                calls.push("wait");
                if calls.len() == 4 {
                    cancellation.cancel();
                }
                Duration::ZERO
            },
        )
        .unwrap();
        assert_eq!(
            *calls.borrow(),
            ["tap completed", "wait", "tap completed", "wait"]
        );
    }

    #[test]
    fn cancellation_interrupts_the_delay_without_a_second_tap() {
        let cancellation = OperationCancellation::default();
        let (waiting, started_waiting) = mpsc::channel();
        let (finished, worker_done) = mpsc::channel();
        let worker_cancel = cancellation.clone();
        let worker = std::thread::spawn(move || {
            let mut taps = 0;
            repeat_taps(
                &worker_cancel,
                || {
                    taps += 1;
                    Ok(())
                },
                || {
                    waiting.send(()).unwrap();
                    Duration::from_secs(30)
                },
            )
            .unwrap();
            finished.send(taps).unwrap();
        });
        started_waiting
            .recv_timeout(Duration::from_secs(2))
            .unwrap();
        cancellation.cancel();
        assert_eq!(worker_done.recv_timeout(Duration::from_secs(2)).unwrap(), 1);
        worker.join().unwrap();
    }
}
