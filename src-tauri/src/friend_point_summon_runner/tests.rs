use super::observation::{can_record_home, classify_snapshot, ProbeSnapshot};
use super::*;

fn target_rect_center(x: f64, y: f64, w: f64, h: f64) -> Point {
    Point::new(x + w / 2.0, y + h / 2.0)
}

#[test]
fn home_capture_does_not_require_a_static_home_match() {
    assert!(can_record_home(ProbeSnapshot {
        summon_shell: true,
        ..Default::default()
    }));
    assert!(!can_record_home(ProbeSnapshot::default()));
    for snapshot in [
        ProbeSnapshot {
            summon_shell: true,
            confirmation: true,
            ..Default::default()
        },
        ProbeSnapshot {
            summon_shell: true,
            result_continue_100: true,
            ..Default::default()
        },
    ] {
        assert!(!can_record_home(snapshot));
    }
}

#[test]
fn home_reference_survives_worker_exit_until_next_manual_start() {
    let mut handle = FriendPointSummonRunnerHandle::new_idle();
    let worker_reference = handle.begin_manual_start();
    let reference = HomeReference {
        frame: tempfile::NamedTempFile::new().unwrap(),
        size: (1920, 1080),
    };
    let path = reference.frame.path().to_owned();
    *worker_reference.lock().unwrap() = Some(reference);
    // Confirmation and worker termination do not own the retained frame.
    drop(worker_reference);
    assert!(path.exists());
    assert!(handle.home_reference.lock().unwrap().is_some());
    let next_worker_reference = handle.begin_manual_start();
    assert!(!path.exists());
    assert!(next_worker_reference.lock().unwrap().is_none());
}

#[test]
fn previous_worker_cannot_replace_new_manual_start_reference() {
    let mut handle = FriendPointSummonRunnerHandle::new_idle();
    let previous = handle.begin_manual_start();
    let current = handle.begin_manual_start();
    *previous.lock().unwrap() = Some(HomeReference {
        frame: tempfile::NamedTempFile::new().unwrap(),
        size: (1920, 1080),
    });
    assert!(current.lock().unwrap().is_none());
}

#[test]
fn home_reference_rejects_resolution_changes_and_is_deleted_on_drop() {
    let reference = HomeReference {
        frame: tempfile::NamedTempFile::new().unwrap(),
        size: (1920, 1080),
    };
    assert!(reference.validate_size((1920, 1080)).is_ok());
    assert!(reference.validate_size((1280, 720)).is_err());
    assert!(reference.validate_size((1080, 1920)).is_err());
    let path = reference.frame.path().to_owned();
    drop(reference);
    assert!(!path.exists());
}

#[test]
fn lifecycle_moves_through_running_and_finished() {
    let running = lifecycle_transition(
        FriendPointSummonRunnerState::Starting,
        LifecycleEvent::WorkerStarted,
    );
    assert_eq!(running, FriendPointSummonRunnerState::Running);
    assert_eq!(
        lifecycle_transition(running, LifecycleEvent::Finished),
        FriendPointSummonRunnerState::Finished
    );
}

#[test]
fn lifecycle_stop_returns_to_idle() {
    assert_eq!(
        lifecycle_transition(
            FriendPointSummonRunnerState::Running,
            LifecycleEvent::StopRequested,
        ),
        FriendPointSummonRunnerState::Idle
    );
}

#[test]
fn stopping_during_startup_returns_to_idle() {
    assert_eq!(
        lifecycle_transition(
            FriendPointSummonRunnerState::Starting,
            LifecycleEvent::StopRequested,
        ),
        FriendPointSummonRunnerState::Idle
    );
}

#[test]
fn lifecycle_failure_records_message() {
    assert_eq!(
        lifecycle_transition(
            FriendPointSummonRunnerState::Starting,
            LifecycleEvent::Failed {
                message: "bad screen".into(),
            },
        ),
        FriendPointSummonRunnerState::Error {
            message: "bad screen".into(),
        }
    );
}

#[test]
fn confirmation_has_priority_over_underlying_pages() {
    assert_eq!(
        classify_snapshot(ProbeSnapshot {
            confirmation: true,
            result_continue_100: true,
            main: true,
            summon_shell: true,
        }),
        ObservedScreen::Confirmation
    );
}

#[test]
fn exact_continue_button_has_priority_over_summon_shell() {
    assert_eq!(
        classify_snapshot(ProbeSnapshot {
            result_continue_100: true,
            summon_shell: true,
            ..ProbeSnapshot::default()
        }),
        ObservedScreen::ResultContinue100
    );
}

#[test]
fn summon_shell_alone_does_not_identify_the_target_home() {
    let shell = ProbeSnapshot {
        summon_shell: true,
        ..Default::default()
    };
    assert_eq!(classify_snapshot(shell), ObservedScreen::SummonShell);
    assert_eq!(
        classify_snapshot(ProbeSnapshot {
            main: true,
            ..shell
        }),
        ObservedScreen::Main
    );
}

#[test]
fn configured_tap_rectangles_resolve_to_expected_centers() {
    let summon = target_rect_center(0.678, 0.711, 0.013, 0.019);
    let confirmation = target_rect_center(0.654, 0.775, 0.014, 0.022);
    assert!((summon.x - SUMMON_100_BUTTON.x).abs() < f64::EPSILON);
    assert!((summon.y - SUMMON_100_BUTTON.y).abs() < f64::EPSILON);
    assert!((confirmation.x - CONFIRM_BUTTON.x).abs() < f64::EPSILON);
    assert!((confirmation.y - CONFIRM_BUTTON.y).abs() < f64::EPSILON);
}

#[test]
fn friend_point_summon_is_cn_only() {
    assert!(server_supported(Server::Cn));
    assert!(!server_supported(Server::Jp));
}
