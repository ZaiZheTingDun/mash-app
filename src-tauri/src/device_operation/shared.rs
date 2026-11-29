//! Leases for the ADB server and individual transports across Mash windows.
//! Lock files stay in place so closing one window cannot unlink a peer's lock.

use crate::storage::{open_lock_file, read_json_or_default, write_json_atomic};
use sha2::{Digest, Sha256};
use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Clone, Debug)]
pub(super) struct SharedDevices {
    app_data: PathBuf,
    profile: Uuid,
}

impl SharedDevices {
    pub(super) fn new(app_data: &Path, profile: Uuid) -> Self {
        Self {
            app_data: app_data.into(),
            profile,
        }
    }

    fn adb_server_file(&self) -> Result<File, String> {
        open_lock_file(&self.app_data.join("device-locks/adb-server.lock"))
            .map_err(|error| format!("打开 ADB 操作锁失败：{error}"))
    }

    pub(super) fn reserve_adb_restart(&self) -> Result<File, String> {
        let lock = self.adb_server_file()?;
        match lock.try_lock() {
            Ok(()) => Ok(lock),
            Err(TryLockError::WouldBlock) => {
                Err("Mash 正在使用 ADB 设备，请先停止相关任务再重置连接".into())
            }
            Err(TryLockError::Error(error)) => Err(format!("锁定 ADB 操作失败：{error}")),
        }
    }

    pub(super) fn reserve_device(&self, serial: &str) -> Result<SharedDeviceLease, String> {
        let adb_server = self.adb_server_file()?;
        match adb_server.try_lock_shared() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Err("ADB 连接正在重置，请稍后重试".into()),
            Err(TryLockError::Error(error)) => return Err(format!("锁定 ADB 操作失败：{error}")),
        }

        let key = format!("{:x}", Sha256::digest(serial.as_bytes()));
        let directory = self.app_data.join("device-locks");
        let lock = open_lock_file(&directory.join(format!("{key}.lock")))
            .map_err(|error| format!("打开设备操作锁失败：{error}"))?;
        let owner_path = directory.join(format!("{key}.json"));
        match lock.try_lock() {
            Ok(()) => {
                if let Err(error) = write_json_atomic(&owner_path, &self.profile, "设备占用信息")
                {
                    eprintln!("[device-lock] {error}");
                }
                Ok(SharedDeviceLease {
                    owner_path,
                    _device: lock,
                    _adb_server: adb_server,
                })
            }
            Err(TryLockError::WouldBlock) => {
                let owner = read_json_or_default::<Option<Uuid>>(&owner_path, "设备占用信息")
                    .ok()
                    .flatten()
                    .and_then(|id| crate::profiles::stored_name(&self.app_data, id));
                Err(owner
                    .map(|name| format!("ADB 设备 {serial} 正由账号配置「{name}」使用"))
                    .unwrap_or_else(|| format!("ADB 设备 {serial} 正由另一个账号窗口使用")))
            }
            Err(TryLockError::Error(error)) => Err(format!("锁定设备操作失败：{error}")),
        }
    }
}

#[derive(Debug)]
pub(super) struct SharedDeviceLease {
    owner_path: PathBuf,
    _device: File,
    _adb_server: File,
}

impl Drop for SharedDeviceLease {
    fn drop(&mut self) {
        // Metadata is advisory. Delete it while the transport is still locked.
        let _ = fs::remove_file(&self.owner_path);
    }
}
