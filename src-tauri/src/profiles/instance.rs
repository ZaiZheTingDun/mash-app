//! Acknowledged launch requests shared by desktop instances.

use super::windows::{open_requested, report_open_error, try_claim, WINDOW_CLOSING};
use crate::storage::write_json_atomic;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tauri::Manager;
use uuid::Uuid;

pub(crate) const APPLICATION_INSTANCE_DIR: &str = "desktop-instance";
const LAUNCH_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Deserialize, Serialize)]
struct OpenRequest {
    profile: Option<Uuid>,
}

pub(crate) struct ApplicationInstance {
    _lease: File,
    requests: PathBuf,
}

pub(crate) fn claim_application(
    root: &Path,
    profile: Option<Uuid>,
) -> Result<Option<ApplicationInstance>, String> {
    let directory = root.join(APPLICATION_INSTANCE_DIR);
    let requests = directory.join("open-requests");
    if let Some(lease) = try_claim(&directory)? {
        return Ok(Some(ApplicationInstance {
            _lease: lease,
            requests,
        }));
    }
    let pending = queue_request(&requests, profile)?;
    await_handoff(
        &directory,
        requests,
        &pending,
        Instant::now() + LAUNCH_TIMEOUT,
    )
}

fn queue_request(requests: &Path, profile: Option<Uuid>) -> Result<PathBuf, String> {
    let path = requests.join(format!("{}.json", Uuid::new_v4()));
    write_json_atomic(&path, &OpenRequest { profile }, "Mash 窗口请求")?;
    Ok(path)
}

fn remove_request(path: &Path) -> io::Result<bool> {
    match fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

fn await_handoff(
    directory: &Path,
    requests: PathBuf,
    pending: &Path,
    deadline: Instant,
) -> Result<Option<ApplicationInstance>, String> {
    let request_error = |error| format!("检查 Mash 窗口请求失败：{error}");
    loop {
        if !pending.try_exists().map_err(request_error)? {
            return Ok(None);
        }
        if let Some(lease) = try_claim(directory)? {
            // The previous owner exited without handling this request. The
            // caller will open its own profile during startup instead.
            let unhandled = remove_request(pending).map_err(request_error)?;
            return Ok(unhandled.then_some(ApplicationInstance {
                _lease: lease,
                requests,
            }));
        }
        if Instant::now() >= deadline {
            if !remove_request(pending).map_err(request_error)? {
                return Ok(None);
            }
            return Err("未能确认 Mash 窗口已打开，请检查现有窗口后重试".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn handle_open_requests(
    requests: &Path,
    mut open: impl FnMut(Option<Uuid>) -> Result<(), String>,
    mut report_error: impl FnMut(String),
) -> io::Result<()> {
    let entries = match fs::read_dir(requests) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json")
            || !entry.file_type()?.is_file()
        {
            continue;
        }
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        let result = serde_json::from_slice::<OpenRequest>(&bytes)
            .map_err(|error| format!("Mash 窗口请求格式无效：{error}"))
            .and_then(|request| open(request.profile));
        match result {
            Err(error) if error == WINDOW_CLOSING => continue,
            Err(error) => report_error(error),
            Ok(()) => {}
        }
        remove_request(&path)?;
    }
    Ok(())
}

pub(crate) fn watch_application(
    app: &tauri::AppHandle,
    instance: ApplicationInstance,
    root: PathBuf,
) {
    let requests = instance.requests.clone();
    app.manage(instance);
    let app = app.clone();
    let mut resources = super::shared_resources::ResourceChanges::new(root);
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_millis(500));
        loop {
            interval.tick().await;
            resources.refresh(&app);
            let app = app.clone();
            let requests = requests.clone();
            let _ = tauri::async_runtime::spawn_blocking(move || {
                if let Err(error) = handle_open_requests(
                    &requests,
                    |profile| open_requested(&app, profile),
                    |error| report_open_error(&app, error, |_| {}),
                ) {
                    eprintln!("[profile] 读取 Mash 窗口请求队列失败：{error}");
                }
            })
            .await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forwards_each_request_and_acknowledges_after_the_window_is_open() {
        let root = tempfile::tempdir().unwrap();
        let owner = claim_application(root.path(), None).unwrap().unwrap();
        let first = Some(Uuid::new_v4());
        let second = Some(Uuid::new_v4());
        let a = queue_request(&owner.requests, first).unwrap();
        let b = queue_request(&owner.requests, second).unwrap();
        let mut opened = Vec::new();
        handle_open_requests(
            &owner.requests,
            |id| {
                assert!(if id == first { a.exists() } else { b.exists() });
                opened.push(id);
                Ok(())
            },
            |error| panic!("{error}"),
        )
        .unwrap();
        assert_eq!(opened.len(), 2);
        assert!(opened.contains(&first) && opened.contains(&second));
        let directory = root.path().join(APPLICATION_INSTANCE_DIR);
        assert!(
            await_handoff(&directory, owner.requests.clone(), &a, Instant::now())
                .unwrap()
                .is_none()
        );
        assert!(!b.exists());
    }

    #[test]
    fn launch_waiting_for_a_closing_window_takes_over_if_the_owner_exits() {
        let root = tempfile::tempdir().unwrap();
        let owner = claim_application(root.path(), None).unwrap().unwrap();
        let requester_root = root.path().to_owned();
        let next_profile = Some(Uuid::new_v4());
        let requester =
            std::thread::spawn(move || claim_application(&requester_root, next_profile));
        let deadline = Instant::now() + Duration::from_secs(3);
        let request = loop {
            let queued = fs::read_dir(&owner.requests)
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| entry.path())
                .find(|path| path.extension().is_some_and(|ext| ext == "json"));
            if let Some(path) = queued {
                break path;
            }
            assert!(Instant::now() < deadline, "secondary launch never queued");
            std::thread::sleep(Duration::from_millis(10));
        };
        handle_open_requests(
            &owner.requests,
            |id| {
                assert_eq!(id, next_profile);
                Err(WINDOW_CLOSING.into())
            },
            |error| panic!("{error}"),
        )
        .unwrap();
        assert!(request.exists());
        assert!(!requester.is_finished());
        owner._lease.unlock().unwrap();
        drop(owner);

        let owner = requester.join().unwrap().unwrap().unwrap();
        assert!(!request.exists());
        assert!(try_claim(owner.requests.parent().unwrap())
            .unwrap()
            .is_none());
    }
}
