use super::*;
use crate::pinned_support::test_target;
use crate::screen::SidecarClient;
use serde_json::{json, Value};

fn response() -> Value {
    json!({"streamId":"s","frameId":123,"screen":"SupportSelect","rows":[
        {"previewPng":"image","masterName":"☆测试", "servantName":"梅林","npName":"永世隔绝的理想乡",
         "avatarPng":"avatar","classPng":"class","reference":{"master":"m","name":"n","np":"p","portrait":"f"}},
        {"previewPng":"cut","masterName":"","servantName":"","npName":"","avatarPng":"","classPng":"","reference":null}
    ]})
}

fn candidates() -> Candidates {
    let mut client = SidecarClient::scripted([response()]);
    let mut candidates = Candidates::default();
    for row in client.capture_support_candidates(None).unwrap() {
        candidates.push(row, None);
    }
    candidates
}

#[test]
fn pinned_support_capture_is_one_shot_scoped_to_team_and_window() {
    let pending = PendingCapture::default();
    let first = pending.begin("1", "request1".into());
    let second = pending.begin("2", "request2".into());
    assert!(pending.finish(&first, Ok(candidates())).is_err());
    let preview = pending.finish(&second, Ok(candidates())).unwrap();
    pending.discard("1", Some("request1"));
    pending.discard("2", Some("old"));
    let row = &preview.rows[0];
    assert!(row.selectable && !preview.rows[1].selectable);
    assert_eq!(row.master_name, "☆测试");
    let payload = serde_json::to_value(&preview).unwrap();
    assert!(payload["rows"][0].get("reference").is_none());
    assert!(payload["rows"][0].get("avatarPng").is_none());
    assert!(PendingCapture::default()
        .select("2", &second, &row.candidate_id)
        .is_err());
    assert!(pending.select("1", &second, &row.candidate_id).is_err());
    assert!(pending.select("2", &first, &row.candidate_id).is_err());
    assert!(pending
        .select("2", &second, &preview.rows[1].candidate_id)
        .is_err());
    let target = pending.select("2", &second, &row.candidate_id).unwrap();
    assert_eq!(target.preview_png, row.preview_png);
    assert_eq!(target.reference, response()["rows"][0]["reference"]);
    assert!(pending.select("2", &second, &row.candidate_id).is_err());
    let wire = serde_json::to_value(display(
        &target,
        &super::super::projects::new_project("1".into(), false, crate::GrandClass::Caster),
    ))
    .unwrap();
    assert_eq!(
        wire,
        json!({"avatarPng":"avatar","masterName":"☆测试","servantName":"梅林","servantId":null,"variantKey":null,
            "warning":"无法确认是否与配置一致，请检查技能和出卡"})
    );
}

#[test]
fn pinned_support_recapture_cancel_failure_and_server_switch_preserve_old_pin() {
    let pending = PendingCapture::default();
    let pins = PinnedSupports::default();
    let profile = Uuid::new_v4();
    let old = test_target();
    pins.replace(profile, "a".into(), old.clone());
    for server in [Server::Tw, Server::Jp] {
        assert!(require_cn(server).is_err());
        assert!(pins.get(profile, "a", server).is_none());
    }
    assert!(require_cn(Server::Cn).is_ok());
    let cancelled = pending.begin("a", "r".into());
    pending.discard("a", Some("r"));
    assert!(pending.finish(&cancelled, Ok(candidates())).is_err());
    let failed = pending.begin("a", "r2".into());
    assert!(pending.finish(&failed, Err("设备离线".into())).is_err());
    let switched = pending.begin("a", "r3".into());
    pending.clear();
    assert!(pending.finish(&switched, Ok(candidates())).is_err());
    assert!(Arc::ptr_eq(
        &pins.get(profile, "a", Server::Cn).unwrap(),
        &old
    ));
    assert_eq!(
        pins.get(profile, "a", Server::Cn).unwrap().preview_png,
        "original-row"
    );
    let replaced = pending.begin("a", "r4".into());
    let preview = pending.finish(&replaced, Ok(candidates())).unwrap();
    let target = pending
        .select("a", &replaced, &preview.rows[0].candidate_id)
        .unwrap();
    assert!(target.servant_id.is_none());
    pins.replace(profile, "a".into(), target);
    assert_eq!(
        pins.get(profile, "a", Server::Cn).unwrap().preview_png,
        "image"
    );
    pins.remove(profile, "a".into());
    assert!(pins.get(profile, "a", Server::Cn).is_none());
}

#[test]
fn pinned_support_protocol_reuses_images_across_sessions_and_keeps_errors_private() {
    let mut client = SidecarClient::scripted([
        json!({"screen":"Battle","rows":[]}),
        json!({"screen":"SupportSelect","rows":[]}),
        json!({"error":"secret-pixels"}),
        json!({"screen":"SupportSelect","rows":[{"previewPng":["secret-pixels"]}]}),
        response(),
        json!({"faceScores":[null,0.98],"classScores":[0.83]}),
    ]);
    for hint in ["助战选择页面", "调整游戏列表", "设备连接", "不完整"] {
        let Err(error) = client.capture_support_candidates(None) else {
            panic!("expected capture failure");
        };
        assert!(error.to_string().contains(hint));
        assert!(!error.to_string().contains("secret-pixels"));
    }
    let row = client
        .capture_support_candidates(Some(std::path::Path::new("support.png")))
        .unwrap()
        .remove(0);
    let scores = client
        .compare_pinned_support_assets(
            &row,
            &["1.png".into(), "2.png".into()],
            &["class.png".into()],
        )
        .unwrap();
    assert_eq!(scores.face_scores, vec![None, Some(0.98)]);
    assert_eq!(scores.class_scores, vec![Some(0.83)]);
    let requests = client.scripted_requests();
    assert_eq!(requests[4]["cmd"], "capture_support_candidates");
    assert_eq!(requests[4]["imagePath"], "support.png");
    assert_eq!(requests[5]["cmd"], "compare_pinned_support_assets");
    assert_eq!(requests[5]["avatarPng"], "avatar");
    assert_eq!(requests[5]["classPng"], "class");
    assert!(requests[5].get("previewPng").is_none());
    drop(client);
    let mut battle = SidecarClient::scripted([
        json!({"screen":"SupportSelect","streamId":"new","frameId":1,"rows":[]}),
    ]);
    battle
        .match_pinned_support(&row.reference.unwrap(), None)
        .unwrap();
    assert_eq!(
        battle.scripted_requests()[0]["reference"],
        response()["rows"][0]["reference"]
    );
    assert!(battle.scripted_requests()[0].get("previewPng").is_none());
}

#[test]
fn repeated_picks_release_old_images_even_without_ocr() {
    let pending = PendingCapture::default();
    let pins = PinnedSupports::default();
    let profile = Uuid::new_v4();
    for _ in 0..50 {
        let id = pending.begin("team", Uuid::new_v4().to_string());
        let mut batch = candidates();
        let other = Arc::downgrade(batch.targets.values().next().unwrap());
        batch.push(
            serde_json::from_value(json!({
                "previewPng":"row",
                "avatarPng":"selected",
                "reference":{"master":"m","name":"n","np":"p","portrait":"f"}
            }))
            .unwrap(),
            None,
        );
        let preview = pending.finish(&id, Ok(batch)).unwrap();
        let row = &preview.rows[2];
        assert!(row.selectable && row.master_name.is_empty() && row.servant_name.is_empty());
        let target = pending.select("team", &id, &row.candidate_id).unwrap();
        assert_eq!(target.avatar_png, "selected");
        assert_eq!(target.preview_png, "row");
        assert!(other.upgrade().is_none());
        let previous = pins
            .get(profile, "team", Server::Cn)
            .map(|p| Arc::downgrade(&p));
        pins.replace(profile, "team".into(), target);
        assert!(previous.and_then(|p| p.upgrade()).is_none());
    }
}
