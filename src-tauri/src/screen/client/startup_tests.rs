use super::*;
use crate::Server;
use serde_json::json;
use std::{cell::RefCell, fs};

struct TestHost {
    root: tempfile::TempDir,
    version: Option<(u32, &'static str)>,
    calls: RefCell<Vec<&'static str>>,
}

impl TestHost {
    fn without_catalog() -> Self {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("mash-cv"), []).unwrap();
        fs::create_dir_all(root.path().join("code/mash_cv")).unwrap();
        fs::create_dir(root.path().join("models")).unwrap();
        Self {
            root,
            version: Some((13, "13.6")),
            calls: RefCell::default(),
        }
    }

    fn new() -> Self {
        let host = Self::without_catalog();
        fs::write(host.root.path().join("servants.json"), "[]").unwrap();
        host
    }

    fn resource(&self, name: &'static str) -> PathBuf {
        self.calls.borrow_mut().push(name);
        self.root.path().join(name)
    }
}

impl SidecarHost for TestHost {
    fn sidecar_exe(&self) -> Option<PathBuf> {
        Some(self.resource("mash-cv"))
    }

    fn sidecar_code_dir(&self) -> Option<PathBuf> {
        Some(self.resource("code"))
    }

    fn sidecar_models_dir(&self) -> Option<PathBuf> {
        Some(self.resource("models"))
    }

    fn servants_json_path(&self) -> Option<PathBuf> {
        Some(self.resource("servants.json"))
    }

    fn macos_version(&self) -> Option<MacOsVersion> {
        self.calls.borrow_mut().push("version");
        self.version.map(|(major, product)| MacOsVersion {
            major,
            product: product.into(),
        })
    }

    fn start_process(
        &self,
        exe: &Path,
        code_dir: &Path,
        models_dir: &Path,
        servants_json: &Path,
    ) -> Result<SidecarClient, String> {
        self.calls.borrow_mut().push("spawn");
        assert_eq!(exe, self.root.path().join("mash-cv"));
        assert_eq!(code_dir, self.root.path().join("code"));
        assert_eq!(models_dir, self.root.path().join("models"));
        assert_eq!(servants_json, self.root.path().join("servants.json"));
        Ok(SidecarClient::scripted([
            json!({"ok": true, "recognitionDiagnosticsVersion": 1}),
            json!({"ok": true}),
        ]))
    }
}

impl SidecarClient {
    pub(crate) fn spawn_on_old_macos(server: Server) -> Result<Self, String> {
        Self::spawn(&TestHost::new(), &[], &[], server)
    }

    pub(crate) fn spawn_without_catalog(server: Server) -> Result<Self, String> {
        Self::spawn(&TestHost::without_catalog(), &[], &[], server)
    }
}

#[test]
fn cv_startup_validates_the_last_resource_before_querying_macos() {
    let host = TestHost::without_catalog();
    let missing = host.root.path().join("servants.json");
    let error = SidecarClient::spawn(&host, &[], &[], Server::Cn)
        .err()
        .expect("missing catalog must stop startup");
    assert_eq!(
        error,
        format!("未找到从者元数据文件 ({})", missing.display())
    );
    assert_eq!(
        host.calls.take(),
        ["mash-cv", "code", "models", "servants.json"]
    );
}

#[test]
fn cv_startup_rechecks_before_spawn_and_pings_once_on_success() {
    let mut host = TestHost::new();
    for (major, product) in [(12, "12.7.6"), (13, "13.6")] {
        host.version = Some((major, product));
        let error = SidecarClient::spawn(&host, &[], &[], Server::Cn)
            .err()
            .expect("unsupported macOS must stop startup");
        assert_eq!(
            error,
            format!(
                "当前系统为 macOS {product}，CV 运行时需要 macOS 14 或更高版本。请升级系统后重试。"
            )
        );
        assert_eq!(crate::screen::sidecar_startup_user_message(&error), None);
        assert_eq!(
            host.calls.take(),
            ["mash-cv", "code", "models", "servants.json", "version"]
        );
    }

    for version in [Some((14, "14.0")), Some((27, "27.3")), None] {
        host.version = version;
        let client = SidecarClient::spawn(&host, &[], &[], Server::Cn).unwrap();
        assert_eq!(
            host.calls.take(),
            [
                "mash-cv",
                "code",
                "models",
                "servants.json",
                "version",
                "spawn"
            ]
        );
        assert_eq!(
            client.scripted_requests(),
            &[
                json!({"cmd":"ping"}),
                json!({"cmd":"set_server","server":"CN"})
            ]
        );
        assert!(client.diagnostic_supported);
    }
}
