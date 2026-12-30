use super::*;
use std::sync::mpsc;
use std::thread;
use uuid::Uuid;

const TIMEOUT: Duration = Duration::from_secs(5);

#[test]
fn clones_share_cancellation_and_late_waits_return_immediately() {
    let operation = OperationCancellation::default();
    let clone = operation.clone();
    let other = OperationCancellation::default();
    assert!(operation.same_operation(&clone));
    assert!(!operation.same_operation(&other));

    clone.cancel();
    operation.cancel();
    assert!(operation.is_cancelled());
    assert_eq!(clone.check().unwrap_err(), "操作已停止");
    assert!(other.check().is_ok());

    let (done, completion) = mpsc::channel();
    let worker = thread::spawn(move || {
        clone.wait(Duration::from_secs(60));
        done.send(()).unwrap();
    });
    completion.recv_timeout(TIMEOUT).unwrap();
    worker.join().unwrap();
}

#[test]
fn stopping_during_reservation_discards_all_provisional_leases() {
    for (serial, port) in [("emulator-5554", None), ("mumu:root:0", Some(16384))] {
        let root = tempfile::tempdir().unwrap();
        let owner = SharedDevices::new(root.path(), Uuid::new_v4());
        let other = SharedDevices::new(root.path(), Uuid::new_v4());
        let operation = OperationCancellation::with_devices(Some(owner));
        let binder = operation.clone();
        let (reserved, ready) = mpsc::channel();
        let (commit, resume) = mpsc::channel();
        let worker = thread::spawn(move || {
            binder.bind(serial, |devices| {
                let leases = match port {
                    Some(_) => devices.reserve_native(serial, port)?,
                    None => vec![devices.reserve_device(serial)?],
                };
                reserved.send(()).unwrap();
                resume.recv_timeout(TIMEOUT).unwrap();
                Ok(leases)
            })
        });

        ready.recv_timeout(TIMEOUT).unwrap();
        assert!(other.reserve_device(serial).is_err());
        if let Some(port) = port {
            assert!(other.reserve_device(&format!("localhost:{port}")).is_err());
        }
        operation.cancel();
        commit.send(()).unwrap();
        assert_eq!(worker.join().unwrap().unwrap_err(), "操作已停止");
        assert!(operation.device().is_none());
        assert_eq!(operation.bind_device(serial).unwrap_err(), "操作已停止");
        assert!(other.reserve_device(serial).is_ok());
        assert!(other.reserve_adb_restart().is_ok());
        if let Some(port) = port {
            assert!(other.reserve_device(&format!("localhost:{port}")).is_ok());
        }
    }
}

#[test]
fn stopping_after_binding_keeps_the_device_until_its_last_owner_exits() {
    let root = tempfile::tempdir().unwrap();
    let owner = SharedDevices::new(root.path(), Uuid::new_v4());
    let other = SharedDevices::new(root.path(), Uuid::new_v4());
    let operation = OperationCancellation::with_devices(Some(owner));
    let cleanup = operation.clone();
    let signal = operation.signal().clone();
    operation.bind_native("mumu:root:0", Some(16384)).unwrap();
    cleanup.bind_native("mumu:root:0", Some(16384)).unwrap();
    assert!(cleanup.bind_device("another-device").is_err());

    signal.cancel();
    drop(operation);
    assert_eq!(cleanup.device().as_deref(), Some("mumu:root:0"));
    assert!(other.reserve_native("mumu:root:0", None).is_err());
    assert!(other.reserve_device("localhost:16384").is_err());
    drop(cleanup);
    assert!(other.reserve_native("mumu:root:0", Some(16384)).is_ok());
    assert!(signal.is_cancelled());
}
