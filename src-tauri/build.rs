mod build_support;

fn main() {
    let root = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    println!("cargo:rerun-if-changed=../sidecar/cv-code/mash_cv");
    build_support::stage_cv_code(
        &root.join("../sidecar/cv-code/mash_cv"),
        &root.join("resources/mash-cv-code/mash_cv"),
    )
    .expect("stage bundled mash-cv code");
    write_template_inventory();
    let mut attributes = tauri_build::Attributes::new();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
    {
        // tauri-build 2.7 links its resource only into app binaries. Link the
        // same Common Controls dependency into the test executable as well.
        // Upstream fix: https://github.com/tauri-apps/tauri/pull/16320
        const COMMON_CONTROLS: &str = "type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'";
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg=/MANIFESTUAC:NO");
        println!("cargo:rustc-link-arg=/MANIFESTDEPENDENCY:{COMMON_CONTROLS}");
        attributes = attributes
            .windows_attributes(tauri_build::WindowsAttributes::new_without_app_manifest());
    }
    tauri_build::try_build(attributes).expect("configure Tauri build");
}

fn write_template_inventory() {
    use std::{env, fs, path::Path};

    fn collect(root: &Path, directory: &Path, prefix: &str, keys: &mut Vec<String>) {
        for entry in fs::read_dir(directory).expect("read bundled template directory") {
            let path = entry.expect("read bundled template entry").path();
            if path.is_dir() {
                collect(root, &path, prefix, keys);
            } else if path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
            {
                let key = path
                    .strip_prefix(root)
                    .unwrap()
                    .with_extension("")
                    .to_string_lossy()
                    .replace('\\', "/");
                keys.push(format!("{prefix}/{key}"));
            }
        }
    }

    let manifest = env::var("CARGO_MANIFEST_DIR").unwrap();
    let root = Path::new(&manifest).join("resources/servers");
    println!("cargo:rerun-if-changed=resources/servers");
    let mut keys = Vec::new();
    for server in ["shared", "jp", "cn"] {
        let templates = root.join(server).join("templates");
        collect(&templates, &templates, server, &mut keys);
    }
    keys.sort();
    let output = env::var("OUT_DIR").unwrap();
    fs::write(
        Path::new(&output).join("template-keys.txt"),
        keys.join("\n"),
    )
    .expect("write bundled template inventory");
}
