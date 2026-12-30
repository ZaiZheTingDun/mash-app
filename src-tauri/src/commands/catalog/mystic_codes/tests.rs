use super::*;
use serde_json::json;

#[test]
fn mystic_code_skill_mode_distinguishes_target_none_and_order_change() {
    assert_eq!(
        mystic_code_skill_mode(&json!({
            "functions": [{ "funcTargetType": "ptOne" }, { "funcTargetType": "enemy" }]
        })),
        MysticCodeSkillMode::NeedsTarget
    );
    assert_eq!(
        mystic_code_skill_mode(&json!({
            "functions": [{ "funcTargetType": "enemy" }, { "funcTargetType": "self" }]
        })),
        MysticCodeSkillMode::NoTarget
    );
    assert_eq!(
        mystic_code_skill_mode(&json!({
            "functions": [{ "funcTargetType": "ptselectOneSub" }]
        })),
        MysticCodeSkillMode::OrderChange
    );
}

#[test]
fn mystic_code_catalog_exposes_master_figure_and_face_paths() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("470");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("mystic-code.json"),
        r#"{"name":"Test","skills":[]}"#,
    )
    .unwrap();
    for kind in ["figure", "face"] {
        for gender in ["female", "male"] {
            std::fs::write(dir.join(format!("master-{kind}-{gender}.png")), []).unwrap();
        }
    }

    let codes = load_mystic_codes_from_dir(temp.path(), crate::Server::Jp);
    assert_eq!(codes.len(), 1);
    assert_eq!(
        codes[0].master_figure_female_path.as_deref(),
        Some(dir.join("master-figure-female.png").to_str().unwrap())
    );
    assert_eq!(
        codes[0].master_figure_male_path.as_deref(),
        Some(dir.join("master-figure-male.png").to_str().unwrap())
    );
    assert_eq!(
        codes[0].master_face_female_path.as_deref(),
        Some(dir.join("master-face-female.png").to_str().unwrap())
    );
    assert_eq!(
        codes[0].master_face_male_path.as_deref(),
        Some(dir.join("master-face-male.png").to_str().unwrap())
    );
}

#[test]
fn shared_codes_keep_skill_identity_when_translations_are_missing_or_reordered() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("440");
    std::fs::create_dir(&dir).unwrap();
    let write = |name: &str, data: serde_json::Value| {
        std::fs::write(dir.join(name), data.to_string()).unwrap();
    };
    write(
        "mystic-code.json",
        json!({"name":"Original", "skills":[
            {"id":1, "name":"A", "functions":[{"funcTargetType":"ptselectOneSub"}]},
            {"id":2, "name":"B"}
        ]}),
    );
    write(
        "mystic-code-cn.json",
        json!({"name":"简体","skills":[{"id":1,"name":"换人"}]}),
    );
    let read = |server| load_mystic_codes_from_dir(root.path(), server).remove(0);
    for server in Server::ALL {
        let code = read(server);
        assert_eq!(code.id, 440);
        assert_eq!(code.name, "简体");
        assert_eq!(code.skills[1].name, "B");
    }
    write(
        "mystic-code-tw.json",
        json!({"name":"繁體","skills":[
            {"id":2,"name":"第二技"}, {"id":1,"name":"  "}, {"id":3,"name":"extra"}
        ]}),
    );
    let code = read(Server::Tw);
    assert_eq!(code.name, "繁體");
    assert_eq!(code.skills.len(), 2);
    assert_eq!(code.skills[0].name, "换人");
    assert_eq!(
        code.skills[0].targeting_mode,
        MysticCodeSkillMode::OrderChange
    );
    assert_eq!(code.skills[1].name, "第二技");
    assert_eq!(read(Server::Cn).name, "简体");
}
