//! Timed short taps for the manually opened lottery screen.

use crate::device_operation::OperationCancellation;
use crate::touch::TouchBackend;
use std::time::Duration;

const REFERENCE_SIZE: (u32, u32) = (1920, 1080);
const REFERENCE_POINT: (u32, u32) = (630, 655);
const MIN_DELAY_MS: u64 = 400;
const MAX_DELAY_MS: u64 = 600;

pub(super) fn landscape_size((width, height): (u32, u32)) -> (u32, u32) {
    (width.max(height), width.min(height))
}

fn tap_point((width, height): (u32, u32)) -> (u32, u32) {
    let scale = |position: u32, length: u32, reference: u32| {
        ((u64::from(position) * u64::from(length) + u64::from(reference / 2))
            / u64::from(reference)) as u32
    };
    (
        scale(REFERENCE_POINT.0, width, REFERENCE_SIZE.0),
        scale(REFERENCE_POINT.1, height, REFERENCE_SIZE.1),
    )
}

fn next_delay() -> Duration {
    let sample = uuid::Uuid::new_v4().as_u128();
    let span = MAX_DELAY_MS - MIN_DELAY_MS + 1;
    Duration::from_millis(MIN_DELAY_MS + (sample % u128::from(span)) as u64)
}

pub(super) fn run(
    touch: &mut dyn TouchBackend,
    screen_size: (u32, u32),
    cancellation: &OperationCancellation,
) -> Result<(), String> {
    let (x, y) = tap_point(screen_size);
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
        assert_eq!(tap_point(landscape_size((1080, 1920))), (630, 655));
        assert_eq!(tap_point(landscape_size((1280, 720))), (420, 437));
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
