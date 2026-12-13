use super::*;
use std::collections::HashSet;

#[test]
fn portrait_preferences_prioritize_global_selection_and_sort_numerically() {
    let tmp = tempfile::tempdir().unwrap();
    for name in [
        "narrow_servant_10.png",
        "narrow_servant_2.png",
        "narrow_servant_800170.png",
    ] {
        fs::write(tmp.path().join(name), b"png").unwrap();
    }

    let ids = list_portraits_in(tmp.path())
        .into_iter()
        .map(|(id, _)| id)
        .collect::<Vec<_>>();
    assert_eq!(ids, vec![2, 10, 800170]);
    assert_eq!(
        pick_portrait_with_preferences_in(tmp.path(), Some(2), Some(800170))
            .unwrap()
            .file_name()
            .unwrap(),
        "narrow_servant_2.png"
    );
}

#[test]
fn portrait_preferences_are_limited_to_the_servant_variant_collection() {
    let catalog_servants = servants_data().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    for id in [1, 2, 3, 4, 4_000_130] {
        fs::write(
            tmp.path().join(format!("narrow_servant_{id}.png")),
            b"portrait",
        )
        .unwrap();
        fs::write(tmp.path().join(format!("face_servant_{id}.png")), b"face").unwrap();
    }
    let olga = catalog_servants
        .iter()
        .find(|servant| servant.variant_key == "444:1")
        .unwrap();

    assert_eq!(olga.portrait_ids, vec![1, 2, 4_000_130]);
    assert_eq!(
        list_portraits_for_ids_in(tmp.path(), &olga.portrait_ids)
            .into_iter()
            .map(|(id, _)| id)
            .collect::<Vec<_>>(),
        vec![1, 2, 4_000_130]
    );
    assert!(!portrait_id_is_allowed(&olga.portrait_ids, 3));
    assert_eq!(
        pick_portrait_for_ids_with_preferences_in(
            tmp.path(),
            Some(3),
            olga.face_id,
            &olga.portrait_ids,
        )
        .unwrap()
        .file_name()
        .unwrap(),
        "narrow_servant_1.png"
    );
    assert_eq!(
        pick_face_for_ids_with_preferences_in(
            tmp.path(),
            Some(2),
            olga.face_id,
            &olga.portrait_ids,
        )
        .unwrap()
        .file_name()
        .unwrap(),
        "face_servant_2.png"
    );
}

// --- pick_portrait_in ----------------------------------------------

#[test]
fn pick_portrait_in_returns_none_for_missing_dir() {
    let tmp = tempfile::tempdir().unwrap();
    let missing = tmp.path().join("does-not-exist");
    assert!(pick_portrait_in(&missing).is_none());
}

#[test]
fn pick_portrait_in_returns_none_when_only_face_and_card_files_present() {
    // Mirrors the real `assets/servants/1/` layout for servants that
    // haven't had a `narrow_servant_*.png` portrait dropped in yet —
    // face and card art exist but they aren't full-body portraits
    // and must not be served as one.
    let tmp = tempfile::tempdir().unwrap();
    for name in ["face_servant_1.png", "card_servant_1.png", "servant.json"] {
        fs::write(tmp.path().join(name), b"").unwrap();
    }
    assert!(pick_portrait_in(tmp.path()).is_none());
}

#[test]
fn pick_portrait_in_picks_first_numeric_stage() {
    let tmp = tempfile::tempdir().unwrap();
    for name in [
        "narrow_servant_3.png",
        "narrow_servant_4.png",
        "narrow_servant_1.png",
        "narrow_servant_10.png",
        "narrow_servant_invalid.png",
    ] {
        fs::write(tmp.path().join(name), b"").unwrap();
    }
    let picked = pick_portrait_in(tmp.path()).expect("expected a match");
    assert_eq!(
        picked.file_name().and_then(|n| n.to_str()),
        Some("narrow_servant_1.png")
    );
}

#[test]
fn pick_portrait_by_id_in_prefers_exact_variant_asset() {
    let tmp = tempfile::tempdir().unwrap();
    for name in ["narrow_servant_4.png", "narrow_servant_800170.png"] {
        fs::write(tmp.path().join(name), b"").unwrap();
    }
    let picked = pick_portrait_by_id_in(tmp.path(), 800170).expect("expected a match");
    assert_eq!(
        picked.file_name().and_then(|n| n.to_str()),
        Some("narrow_servant_800170.png")
    );
    assert!(pick_portrait_by_id_in(tmp.path(), 800151).is_none());
}

#[test]
fn pick_face_in_picks_first_numeric_stage() {
    let tmp = tempfile::tempdir().unwrap();
    for name in [
        "face_servant_1.png",
        "face_servant_4.png",
        "narrow_servant_4.png",
    ] {
        fs::write(tmp.path().join(name), b"").unwrap();
    }
    let picked = pick_face_in(tmp.path()).expect("expected a face match");
    assert_eq!(
        picked.file_name().and_then(|n| n.to_str()),
        Some("face_servant_1.png")
    );
}

#[test]
fn pick_faces_desc_in_returns_all_faces_high_to_low() {
    let tmp = tempfile::tempdir().unwrap();
    for name in [
        "face_servant_1.png",
        "face_servant_10.png",
        "face_servant_4.png",
        "narrow_servant_4.png",
    ] {
        fs::write(tmp.path().join(name), b"").unwrap();
    }
    let picked = pick_faces_desc_in(tmp.path());
    let names: Vec<_> = picked
        .iter()
        .filter_map(|p| p.file_name().and_then(|n| n.to_str()))
        .collect();
    assert_eq!(
        names,
        vec![
            "face_servant_10.png",
            "face_servant_4.png",
            "face_servant_1.png"
        ]
    );
}

#[test]
fn preferred_cn_name_prefers_server_alias() {
    let renamed = serde_json::json!({
        "name_cn": "美杜莎",
        "name_cn_server": "歌果",
    });
    assert_eq!(preferred_cn_name(&renamed).as_deref(), Some("歌果"));

    let blank_alias = serde_json::json!({
        "name_cn": "美杜莎",
        "name_cn_server": "   ",
    });
    assert_eq!(preferred_cn_name(&blank_alias).as_deref(), Some("美杜莎"));
}

#[test]
fn first_np_name_prefers_server_cn_then_cn_then_legacy_name() {
    let server = serde_json::json!({
        "noble_phantasms": [{
            "name_cn_server": "国服宝具名",
            "name_cn": "普通中文宝具名",
            "name": "Legacy"
        }]
    });
    assert_eq!(first_np_name(&server).as_deref(), Some("国服宝具名"));

    let flat = serde_json::json!({
        "noble_phantasms": [{ "name_cn": "流星一条", "name": "Stella" }]
    });
    assert_eq!(first_np_name(&flat).as_deref(), Some("流星一条"));

    let fallback = serde_json::json!({
        "noble_phantasms": [{ "name": "Stella" }]
    });
    assert_eq!(first_np_name(&fallback).as_deref(), Some("Stella"));
}

#[test]
fn servants_data_preserves_atlas_id_without_changing_wire_identity() {
    let catalog_servants = servants_data().unwrap();
    let servant = catalog_servants
        .iter()
        .find(|servant| servant.id == 2)
        .unwrap();
    assert_eq!(servant.atlas_id, 100100);
    let wire = serde_json::to_value(servant).unwrap();
    assert_eq!(wire["id"], 2);
    assert!(wire.get("atlasId").is_none());
    assert!(wire.get("atlas_id").is_none());
}

#[test]
fn servants_data_expands_variants_with_last_cn_np_and_face_id() {
    let catalog_servants = servants_data().unwrap();
    let mash_variants: Vec<&ServantInfo> = catalog_servants.iter().filter(|s| s.id == 1).collect();
    assert_eq!(mash_variants.len(), 3);
    assert_eq!(mash_variants[0].variant_key, "1:1");
    assert_eq!(mash_variants[0].face_id, Some(800170));
    assert_eq!(
        mash_variants[0].noble_phantasm_name.as_deref(),
        Some("已然遥远的理想之城")
    );
    assert_eq!(mash_variants[1].face_id, Some(800151));
    assert_eq!(
        mash_variants[1].noble_phantasm_name.as_deref(),
        Some("依然存在的梦想之城")
    );
}

#[test]
fn servants_data_uses_variant_face_id_to_select_overwrite_name() {
    let catalog_servants = servants_data().unwrap();
    let olga_variants: Vec<&ServantInfo> =
        catalog_servants.iter().filter(|s| s.id == 444).collect();
    assert_eq!(olga_variants.len(), 2);

    assert_eq!(olga_variants[0].variant_key, "444:1");
    assert_eq!(olga_variants[0].face_id, Some(4000130));
    assert_eq!(olga_variants[0].name_cn, "Ｕ－奥尔加玛丽");
    assert_eq!(olga_variants[0].name_jp, "Ｕ－オルガマリー");

    assert_eq!(olga_variants[1].variant_key, "444:2");
    assert_eq!(olga_variants[1].face_id, Some(4));
    assert_eq!(olga_variants[1].name_cn, "奥尔加玛丽·阿尼姆斯菲亚");
    assert_eq!(olga_variants[1].name_jp, "オルガマリー・アニムスフィア");
}

#[test]
fn servants_data_includes_latest_cn_catalog_updates() {
    let catalog_servants = servants_data().unwrap();
    let indra = catalog_servants.iter().find(|s| s.id == 442).unwrap();
    assert_eq!(indra.name_cn, "因陀罗");
    assert_eq!(indra.noble_phantasm_name.as_deref(), Some("神之雷"));

    let ascalaphus = catalog_servants.iter().find(|s| s.id == 471).unwrap();
    assert_eq!(ascalaphus.name_jp, "アスカラポス＝アケローン");
    assert_eq!(
        ascalaphus.noble_phantasm_name.as_deref(),
        Some("飲み込み来たれ、冥府の河")
    );
}

#[test]
fn selectable_servants_use_catalog_type_and_group_playable_beasts() {
    let servants = selectable_servants_data().unwrap();

    for id in [83, 149, 151, 152, 168, 240, 333, 411, 412, 436, 443, 460] {
        assert!(
            servants.iter().all(|servant| servant.id != id),
            "non-selectable servant {id} leaked into the picker catalog"
        );
    }

    assert!(
        servants.iter().any(|servant| servant.id == 1),
        "the heroine type used by Mash must remain selectable"
    );
    assert!(
        servants.iter().any(|servant| servant.id == 377),
        "the playable Beast class must remain selectable"
    );
    assert!(
        servants.iter().any(|servant| servant.id == 417),
        "the playable BeastEresh class must remain selectable"
    );
    let u_olga = servants
        .iter()
        .find(|servant| servant.id == 444)
        .expect("the normal U-Olga entry must remain selectable");
    assert_eq!(u_olga.class, "Beast");
}

// --- pick_ce_card_in -----------------------------------------------

#[test]
fn pick_ce_card_in_returns_none_when_directory_missing() {
    let tmp = tempfile::tempdir().unwrap();
    // No `123/` subdirectory ever created.
    assert!(pick_ce_card_in(tmp.path(), 123).is_none());
}

#[test]
fn pick_ce_card_in_returns_none_when_only_metadata_present() {
    // CE directories may exist with only `craft-essence.json` but
    // no `card_ce.png` if the asset hasn't been pulled yet — the
    // resolver must report `None` in that case so the frontend
    // renders the gray placeholder rather than a broken `<img>`.
    let tmp = tempfile::tempdir().unwrap();
    let ce_dir = tmp.path().join("42");
    fs::create_dir_all(&ce_dir).unwrap();
    fs::write(ce_dir.join("craft-essence.json"), b"{}").unwrap();
    assert!(pick_ce_card_in(tmp.path(), 42).is_none());
}

#[test]
fn pick_ce_card_in_returns_path_when_file_exists() {
    let tmp = tempfile::tempdir().unwrap();
    let ce_dir = tmp.path().join("42");
    fs::create_dir_all(&ce_dir).unwrap();
    let card = ce_dir.join("card_ce.png");
    fs::write(&card, b"fake png bytes").unwrap();
    let picked = pick_ce_card_in(tmp.path(), 42).expect("expected a match");
    assert_eq!(picked, card);
}

// --- craft_essences_data -------------------------------------------

#[test]
fn craft_essences_data_parses_and_has_unique_ids() {
    let ces = craft_essences_data().unwrap();
    assert!(
        !ces.is_empty(),
        "fixture craft_essences.json parsed to an empty list"
    );

    let mut seen: HashSet<u32> = HashSet::with_capacity(ces.len());
    for ce in ces.iter() {
        assert!(!ce.name.is_empty(), "CE id {} has an empty name", ce.id);
        assert!(
            seen.insert(ce.id),
            "duplicate CE id {} in craft_essences.json",
            ce.id
        );
    }
}

#[test]
fn craft_essences_data_uses_collection_no_and_cn_names() {
    let ces = craft_essences_data().unwrap();
    let ce_2234 = ces.iter().find(|ce| ce.id == 2234).unwrap();
    let ce_2235 = ces.iter().find(|ce| ce.id == 2235).unwrap();
    let ce_2236 = ces.iter().find(|ce| ce.id == 2236).unwrap();
    let ce_2237 = ces.iter().find(|ce| ce.id == 2237).unwrap();

    assert!(
        ces.iter().all(|ce| ce.id < 9000000),
        "CE ids exposed to the app must use collectionNo, not Atlas internal ids"
    );
    assert_eq!(ce_2234.name, "心愿之味");
    assert!(ce_2234.name_aliases.is_empty());
    assert_eq!(ce_2235.name, "龙之山地徒步");
    assert_eq!(ce_2236.name, "悠久的特洛伊");
    assert!(ce_2236.name_aliases.is_empty());
    assert_eq!(ce_2237.name, "去往大海");
    assert!(ce_2237.name_aliases.is_empty());

    let ce_2262 = ces.iter().find(|ce| ce.id == 2262).unwrap();
    assert_eq!(ce_2262.name, "太阳雨");
}

#[test]
fn craft_essences_data_exposes_rarity_and_picker_categories() {
    let ces = craft_essences_data().unwrap();
    let ce = |id| ces.iter().find(|ce| ce.id == id).unwrap();

    assert_eq!(ce(1).rarity, 1);
    assert_eq!(ce(1).category, CraftEssenceCategory::Normal);
    assert_eq!(ce(191).category, CraftEssenceCategory::Bond);
    assert_eq!(ce(80).category, CraftEssenceCategory::ManaExchange);
    // This entry has `flag: unknown`, so it verifies we classify from Atlas'
    // original `flags` rather than the flattened primary flag.
    assert_eq!(ce(1527).category, CraftEssenceCategory::ManaExchange);
    assert_eq!(ce(43).category, CraftEssenceCategory::Event);
    assert_eq!(ce(41).category, CraftEssenceCategory::EventReward);
    assert_eq!(ce(113).category, CraftEssenceCategory::Other);
}

#[test]
fn craft_essences_data_is_memoized_within_a_catalog_generation() {
    // Parallel asset imports invalidate the process-wide catalog. Only reads
    // from the same generation are required to share the allocation.
    loop {
        let generation = catalog_generation();
        let a = craft_essences_data().unwrap();
        let b = craft_essences_data().unwrap();
        if catalog_generation() == generation {
            assert!(std::sync::Arc::ptr_eq(&a, &b));
            break;
        }
    }
}
