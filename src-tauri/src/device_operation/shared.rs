//! Per-instance leases across Mash windows. Only Android operations lock the ADB server.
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

    #[cfg(test)]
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

        let normalized = serial
            .strip_prefix("localhost:")
            .map(|port| format!("127.0.0.1:{port}"));
        self.lock_device(normalized.as_deref().unwrap_or(serial), Some(adb_server))
    }

    pub(super) fn reserve_native(
        &self,
        key: &str,
        local_port: Option<u16>,
    ) -> Result<Vec<SharedDeviceLease>, String> {
        let mut leases = vec![self.lock_device(key, None)?];
        if let Some(port) = local_port {
            leases.push(self.lock_device(&format!("127.0.0.1:{port}"), None)?);
        }
        Ok(leases)
    }

    fn lock_device(
        &self,
        serial: &str,
        adb_server: Option<File>,
    ) -> Result<SharedDeviceLease, String> {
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
                    device_lock: lock,
                    adb_server_lock: adb_server,
                })
            }
            Err(TryLockError::WouldBlock) => {
                let owner = read_json_or_default::<Option<Uuid>>(&owner_path, "设备占用信息")
                    .ok()
                    .flatten()
                    .and_then(|id| crate::profiles::stored_name(&self.app_data, id));
                Err(owner
                    .map(|name| format!("设备 {serial} 正由账号配置「{name}」使用"))
                    .unwrap_or_else(|| format!("设备 {serial} 正由另一个账号窗口使用")))
            }
            Err(TryLockError::Error(error)) => Err(format!("锁定设备操作失败：{error}")),
        }
    }
}

#[derive(Debug)]
pub(super) struct SharedDeviceLease {
    owner_path: PathBuf,
    device_lock: File,
    adb_server_lock: Option<File>,
}

impl Drop for SharedDeviceLease {
    fn drop(&mut self) {
        // Metadata is advisory. Delete it while the transport is still locked.
        let _ = fs::remove_file(&self.owner_path);
        // A duplicate handle can outlive this lease, so release the locks explicitly.
        let _ = self.device_lock.unlock();
        if let Some(lock) = &self.adb_server_lock {
            let _ = lock.unlock();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_instance_excludes_other_profiles_without_reserving_adb() {
        let root = tempfile::tempdir().unwrap();
        let first = SharedDevices::new(root.path(), Uuid::new_v4());
        let second = SharedDevices::new(root.path(), Uuid::new_v4());
        let _native = first.reserve_native("mumu:root:0", Some(16384)).unwrap();
        assert!(second.reserve_native("mumu:root:0", Some(16384)).is_err());
        assert!(second.reserve_device("127.0.0.1:16384").is_err());
        assert!(second.reserve_device("localhost:16384").is_err());
        let _restart = second.reserve_adb_restart().unwrap();
        assert!(second.reserve_native("mumu:root:1", None).is_ok());
        assert!(second.reserve_device("emulator-5554").is_err());
    }
    #[test]
    fn dropping_the_device_lease_releases_locks_even_with_duplicate_handles() {
        let root = tempfile::tempdir().unwrap();
        let devices = SharedDevices::new(root.path(), Uuid::new_v4());
        let lease = devices.reserve_device("serial").unwrap();
        let device_handle = lease.device_lock.try_clone().unwrap();
        let adb_handle = lease.adb_server_lock.as_ref().unwrap().try_clone().unwrap();
        assert!(devices.reserve_device("serial").is_err());
        assert!(devices.reserve_adb_restart().is_err());

        drop(lease);

        assert!(devices.reserve_device("serial").is_ok());
        assert!(devices.reserve_adb_restart().is_ok());
        drop((device_handle, adb_handle));
    }
}
