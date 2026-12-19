use super::*;
use std::io::{BufRead, BufReader};
use std::net::TcpListener;
use std::thread;

fn get(
    response: &'static [u8],
    dest: &Path,
    cancel: &AtomicBool,
    events: &mut Vec<Progress>,
    stop: &str,
    size: Option<u64>,
) -> Result<(), String> {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/file", server.local_addr().unwrap());
    let worker = thread::spawn(move || {
        let (mut stream, _) = server.accept().unwrap();
        stream.set_nonblocking(false).unwrap();
        let mut lines = BufReader::new(&stream).lines().map(Result::unwrap);
        assert_eq!(lines.next().unwrap(), "GET /file HTTP/1.1");
        for line in lines {
            if line.is_empty() {
                break;
            }
        }
        stream.write_all(response).unwrap();
    });
    let sha256 = format!("{:x}", Sha256::digest(b"abc"));
    let item = Artifact {
        kind: "test",
        url: &url,
        destination: dest,
        sha256: &sha256,
        size,
        timeout: Some(Duration::from_secs(5)),
    };
    let result = item.download(
        &mut |event: Progress| {
            if event.phase == stop {
                cancel.store(true, Ordering::Relaxed);
            }
            events.push(event);
        },
        cancel,
    );
    worker.join().unwrap();
    result
}

const GOOD: &[u8] = b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nabc";
const UNKNOWN: &[u8] = b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\nabc";

#[test]
fn one_get_per_file_with_or_without_length() {
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("archive.zip");
    fs::write(&dest, b"old").unwrap();
    fs::write(dest.with_extension("zip.part"), b"stale").unwrap();
    for (response, total) in [(GOOD, Some(3)), (UNKNOWN, None)] {
        let mut events = vec![];
        get(
            response,
            &dest,
            &AtomicBool::new(false),
            &mut events,
            "",
            None,
        )
        .unwrap();
        assert_eq!(fs::read(&dest).unwrap(), b"abc");
        let phases: Vec<_> = events.iter().map(|e| e.phase).collect();
        assert_eq!(
            phases,
            [
                "connecting",
                "downloading",
                "downloading",
                "downloaded",
                "verifying"
            ]
        );
        assert_eq!(events[1].downloaded_bytes, 0);
        assert_eq!(events[2].downloaded_bytes, 3);
        assert_eq!(events[2].total_bytes, total);
        assert_eq!(events[2].eta_seconds, None);
        assert_eq!(events[3].downloaded_bytes, 3);
        assert_eq!(events[3].total_bytes, total);
        assert_eq!(events[3].bytes_per_second, None);
        assert_eq!(events[3].eta_seconds, None);
    }
}

#[test]
fn failed_or_cancelled_transfers_never_replace_previous_zip() {
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("archive.zip");
    fs::write(&dest, b"old").unwrap();
    for (response, stop, error) in [
        (
            &b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n"[..],
            "",
            "404",
        ),
        (
            b"HTTP/1.1 200 OK\r\nContent-Length: 20\r\n\r\nabc",
            "",
            "读取",
        ),
        (
            b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nbad",
            "",
            "sha256",
        ),
        (GOOD, "downloading", "已取消"),
        (GOOD, "verifying", "已取消"),
    ] {
        let err = get(
            response,
            &dest,
            &AtomicBool::new(false),
            &mut vec![],
            stop,
            None,
        )
        .unwrap_err();
        assert!(err.contains(error), "{err}");
        assert_eq!(fs::read(&dest).unwrap(), b"old");
        assert!(!dest.with_extension("zip.part").exists());
    }
    get(GOOD, &dest, &AtomicBool::new(false), &mut vec![], "", None).unwrap();
    assert_eq!(fs::read(&dest).unwrap(), b"abc");
}

#[test]
fn sampler_throttles_and_flushes_final_bytes_and_never_guesses_speed() {
    let mut time = [100, 250, 300, 300].into_iter();
    let data = vec![0; BLOCK * 3];
    let mut events = vec![];
    copy_response(
        &mut data.as_slice(),
        &mut std::io::sink(),
        &AtomicBool::new(false),
        "a",
        Some((BLOCK * 3) as u64),
        || Duration::from_millis(time.next().unwrap()),
        |p| events.push(p),
    )
    .unwrap();
    assert_eq!(events.len(), 3);
    assert_eq!(events[0].bytes_per_second, None);
    assert_eq!(events[1].downloaded_bytes, 2 * BLOCK as u64);
    assert_eq!(events[1].bytes_per_second, Some((BLOCK * 8) as f64));
    assert_eq!(events[1].eta_seconds, Some(1));
    assert_eq!(events[2].downloaded_bytes, 3 * BLOCK as u64);
    assert_eq!(
        Progress::sample("b", 1, Some(100), Duration::ZERO).eta_seconds,
        None
    );
}

#[test]
fn write_failures_and_cancel_after_read_do_not_count_unwritten_bytes() {
    let mut dest = &mut [0u8; 0][..];
    let mut events = vec![];
    let cancel = AtomicBool::new(false);
    let err = copy_response(
        &mut &b"abc"[..],
        &mut dest,
        &cancel,
        "a",
        None,
        || Duration::ZERO,
        |p| events.push(p),
    )
    .unwrap_err();
    assert!(err.contains("写入"));
    assert_eq!(events.len(), 1);
    struct Stop<'a>(&'a AtomicBool);
    impl Read for Stop<'_> {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            self.0.store(true, Ordering::Relaxed);
            Ok(1)
        }
    }
    let mut output = vec![];
    assert!(copy_response(
        &mut Stop(&cancel),
        &mut output,
        &cancel,
        "a",
        None,
        || Duration::ZERO,
        |_| {}
    )
    .unwrap_err()
    .contains("已取消"));
    assert!(output.is_empty());
}

#[test]
fn manifest_size_survives_unknown_length_and_events_are_best_effort() {
    let dir = tempfile::tempdir().unwrap();
    let mut events = vec![];
    get(
        UNKNOWN,
        &dir.path().join("base.zip"),
        &AtomicBool::new(false),
        &mut events,
        "",
        Some(3),
    )
    .unwrap();
    assert_eq!(events[1].total_bytes, Some(3));
    let completed = events.iter().find(|p| p.phase == "downloaded").unwrap();
    assert_eq!(completed.downloaded_bytes, 3);
    assert_eq!(completed.total_bytes, Some(3));
    let (send, recv) = std::sync::mpsc::channel();
    drop(recv);
    let mut sink = Vec::new();
    copy_response(
        &mut &b"abc"[..],
        &mut sink,
        &AtomicBool::new(false),
        "a",
        None,
        || Duration::ZERO,
        |p| {
            let _ = send.send(p);
        },
    )
    .unwrap();
    assert_eq!(sink, b"abc");
}

#[test]
fn cancellation_is_scoped_by_resource_and_profile() {
    let first = ResourceDownloadCancelState::default();
    let other = ResourceDownloadCancelState::default();
    first.cancel_assets();
    assert!(ensure_download_not_cancelled(&first.assets).is_err());
    assert!(ensure_download_not_cancelled(&first.runtime).is_ok());
    first.cancel_all();
    assert!(ensure_download_not_cancelled(&first.runtime).is_err());
    assert!(ensure_download_not_cancelled(&other.runtime).is_ok());
    assert!(ensure_download_not_cancelled(&other.assets).is_ok());
}

#[test]
fn event_shape_matches_both_webview_listeners() {
    assert_eq!(
        crate::commands::assets::ASSET_DOWNLOAD_PROGRESS_EVENT,
        "asset-download-progress"
    );
    assert_eq!(
        crate::commands::runtime::RUNTIME_DOWNLOAD_PROGRESS_EVENT,
        "runtime-download-progress"
    );
    assert_eq!(
        serde_json::to_value(Progress::stage("runtime", "verifying")).unwrap(),
        serde_json::json!({"kind":"runtime","phase":"verifying","downloadedBytes":0,"totalBytes":null,"bytesPerSecond":null,"etaSeconds":null})
    );
    let payload = serde_json::to_value(Progress::sample(
        "core",
        100,
        Some(350),
        Duration::from_secs(1),
    ))
    .unwrap();
    assert_eq!(payload["etaSeconds"], 3);
    assert_eq!(payload["bytesPerSecond"], 100.0);
}
