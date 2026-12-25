use super::*;
use crate::runner::SKILL_SELECTION_CLOSE_BUTTON_TEMPLATE;
use std::collections::HashSet;

#[test]
fn tauri_bundle_resources_cover_template_subdirectories() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let config_path = manifest_dir.join("tauri.conf.json");
    let config: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&config_path).unwrap()).unwrap();
    let resources: HashSet<String> = config["bundle"]["resources"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();

    assert!(
        resources.contains("resources/servers/shared/cv.json"),
        "missing Tauri bundle resource for shared cv.json"
    );
    assert!(
        resources.contains("resources/servers/shared/templates/*"),
        "missing Tauri bundle resource glob for shared templates"
    );
    for entry in fs::read_dir(manifest_dir.join("resources/servers/shared/templates")).unwrap() {
        let entry = entry.unwrap();
        if !entry.file_type().unwrap().is_dir() {
            continue;
        }
        let dir_name = entry.file_name().to_string_lossy().into_owned();
        let glob = format!("resources/servers/shared/templates/{dir_name}/*");
        assert!(
            resources.contains(&glob),
            "missing Tauri bundle resource glob for {glob}"
        );
    }
    assert!(
        !resources
            .iter()
            .any(|path| path.starts_with("src/resources/")),
        "catalog summaries must come from the installed resource pack"
    );
    assert!(
        resources.contains("resources/images/*"),
        "missing Tauri bundle resource glob for shared image assets"
    );

    for server in ["jp", "cn"] {
        let templates_dir = manifest_dir
            .join("resources")
            .join("servers")
            .join(server)
            .join("templates");
        for entry in fs::read_dir(&templates_dir).unwrap() {
            let entry = entry.unwrap();
            if !entry.file_type().unwrap().is_dir() {
                continue;
            }
            let dir_name = entry.file_name().to_string_lossy().into_owned();
            let glob = format!("resources/servers/{server}/templates/{dir_name}/*");
            assert!(
                resources.contains(&glob),
                "missing Tauri bundle resource glob for {glob}"
            );
        }
    }
}

#[test]
fn shared_template_references_resolve_to_bundled_files() {
    fn collect_shared_template_keys(value: &serde_json::Value, keys: &mut HashSet<String>) {
        match value {
            serde_json::Value::Array(values) => {
                for value in values {
                    collect_shared_template_keys(value, keys);
                }
            }
            serde_json::Value::Object(values) => {
                if let Some(template) = values.get("template").and_then(|value| value.as_str()) {
                    if template.starts_with("shared/") {
                        keys.insert(template.to_string());
                    }
                }
                for value in values.values() {
                    collect_shared_template_keys(value, keys);
                }
            }
            _ => {}
        }
    }

    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let shared_resources = manifest_dir
        .join("resources")
        .join("servers")
        .join("shared");
    let config: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(shared_resources.join("cv.json")).unwrap())
            .unwrap();
    let mut keys = HashSet::new();
    collect_shared_template_keys(&config, &mut keys);
    keys.extend([SKILL_SELECTION_CLOSE_BUTTON_TEMPLATE.to_string()]);

    for key in keys {
        let relative = key
            .strip_prefix("shared/")
            .expect("shared template key must use the shared/ prefix");
        let path = shared_resources
            .join("templates")
            .join(format!("{relative}.png"));
        assert!(
            path.is_file(),
            "shared template key {key} does not resolve to {}",
            path.display()
        );
    }
}

#[test]
fn shared_cv_defines_battle_close_button_elements() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let config_path = manifest_dir
        .join("resources")
        .join("servers")
        .join("shared")
        .join("cv.json");
    let config: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&config_path).unwrap()).unwrap();
    let elements = &config["screens"]["Battle"]["variants"]["main"]["elements"];

    assert_battle_close_button_element(
        &elements["skill_target_close_button"],
        0.822,
        0.161,
        0.074,
        0.1,
    );
    assert_battle_close_button_element(
        &elements["order_change_close_button"],
        0.918,
        0.138,
        0.074,
        0.1,
    );
    assert_battle_close_button_element(
        &elements["command_spell_close_button"],
        0.826,
        0.159,
        0.074,
        0.1,
    );
    assert_eq!(
        elements["attack_button"]["template"].as_str(),
        Some("shared/battle/button_attack")
    );
    assert_eq!(
        elements["battle_action_menu"]["template"].as_str(),
        Some("shared/battle/battle_action_menu")
    );
    assert_eq!(
        elements["battle_scene_anchor"]["template"].as_str(),
        Some("battle/text_battle_label")
    );
    let detect = &config["screens"]["Battle"]["detect"];
    assert_eq!(detect["template"].as_str(), Some("battle/screen_battle"));
    assert_close(detect["region"]["x"].as_f64().unwrap(), 0.589);
    assert_close(detect["region"]["y"].as_f64().unwrap(), 0.0);
    assert_close(detect["region"]["w"].as_f64().unwrap(), 0.103);
    assert_close(detect["region"]["h"].as_f64().unwrap(), 0.127);
    assert_close(detect["threshold"].as_f64().unwrap(), 0.8);
}

#[test]
fn shared_cv_defines_cannot_use_np_close_button() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let config_path = manifest_dir
        .join("resources")
        .join("servers")
        .join("shared")
        .join("cv.json");
    let config: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&config_path).unwrap()).unwrap();
    let element =
        &config["screens"]["Attack"]["variants"]["main"]["elements"]["cannot_use_np_close_button"];

    assert_battle_close_button_element(element, 0.741, 0.312, 0.074, 0.096);
}

#[test]
fn team_screens_share_detection_and_use_each_servers_button() {
    let servers = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/servers");
    let load = |server: &str| -> serde_json::Value {
        serde_json::from_slice(&fs::read(servers.join(server).join("cv.json")).unwrap()).unwrap()
    };
    let shared = load("shared");
    for (name, button) in [("TeamConfirm", "mission_start"), ("TeamChange", "confirm")] {
        let screen = &shared["screens"][name];
        assert_eq!(
            screen["detect"]["requiredTemplates"],
            serde_json::json!([{"element": "party_marker"}, {"element": button}])
        );
        assert_eq!(
            screen["variants"]["main"]["elements"]["party_marker"]["template"],
            "shared/screen_team_party"
        );
        for server in crate::Server::ALL {
            let config = load(server.dir_token());
            let screen = &config["screens"][name];
            assert!(screen.get("detect").is_none(), "{server} {name}");
            let element = &screen["variants"]["main"]["elements"][button];
            if server == crate::Server::Cn && name == "TeamConfirm" {
                assert_eq!(element["threshold"], 0.8);
                assert_eq!(
                    element["templateOptions"],
                    serde_json::json!([
                        {"template": "screen_team_confirm/button_mission_start"},
                        {"template": "screen_team_confirm/button_battle_start", "templateReferenceWidth": 1920}
                    ])
                );
            } else {
                assert!(element["template"].is_string(), "{server} {name}");
            }
        }
    }
}

#[test]
fn server_cv_inherits_battle_from_shared_config() {
    for server in ["jp", "cn"] {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let config_path = manifest_dir
            .join("resources")
            .join("servers")
            .join(server)
            .join("cv.json");
        let config: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&config_path).unwrap()).unwrap();
        let battle = config["screens"]["Battle"]
            .as_object()
            .expect("server Battle override should be an object");
        let variants = battle["variants"]
            .as_object()
            .expect("server Battle override should define variants");
        let main = variants["main"]
            .as_object()
            .expect("server Battle override should define main variant");
        let elements = main["elements"]
            .as_object()
            .expect("server Battle override should define elements");

        if server == "cn" {
            assert_eq!(battle.len(), 2);
            assert_eq!(
                battle["detect"],
                serde_json::json!({
                    "labelLuma": { "templateThreshold": 120, "minMean": 120 }
                }),
                "cn should inherit the shared battle template, region and threshold"
            );
        } else {
            assert_eq!(battle.len(), 1, "{server} should only customize variants");
        }
        assert_eq!(
            variants.len(),
            1,
            "{server} Battle override should only customize main variant"
        );
        assert_eq!(
            main.len(),
            1,
            "{server} Battle override should only customize elements"
        );
        assert_eq!(
            elements.len(),
            1,
            "{server} Battle override should only customize battle_action_menu"
        );
        assert!(
            elements.contains_key("battle_action_menu"),
            "{server} Battle override should only customize battle_action_menu"
        );
    }
}

#[test]
fn cn_cv_overrides_battle_action_menu_probe() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let config_path = manifest_dir
        .join("resources")
        .join("servers")
        .join("cn")
        .join("cv.json");
    let config: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&config_path).unwrap()).unwrap();
    let element =
        &config["screens"]["Battle"]["variants"]["main"]["elements"]["battle_action_menu"];

    assert_eq!(
        element["template"].as_str(),
        Some("battle/battle_action_menu")
    );
    assert_close(element["region"]["x"].as_f64().unwrap(), 0.896);
    assert_close(element["region"]["y"].as_f64().unwrap(), 0.235);
    assert_close(element["region"]["w"].as_f64().unwrap(), 0.076);
    assert_close(element["region"]["h"].as_f64().unwrap(), 0.107);
    assert_close(element["threshold"].as_f64().unwrap(), 0.7);
}

#[test]
fn jp_cv_overrides_battle_action_menu_probe() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let config_path = manifest_dir
        .join("resources")
        .join("servers")
        .join("jp")
        .join("cv.json");
    let config: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&config_path).unwrap()).unwrap();
    let element =
        &config["screens"]["Battle"]["variants"]["main"]["elements"]["battle_action_menu"];

    assert_eq!(
        element["template"].as_str(),
        Some("battle/battle_action_menu")
    );
    assert_close(element["region"]["x"].as_f64().unwrap(), 0.896);
    assert_close(element["region"]["y"].as_f64().unwrap(), 0.235);
    assert_close(element["region"]["w"].as_f64().unwrap(), 0.076);
    assert_close(element["region"]["h"].as_f64().unwrap(), 0.107);
    assert_close(element["threshold"].as_f64().unwrap(), 0.7);
}

fn assert_battle_close_button_element(element: &serde_json::Value, x: f64, y: f64, w: f64, h: f64) {
    assert_eq!(
        element["template"].as_str(),
        Some("shared/battle/battle_close_button")
    );
    assert_close(element["region"]["x"].as_f64().unwrap(), x);
    assert_close(element["region"]["y"].as_f64().unwrap(), y);
    assert_close(element["region"]["w"].as_f64().unwrap(), w);
    assert_close(element["region"]["h"].as_f64().unwrap(), h);
}

fn assert_close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "expected {expected}, got {actual}"
    );
}
