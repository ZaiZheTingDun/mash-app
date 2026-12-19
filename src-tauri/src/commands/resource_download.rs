//! One online archive at a time. Version selection and installation belong to the caller.
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const BLOCK: usize = 64 * 1024;

#[derive(Default)]
pub(crate) struct ResourceDownloadCancelState {
    pub(crate) runtime: AtomicBool,
    pub(crate) assets: AtomicBool,
}

impl ResourceDownloadCancelState {
    pub fn cancel_assets(&self) {
        self.assets.store(true, Ordering::Relaxed);
    }
    pub fn cancel_all(&self) {
        self.runtime.store(true, Ordering::Relaxed);
        self.cancel_assets();
    }
}

pub(crate) fn ensure_download_not_cancelled(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        Err("下载已取消".into())
    } else {
        Ok(())
    }
}

#[derive(serde::Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Progress {
    pub kind: String,
    pub phase: &'static str,
    downloaded_bytes: u64,
    total_bytes: Option<u64>,
    bytes_per_second: Option<f64>,
    eta_seconds: Option<u64>,
}

impl Progress {
    pub fn stage(kind: &str, phase: &'static str) -> Self {
        Self {
            kind: kind.into(),
            phase,
            downloaded_bytes: 0,
            total_bytes: None,
            bytes_per_second: None,
            eta_seconds: None,
        }
    }

    fn sample(kind: &str, bytes: u64, total: Option<u64>, elapsed: Duration) -> Self {
        let speed = (bytes > 0 && !elapsed.is_zero()).then(|| bytes as f64 / elapsed.as_secs_f64());
        let eta_seconds = total.zip(speed).and_then(|(size, rate)| {
            (size > bytes).then(|| ((size - bytes) as f64 / rate).ceil() as u64)
        });
        Self {
            downloaded_bytes: bytes,
            total_bytes: total,
            bytes_per_second: speed,
            eta_seconds,
            ..Self::stage(kind, "downloading")
        }
    }
}

pub(crate) struct Artifact<'a> {
    pub kind: &'a str,
    pub url: &'a str,
    pub destination: &'a Path,
    pub sha256: &'a str,
    pub size: Option<u64>,
    pub timeout: Option<Duration>,
}

pub(crate) trait DownloadIo {
    fn emit(&mut self, event: Progress);

    fn stage(&mut self, kind: &str, phase: &'static str) {
        self.emit(Progress::stage(kind, phase));
    }

    // Fixtures replace only the response writer. The same file checks run in all cases.
    fn transfer(
        &mut self,
        item: &Artifact<'_>,
        file: &mut File,
        cancel: &AtomicBool,
    ) -> Result<(u64, Option<u64>), String> {
        let mut builder = reqwest::blocking::Client::builder();
        if let Some(timeout) = item.timeout {
            builder = builder.timeout(timeout);
        }
        let client = builder
            .build()
            .map_err(|e| format!("创建下载客户端失败: {e}"))?;
        ensure_download_not_cancelled(cancel)?;
        let mut response = client
            .get(item.url)
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(|e| format!("请求下载失败: {e}"))?;
        let total = item
            .size
            .or_else(|| response.content_length())
            .filter(|&n| n > 0);
        let start = Instant::now();
        let bytes = copy_response(
            &mut response,
            file,
            cancel,
            item.kind,
            total,
            || start.elapsed(),
            |p| self.emit(p),
        )?;
        Ok((bytes, total))
    }
}

impl<F: FnMut(Progress)> DownloadIo for F {
    fn emit(&mut self, event: Progress) {
        self(event);
    }
}

fn copy_response(
    source: &mut impl Read,
    sink: &mut impl Write,
    cancel: &AtomicBool,
    kind: &str,
    total: Option<u64>,
    mut elapsed: impl FnMut() -> Duration,
    mut emit: impl FnMut(Progress),
) -> Result<u64, String> {
    let mut buffer = [0; BLOCK];
    let (mut bytes, mut last_bytes, mut last) = (0, 0, Duration::ZERO);
    emit(Progress::sample(kind, 0, total, last));
    loop {
        ensure_download_not_cancelled(cancel)?;
        let count = source
            .read(&mut buffer)
            .map_err(|e| format!("读取下载流失败: {e}"))?;
        ensure_download_not_cancelled(cancel)?;
        if count == 0 {
            break;
        }
        sink.write_all(&buffer[..count])
            .map_err(|e| format!("写入下载文件失败: {e}"))?;
        bytes += count as u64;
        let now = elapsed();
        if now - last >= Duration::from_millis(250) {
            emit(Progress::sample(kind, bytes, total, now));
            last = now;
            last_bytes = bytes;
        }
    }
    if bytes != last_bytes {
        emit(Progress::sample(kind, bytes, total, elapsed()));
    }
    Ok(bytes)
}

impl Artifact<'_> {
    pub fn download(&self, io: &mut impl DownloadIo, cancel: &AtomicBool) -> Result<(), String> {
        ensure_download_not_cancelled(cancel)?;
        let path = self.destination;
        let parent = path.parent().ok_or("下载路径缺少父目录")?;
        fs::create_dir_all(parent).map_err(|e| format!("创建下载目录失败: {e}"))?;
        let partial = path.with_extension("zip.part");
        match fs::remove_file(&partial) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(format!("清理下载临时文件失败: {e}"))
            }
            _ => {}
        }
        let mut file = File::options()
            .write(true)
            .create_new(true)
            .open(&partial)
            .map_err(|e| format!("创建下载文件失败: {e}"))?;
        let result = (|| {
            io.stage(self.kind, "connecting");
            let (downloaded_bytes, total_bytes) = io.transfer(self, &mut file, cancel)?;
            file.flush().map_err(|e| format!("写入下载文件失败: {e}"))?;
            drop(file);
            ensure_download_not_cancelled(cancel)?;
            io.emit(Progress {
                downloaded_bytes,
                total_bytes,
                ..Progress::stage(self.kind, "downloaded")
            });
            io.stage(self.kind, "verifying");
            verify(&partial, self.sha256, self.size, cancel)?;
            ensure_download_not_cancelled(cancel)?;
            fs::rename(&partial, path).map_err(|e| format!("保存下载文件失败: {e}"))
        })();
        if let Err(error) = result {
            // The writer is closed even when transfer failed, including on Windows.
            let _ = fs::remove_file(partial);
            ensure_download_not_cancelled(cancel)?;
            return Err(format!("{}：{error}", self.kind));
        }
        Ok(())
    }
}

pub(crate) fn verify(
    path: &Path,
    expected: &str,
    size: Option<u64>,
    cancel: &AtomicBool,
) -> Result<(), String> {
    ensure_download_not_cancelled(cancel)?;
    if let Some(expected_size) = size {
        let actual = fs::metadata(path)
            .map_err(|e| format!("读取文件信息失败: {e}"))?
            .len();
        if actual != expected_size {
            return Err(format!(
                "大小不匹配，期望 {expected_size} bytes，实际 {actual} bytes"
            ));
        }
    }
    let actual = hash_file(path, cancel)?;
    if !actual.eq_ignore_ascii_case(expected) {
        return Err(format!("sha256 不匹配，期望 {expected}，实际 {actual}"));
    }
    Ok(())
}

pub(crate) fn sha256_file(path: &Path) -> Result<String, String> {
    hash_file(path, &AtomicBool::new(false))
}

fn hash_file(path: &Path, cancel: &AtomicBool) -> Result<String, String> {
    let mut file = File::open(path).map_err(|e| format!("打开文件失败: {e}"))?;
    let mut digest = Sha256::new();
    let mut buf = [0; BLOCK];
    loop {
        ensure_download_not_cancelled(cancel)?;
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("读取文件失败: {e}"))?;
        if n == 0 {
            break;
        }
        digest.update(&buf[..n]);
    }
    Ok(format!("{:x}", digest.finalize()))
}

#[cfg(test)]
mod tests;
