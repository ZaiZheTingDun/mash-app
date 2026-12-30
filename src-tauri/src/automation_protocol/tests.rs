use super::*;
use crate::automation_control::run::AutomationRun;
use crate::device_operation::{DeviceOperation, DeviceOperationCoordinator};
use serde_json::{json, to_value, Value};
use uuid::Uuid;

#[test]
fn ipc_literals_and_shared_typescript_examples_match() {
    use AutomationKind::*;
    let fixtures: Value = serde_json::from_str(include_str!(
        "../../../src/types/__tests__/automationControl.json"
    ))
    .unwrap();
    assert_eq!(json!(ControlSnapshotDto::default()), fixtures["idle"]);
    let dto = ControlSnapshotDto {
        revision: 18,
        active: Some(ActiveControl {
            kind: FriendPointSummon,
            run_id: "c1b0c1db-30ee-4ed1-82fb-921bc3f95331".into(),
            phase: Phase::Paused,
            manual_pause: true,
            device: DeviceState::AwaitingResume,
        }),
    };
    assert_eq!(to_value(&dto).unwrap(), fixtures["paused"]);
    let mut active = dto.active.unwrap();
    assert_eq!(
        json!({"kind": active.kind, "runId": active.run_id, "paused": false}),
        fixtures["resume"]
    );
    for (device, expected) in [
        (DeviceState::Available, "available"),
        (DeviceState::Unavailable, "unavailable"),
        (DeviceState::AwaitingResume, "awaitingResume"),
    ] {
        active.device = device;
        assert_eq!(json!(active)["device"], expected);
    }
    let kinds = [
        Battle,
        LotteryDraw,
        ServantEnhancement,
        CraftEssenceEnhancement,
        FriendPointSummon,
    ];
    assert_eq!(
        json!(kinds),
        json!([
            "battle",
            "lotteryDraw",
            "servantEnhancement",
            "craftEssenceEnhancement",
            "friendPointSummon"
        ])
    );
    assert_eq!(
        serde_json::from_value::<[AutomationKind; 5]>(json!(kinds)).unwrap(),
        kinds
    );
    assert_eq!(
        json!([
            Phase::Starting,
            Phase::Running,
            Phase::Pausing,
            Phase::Paused,
            Phase::AwaitingDecision,
            Phase::Stopping,
            Phase::Finishing
        ]),
        json!([
            "starting",
            "running",
            "pausing",
            "paused",
            "awaitingDecision",
            "stopping",
            "finishing"
        ])
    );
    for (code, expected) in [
        (ErrorCode::NoActiveRun, "noActiveRun"),
        (ErrorCode::RunMismatch, "runMismatch"),
        (ErrorCode::DecisionRequired, "decisionRequired"),
        (ErrorCode::DeviceUnavailable, "deviceUnavailable"),
        (ErrorCode::Stopping, "stopping"),
        (ErrorCode::Finishing, "finishing"),
    ] {
        let value = json!(CommandError::from(code));
        assert_eq!(value["code"], expected);
        assert!(!value["message"].as_str().unwrap().is_empty());
    }
}

#[test]
fn cancellation_and_business_waits_take_priority_over_pause() {
    use Phase::*;
    for (business, expected) in [
        (Lifecycle::Starting, [Starting, Pausing, Paused, Stopping]),
        (Lifecycle::Running, [Running, Pausing, Paused, Stopping]),
        (
            Lifecycle::AwaitingDecision,
            [
                AwaitingDecision,
                AwaitingDecision,
                AwaitingDecision,
                Stopping,
            ],
        ),
        (
            Lifecycle::Finished,
            [Finishing, Finishing, Finishing, Stopping],
        ),
    ] {
        assert_eq!(
            [
                ControlPhase::Ready,
                ControlPhase::Pausing,
                ControlPhase::Paused,
                ControlPhase::Stopping
            ]
            .map(|control| business.phase(control)),
            expected
        );
    }
}

fn reserve(account: &DeviceOperationCoordinator, kind: AutomationKind) -> AutomationRun {
    AutomationRun::new(account.reserve(DeviceOperation::Automation(kind)).unwrap())
}

#[test]
fn registration_is_profile_local_and_stale_cleanup_cannot_unpublish_a_new_run() {
    let account = DeviceOperationCoordinator::default();
    let first = ControlPublisher::default();
    let other = ControlPublisher::default();
    let kind = AutomationKind::Battle;
    let run = reserve(&account, kind);
    assert!(first.snapshot().active.is_none());
    let control = run.control();
    let old = first.register(kind, Uuid::new_v4(), &control);
    let initial = first.snapshot();
    assert_eq!(initial.revision, 1);
    assert!(other.snapshot().active.is_none());
    assert!(account.reserve(DeviceOperation::Automation(kind)).is_err());
    assert_eq!(first.snapshot(), initial);
    drop(run);
    let next = reserve(&account, AutomationKind::LotteryDraw);
    let binding = first.bind(AutomationKind::LotteryDraw, next.control());
    let replacement = first.snapshot();
    assert!(replacement.revision > initial.revision);
    drop(old);
    control.request_stop();
    assert_eq!(first.snapshot(), replacement);
    assert!(!binding.is_cancelled());
    drop(binding);
    let idle = first.snapshot();
    assert!(idle.revision > replacement.revision && idle.active.is_none());
    drop(next);
    account.require_idle().unwrap();
}

#[test]
fn a_delayed_request_cannot_follow_the_same_mode_into_its_next_run() {
    let account = DeviceOperationCoordinator::default();
    let publisher = ControlPublisher::default();
    let kind = AutomationKind::LotteryDraw;
    let run = reserve(&account, kind);
    let old = publisher.bind(kind, run.control());
    let previous = publisher.snapshot().active.unwrap();
    drop(old);
    drop(run);
    let next = reserve(&account, kind);
    let current = publisher.bind(kind, next.control());
    let stale = || {
        publisher.sample(
            &previous,
            current.id(),
            Lifecycle::Running,
            &current,
            Some(true),
        )
    };
    assert_eq!(stale(), Err(ErrorCode::RunMismatch));
    assert!(!current.snapshot().manual_pause);
    let target = publisher.snapshot().active.unwrap();
    current.request_pause().unwrap();
    current.set_device_available(Some(false));
    let sample =
        |paused| publisher.sample(&target, current.id(), Lifecycle::Running, &current, paused);
    let held = sample(None).unwrap();
    let detail = held.active.as_ref().unwrap();
    assert_eq!(detail.device, DeviceState::Unavailable);
    assert!(detail.manual_pause);
    assert_eq!(sample(Some(false)), Err(ErrorCode::DeviceUnavailable));
    assert_eq!(sample(None).unwrap(), held);
    current.set_device_available(Some(true));
    assert_eq!(
        sample(None).unwrap().active.unwrap().device,
        DeviceState::AwaitingResume
    );
    let resumed = sample(Some(false)).unwrap();
    assert_eq!(resumed.active.as_ref().unwrap().phase, Phase::Running);
    assert_eq!(sample(Some(false)).unwrap(), resumed);
}
