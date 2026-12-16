//! Native instance discovery and runtime game binding. No Android transport.
use super::ConnectionPurpose;
use crate::platform::{instance_query, InstanceQuery};
use crate::screen::SidecarClient;
use base64::Engine;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

#[derive(Debug)]
pub(super) struct Instance {
    pub index: u32,
    pub name: String,
    pub running: bool,
    version: Option<String>,
    local_port: Option<u16>,
}

pub(super) fn parse_instances(value: Value) -> Result<Vec<Instance>, String> {
    let mut list = Vec::new();
    for (key, row) in value.as_object().ok_or("MuMu 实例列表格式错误")? {
        let Ok(index) = key.parse::<u32>() else {
            continue;
        };
        if row["index"]
            .as_str()
            .and_then(|s| s.parse().ok())
            .or_else(|| row["index"].as_u64())
            != Some(u64::from(index))
        {
            return Err("MuMu 实例编号不匹配".into());
        }
        let running = row["is_process_started"]
            .as_bool()
            .ok_or("MuMu 未返回实例运行状态")?
            && row["is_android_started"].as_bool().unwrap_or(false);
        list.push(Instance {
            index,
            name: row["name"].as_str().unwrap_or("MuMu").to_string(),
            running,
            // Optional lock alias only. Never connect to or probe the reported port.
            local_port: row["adb_port"]
                .as_u64()
                .and_then(|v| u16::try_from(v).ok())
                .or_else(|| row["adb_port"].as_str()?.parse().ok())
                .filter(|p| *p > 0),
            version: row["android_version"].as_str().map(str::to_owned),
        });
    }
    if list.is_empty() && value.get("errcode").is_some_and(|v| v != 0 && v != "0") {
        return Err("MuMu 实例查询失败".into());
    }
    list.sort_by_key(|vm| vm.index);
    Ok(list)
}

pub(super) fn instances(root: &Path) -> Result<Vec<Instance>, String> {
    parse_instances(instance_query(root, InstanceQuery::Instances)?)
}

fn game(root: &Path, index: u32) -> Result<Option<String>, String> {
    let apps = instance_query(root, InstanceQuery::Installed(index))?;
    let mut running = None;
    if apps.get("errcode").is_some_and(|v| v != 0 && v != "0") {
        return Err("MuMu 应用查询失败".into());
    }
    for package in apps.as_object().ok_or("MuMu 应用列表格式错误")?.keys() {
        let lower = package.to_ascii_lowercase();
        if !["fgo", "fatego", "fategrandorder"]
            .iter()
            .any(|key| lower.contains(key))
        {
            continue;
        }
        let info = instance_query(root, InstanceQuery::App(index, package))?;
        match info["state"].as_str() {
            Some("running") if running.is_none() => running = Some(package.clone()),
            Some("running") => return Err("检测到多个运行中的 FGO，请只保留一个后重试".into()),
            Some("stopped") => {}
            _ => return Err(format!("无法查询 MuMu 应用状态: {package}")),
        }
    }
    Ok(running)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Binding {
    root: PathBuf,
    pub vm_index: u32,
    version: Option<String>,
    local_port: Option<u16>,
    pub package_name: Option<String>,
    pub display_id: OnceLock<u32>,
}

impl Binding {
    pub(super) fn open(
        root: PathBuf,
        index: u32,
        purpose: ConnectionPurpose,
    ) -> Result<Self, String> {
        let vm = instances(&root)?
            .into_iter()
            .find(|i| i.index == index)
            .ok_or("MuMu 实例不存在，请重新选择")?;
        let binding = Self::for_instance(&root, &vm)?;
        if !matches!(purpose, ConnectionPurpose::Capture) && binding.package_name.is_none() {
            return Err("请先在所选 MuMu 实例中启动 FGO".into());
        }
        Ok(binding)
    }
    pub(super) fn for_instance(root: &Path, vm: &Instance) -> Result<Self, String> {
        if !vm.running {
            return Err("MuMu 实例未启动".into());
        }
        Ok(Self {
            root: root.to_owned(),
            vm_index: vm.index,
            version: vm.version.clone(),
            local_port: vm.local_port,
            package_name: game(root, vm.index)?,
            display_id: OnceLock::new(),
        })
    }
    pub(super) fn bound_to(&self, root: &Path, index: u32) -> bool {
        self.root == root && self.vm_index == index
    }
    pub(crate) fn same_target(&self, other: &Self) -> bool {
        self.root == other.root
            && self.vm_index == other.vm_index
            && self.package_name == other.package_name
            && self.version == other.version
    }
    pub(crate) fn params(&self) -> Value {
        json!({"source":"mumu","installPath":self.root,"vmIndex":self.vm_index,"androidVersion":self.version,"packageName":self.package_name})
    }

    pub(super) fn png(&self, app: &crate::ProfileApp) -> Result<Vec<u8>, String> {
        let data = preview_client(app)?.mumu_snapshot(self)?;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(data)
            .map_err(|e| e.to_string())?;
        if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err("MuMu 截图格式错误".into());
        }
        Ok(bytes)
    }
    fn screenshot(&self, app: &crate::ProfileApp) -> Result<PathBuf, String> {
        let bytes = self.png(app)?;
        let path = std::env::temp_dir().join(format!("mash-{}.png", uuid::Uuid::new_v4()));
        std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
        Ok(path)
    }
}

pub(super) fn preview_client(app: &crate::ProfileApp) -> Result<SidecarClient, String> {
    let server = *app.state::<Mutex<crate::Server>>().lock().unwrap();
    SidecarClient::spawn(app, &[], &[], server)
}

impl super::ConnectedDevice for Binding {
    fn frame_source(&self, _: &crate::ProfileApp) -> Result<super::FrameSource<'_>, String> {
        Ok(super::FrameSource::Mumu(self))
    }
    fn reserve(
        &self,
        operation: &crate::device_operation::OperationCancellation,
    ) -> Result<(), String> {
        let root = self.root.canonicalize().map_err(|e| e.to_string())?;
        operation.bind_native(
            &format!(
                "mumu:{}:{}",
                root.to_string_lossy().to_lowercase(),
                self.vm_index
            ),
            self.local_port,
        )
    }
    fn screenshot_png(&self, app: &crate::ProfileApp) -> Result<Vec<u8>, String> {
        self.png(app)
    }
    fn tap_session(&self, app: &crate::ProfileApp) -> Result<super::TapSession, String> {
        let mut client = preview_client(app)?;
        let size = client.start_mumu(self).map_err(|e| e.to_string())?;
        let (size, touch) = self.input(app, "lottery", &client, size)?;
        Ok(super::TapSession {
            size,
            touch,
            _stream: Some(client),
        })
    }
    fn matches_stream(&self, client: &SidecarClient) -> bool {
        client.matches_native(self)
    }
    fn input(
        &self,
        _: &crate::ProfileApp,
        _: &str,
        client: &SidecarClient,
        size: (u32, u32),
    ) -> Result<super::Input, String> {
        let control = client.native_control(self).ok_or("MuMu 触控通道不可用")?;
        Ok((size, crate::touch::build_native(control, size)))
    }
    fn screenshot_to_file(&self, app: &crate::ProfileApp) -> Result<PathBuf, String> {
        self.screenshot(app)
    }
    fn diagnostic_device_info(&self) -> Value {
        json!({"backend":"mumu","vmIndex":self.vm_index,"packageName":self.package_name,"androidVersion":self.version})
    }
    fn diagnostic_display_info(&self) -> Value {
        json!({"backend":"mumu","displayId":self.display_id.get()})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn game_binding() -> Binding {
        Binding {
            root: "MuMu".into(),
            vm_index: 2,
            package_name: Some("game".into()),
            version: None,
            local_port: None,
            display_id: OnceLock::new(),
        }
    }

    #[test]
    fn native_stream_binds_display_and_control_without_android_resources() {
        let mut client =
            SidecarClient::scripted([json!({"ok":true,"width":1920,"height":1080,"displayId":7,
            "control":{"version":1,"streamId":"native-1","source":"mumu"}})]);
        let binding = game_binding();
        assert_eq!(client.start_mumu(&binding).unwrap(), (1920, 1080));
        assert_eq!(binding.display_id.get(), Some(&7));
        assert_eq!(client.native_control(&binding).unwrap().source, "mumu");
        assert!(!client.can_reuse_stream(Some("emulator-5554"), 7));
        let request = &client.scripted_requests()[0];
        assert_eq!(request["cmd"], "start_mumu_stream");
        assert_eq!(request["vmIndex"], 2);
        for key in ["jarPath", "adbPath", "serial"] {
            assert!(request.get(key).is_none());
        }
        let mut other = game_binding();
        other.vm_index = 3;
        assert!(!client.matches_native(&other));
        assert!(client.native_control(&other).is_none());
    }

    #[test]
    fn failed_native_disconnect_discards_the_process_even_after_running_clears() {
        let mut client = SidecarClient::scripted([
            json!({"ok":true,"width":1920,"height":1080,"displayId":7,
            "control":{"version":1,"streamId":"native-1","source":"mumu"}}),
            json!({"ok":false,"running":false,"error":"SDK did not disconnect"}),
        ]);
        client.start_mumu(&game_binding()).unwrap();
        assert!(client.stop_stream().is_err());
        assert!(!client.is_healthy());
        assert_eq!(client.stream_size(), None);
    }

    #[test]
    fn missing_native_control_rejects_stream_instead_of_falling_back() {
        let mut client = SidecarClient::scripted([
            json!({"ok":true,"width":1920,"height":1080,"displayId":0}),
            json!({"ok":true}),
        ]);
        assert!(client.start_mumu(&game_binding()).is_err());
        assert_eq!(client.scripted_requests()[1]["cmd"], "stop_stream");
        assert!(client.stream_size().is_none());
    }

    #[test]
    fn manager_rows_keep_stopped_instances_and_reject_wrong_identity() {
        let rows = parse_instances(json!({"0":{"index":"0","is_process_started":false},
            "2":{"index":2,"is_process_started":true,"is_android_started":true,"name":"FGO","adb_port":"16384"}}))
        .unwrap();
        assert!(!rows[0].running);
        assert!(rows[1].running);
        assert_eq!(rows[1].local_port, Some(16384));
        assert!(parse_instances(json!({"2":{"index":3}})).is_err());
        assert!(parse_instances(json!({"errcode":1})).is_err());
    }
}
