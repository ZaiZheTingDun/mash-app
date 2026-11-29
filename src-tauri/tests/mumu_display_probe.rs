#![cfg(windows)]

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[test]
fn invalid_mumu_probe_exits_before_starting_the_application() {
    let directory = tempfile::tempdir().unwrap();
    let mut probe = Command::new(env!("CARGO_BIN_EXE_mash"))
        .arg("--mash-mumu-display-probe")
        .env("APPDATA", directory.path())
        .env("LOCALAPPDATA", directory.path())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while probe.try_wait().unwrap().is_none() {
        if Instant::now() >= deadline {
            let _ = probe.kill();
            let _ = probe.wait();
            panic!("MuMu probe did not exit");
        }
        std::thread::sleep(Duration::from_millis(10));
    }

    let output = probe.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("缺少 MuMu 安装目录"));
}
