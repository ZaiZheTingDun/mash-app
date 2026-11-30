use super::{windows, Profile, Profiles};
use crate::commands::projects::{new_project, read_projects_from_path, write_projects_to_path};
use crate::device_operation::{
    AutomationKind, CaptureSessionLease, DeviceOperation, DeviceOperationCoordinator,
    DeviceOperationLease,
};
use crate::models::GrandClass;
use crate::storage::write_json_atomic;
use crate::Server;
use serde::{Deserialize, Serialize};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use uuid::Uuid;

#[derive(Deserialize, Serialize)]
struct OperationResult {
    attempt: usize,
    result: Result<(), String>,
}

struct Worker {
    child: Child,
    reply: PathBuf,
}

impl Worker {
    fn start(root: &Path, profile: &Profile, serial: &str) -> Self {
        let child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "profiles::acceptance::profile_operation_worker",
                "--ignored",
            ])
            .env("MASH_PROFILE_TEST_ROOT", root)
            .env("MASH_PROFILE_TEST_ID", profile.id.to_string())
            .env("MASH_PROFILE_TEST_DEVICE", serial)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        Self {
            child,
            reply: reply_path(root, profile.id),
        }
    }

    fn send(&mut self, message: &str) {
        writeln!(self.child.stdin.as_mut().unwrap(), "{message}").unwrap();
    }

    fn received(&mut self, attempt: usize) -> Result<(), String> {
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            if let Ok(bytes) = std::fs::read(&self.reply) {
                let reply: OperationResult = serde_json::from_slice(&bytes).unwrap();
                if reply.attempt == attempt {
                    return reply.result;
                }
            }
            assert!(
                self.child.try_wait().unwrap().is_none(),
                "account process exited before replying"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("account process failed to respond");
    }

    fn finish(&mut self) {
        self.send("stop");
        assert!(self.child.wait().unwrap().success());
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

fn reply_path(root: &Path, id: Uuid) -> PathBuf {
    root.join(format!("operation-{id}.json"))
}

enum Operation {
    Automation { _lease: DeviceOperationLease },
    Capture { _lease: CaptureSessionLease },
}

fn reserve_operation(
    devices: &DeviceOperationCoordinator,
    serial: &str,
    capture: bool,
) -> Result<Operation, String> {
    let kind = if capture {
        DeviceOperation::StartPacketCapture
    } else {
        DeviceOperation::Automation(AutomationKind::Battle)
    };
    let lease = devices.reserve(kind)?;
    lease.bind_device(serial)?;
    if capture {
        Ok(Operation::Capture {
            _lease: lease.begin_capture_session()?,
        })
    } else {
        Ok(Operation::Automation { _lease: lease })
    }
}

#[test]
#[ignore = "child process for the account-window acceptance test"]
fn profile_operation_worker() {
    let root = PathBuf::from(std::env::var_os("MASH_PROFILE_TEST_ROOT").unwrap());
    let id = Uuid::parse_str(&std::env::var("MASH_PROFILE_TEST_ID").unwrap()).unwrap();
    let serial = std::env::var("MASH_PROFILE_TEST_DEVICE").unwrap();
    let profiles = Profiles::load(&root, "默认配置", Server::Jp).unwrap();
    let profile = profiles.find(id).unwrap();
    let original = profiles.default_profile().unwrap().id == id;
    let _window = windows::claim(&root, id).unwrap().unwrap();
    let data = profiles.data_root(id).unwrap().0;
    let teams = data.join("projects.json");
    if !original && !teams.exists() {
        let project = new_project(profile.name, false, GrandClass::default());
        write_projects_to_path(&teams, &[project]).unwrap();
    }
    let coordinator = DeviceOperationCoordinator::for_profile(&root, id);
    let mut attempt = 0;
    loop {
        attempt += 1;
        let run = reserve_operation(&coordinator, &serial, original);
        let reply = OperationResult {
            attempt,
            result: run.as_ref().map(|_| ()).map_err(Clone::clone),
        };
        write_json_atomic(&reply_path(&root, id), &reply, "test reply").unwrap();
        let mut message = String::new();
        std::io::stdin().lock().read_line(&mut message).unwrap();
        if message.trim() != "retry" {
            break;
        }
        drop(run);
    }
}

#[test]
fn two_cn_profiles_and_a_jp_profile_isolate_data_and_retry_device_ownership() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let teams = root.join("projects.json");
    write_projects_to_path(
        &teams,
        &[new_project("原有编队".into(), false, GrandClass::default())],
    )
    .unwrap();
    let profiles = Profiles::load(root, "国服主号", Server::Cn).unwrap();
    let first = profiles.default_profile().unwrap();
    let second = profiles.create("国服小号".into(), Server::Cn).unwrap();
    let third = profiles.create("日服".into(), Server::Jp).unwrap();

    let mut main_window = Worker::start(root, &first, "device-one");
    let mut second_window = Worker::start(root, &second, "device-two");
    main_window.received(1).unwrap();
    second_window.received(1).unwrap();
    let mut third_window = Worker::start(root, &third, "device-one");
    assert!(third_window.received(1).unwrap_err().contains("国服主号"));
    assert!(windows::claim(root, second.id).unwrap().is_none());

    let second_teams = profiles
        .data_root(second.id)
        .unwrap()
        .0
        .join("projects.json");
    let third_teams = profiles
        .data_root(third.id)
        .unwrap()
        .0
        .join("projects.json");
    assert_eq!(read_projects_from_path(&teams).unwrap()[0].name, "原有编队");
    assert_eq!(
        read_projects_from_path(&third_teams).unwrap()[0].name,
        "日服"
    );
    let second_team = read_projects_from_path(&second_teams).unwrap().remove(0);
    assert_eq!(second_team.name, "国服小号");

    main_window.finish();
    assert!(windows::claim(root, second.id).unwrap().is_none());
    third_window.send("retry");
    third_window.received(2).unwrap();
    third_window.finish();
    second_window.finish();

    let renamed = profiles.rename(second.id, "国服二号".into()).unwrap();
    std::fs::remove_file(reply_path(root, second.id)).unwrap();
    let mut reopened = Worker::start(root, &renamed, "device-two");
    reopened.received(1).unwrap();
    assert_eq!(
        read_projects_from_path(&second_teams).unwrap()[0].id,
        second_team.id
    );
    reopened.finish();
}
