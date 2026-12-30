use super::*;
use std::str::FromStr;

// --- Server enum --------------------------------------------------

#[test]
fn server_default_is_jp() {
    assert_eq!(Server::default(), Server::Jp);
}

#[test]
fn server_display_and_dir_token_match_serde() {
    for s in [Server::Jp, Server::Cn] {
        // Display + dir_token must agree with the serde tag (the
        // value the frontend sees) so JSON, file paths, and stderr
        // logs all line up.
        let serialized = serde_json::to_string(&s).unwrap();
        assert_eq!(serialized, format!("\"{}\"", s));
        assert_eq!(serialized.to_lowercase().trim_matches('"'), s.dir_token());
    }
}

#[test]
fn server_from_str_round_trips_both_cases() {
    // Persisted settings file stores `"JP"` / `"CN"`; defensive
    // lower / mixed-case parsing keeps a hand-edited file working.
    for (input, expected) in [
        ("JP", Server::Jp),
        ("jp", Server::Jp),
        ("Jp", Server::Jp),
        ("CN", Server::Cn),
        ("cn", Server::Cn),
    ] {
        assert_eq!(Server::from_str(input).unwrap(), expected, "input={input}");
    }
    assert!(Server::from_str("us").is_err());
}

#[test]
fn server_serde_uses_uppercase_tag() {
    let value: Server = serde_json::from_str("\"CN\"").unwrap();
    assert_eq!(value, Server::Cn);
    assert!(serde_json::from_str::<Server>("\"cn\"").is_err());
}

// --- Localization indices -----------------------------------------

#[test]
fn normalize_jp_key_strips_whitespace_and_nfkc_folds() {
    // Full-width vs. half-width digits should collapse to the
    // same key so JP→CN lookups don't miss on cosmetic
    // differences between mooncell and Atlas dumps.
    assert_eq!(normalize_jp_key("Ｌｖ１"), normalize_jp_key("Lv1"));
    // Stray spaces in the source data must not split the key.
    assert_eq!(
        normalize_jp_key("アルトリア ペンドラゴン"),
        normalize_jp_key("アルトリアペンドラゴン")
    );
}

#[test]
fn servant_jp_to_cn_index_maps_known_servant_name() {
    // Servant 2 = Altria Pendragon — the row exists in the
    // catalog fixture with both JP and CN names populated,
    // so the index must produce the CN
    // string.
    let idx = servant_jp_to_cn_index().unwrap();
    assert_eq!(
        idx.get(&normalize_jp_key("アルトリア・ペンドラゴン"))
            .map(|s| s.as_str()),
        Some("阿尔托莉雅·潘德拉贡")
    );
}

#[test]
fn servant_jp_to_cn_index_prefers_cn_server_alias() {
    let idx = servant_jp_to_cn_index().unwrap();
    assert_eq!(
        idx.get(&normalize_jp_key("メドゥーサ")).map(|s| s.as_str()),
        Some("歌果")
    );
}

#[test]
fn servants_data_exposes_overwrite_servant_names() {
    let catalog_servants = servants_data().unwrap();
    let jinako = catalog_servants.iter().find(|s| s.id == 244).unwrap();
    assert_eq!(jinako.name_cn, "吉娜可·加里吉利");
    assert!(jinako
        .over_write_servant_names
        .iter()
        .any(|alias| alias.ids == [1]
            && alias.name_cn.as_deref() == Some("伟大的石像神")
            && alias.name_jp.as_deref() == Some("大いなる石像神")));
}

#[test]
fn localized_servant_names_include_overwrite_aliases_by_server() {
    let cn_names = localized_servant_names_by_id(244, Server::Cn, "吉娜可·加里吉利");
    assert_eq!(
        cn_names.first().map(|s| s.as_str()),
        Some("吉娜可·加里吉利")
    );
    assert!(cn_names.iter().any(|name| name == "伟大的石像神"));
    assert!(!cn_names.iter().any(|name| name == "大いなる石像神"));

    let jp_names = localized_servant_names_by_id(244, Server::Jp, "ジナコ＝カリギリ");
    assert_eq!(
        jp_names.first().map(|s| s.as_str()),
        Some("ジナコ＝カリギリ")
    );
    assert!(jp_names.iter().any(|name| name == "大いなる石像神"));
    assert!(!jp_names.iter().any(|name| name == "伟大的石像神"));
}

#[test]
fn localized_servant_names_dedupe_primary_alias_overlap() {
    let names = localized_servant_names_by_id(244, Server::Cn, "伟大的石像神");
    assert_eq!(
        names
            .iter()
            .filter(|name| name.as_str() == "伟大的石像神")
            .count(),
        1
    );
}

#[test]
fn servant_variant_name_candidates_distinguish_olga_variants_by_server() {
    let cn = servant_variant_name_candidates(444, "444:1", Server::Cn).unwrap();
    assert_eq!(cn.target_name, "Ｕ－奥尔加玛丽");
    assert_eq!(cn.target_names, ["Ｕ－奥尔加玛丽"]);
    assert_eq!(cn.excluded_names, ["奥尔加玛丽·阿尼姆斯菲亚"]);
    assert_eq!(cn.np_names, ["既已过去的人理之终"]);
    assert!(!cn.shares_name_with_sibling);

    let jp = servant_variant_name_candidates(444, "444:1", Server::Jp).unwrap();
    assert_eq!(jp.target_name, "Ｕ－オルガマリー");
    assert_eq!(jp.target_names, ["Ｕ－オルガマリー"]);
    assert_eq!(jp.excluded_names, ["オルガマリー・アニムスフィア"]);
    assert_eq!(jp.np_names, ["すでに過ぎし人理の終"]);
    assert!(!jp.shares_name_with_sibling);

    let cn_alias = servant_variant_name_candidates(444, "444:2", Server::Cn).unwrap();
    assert_eq!(cn_alias.target_name, "奥尔加玛丽·阿尼姆斯菲亚");
    assert_eq!(cn_alias.target_names, ["奥尔加玛丽·阿尼姆斯菲亚"]);
    assert_eq!(cn_alias.excluded_names, ["Ｕ－奥尔加玛丽"]);
    assert!(cn_alias.np_names.is_empty());
    assert!(!cn_alias.shares_name_with_sibling);
}

#[test]
fn servant_variant_name_candidates_include_all_names_within_one_variant() {
    let cn = servant_variant_name_candidates(418, "418:1", Server::Cn).unwrap();
    assert_eq!(cn.target_name, "教教我吧！希耶尔老师");
    assert_eq!(
        cn.target_names,
        ["谜之代行者C.I.E.L", "教教我吧！希耶尔老师", "星之希耶尔"]
    );
    assert!(cn.excluded_names.is_empty());
    assert_eq!(cn.np_names, ["第七圣典·断罪死", "原理血戒·断头台"]);
    assert!(!cn.shares_name_with_sibling);

    let jp = servant_variant_name_candidates(418, "418:1", Server::Jp).unwrap();
    assert_eq!(jp.target_name, "教えて！シエル先生");
    assert_eq!(
        jp.target_names,
        ["謎の代行者C.I.E.L", "教えて！シエル先生", "スターシエル"]
    );
    assert!(jp.excluded_names.is_empty());
    assert_eq!(jp.np_names, ["第七聖典・断罪死", "原理血戒・断頭台"]);
    assert!(!jp.shares_name_with_sibling);
}

fn support_base(id: u32, server: Server) -> ServantMetadata {
    let catalog = servants_data_for_server(server).unwrap();
    let variants = catalog.iter().filter(|s| s.id == id);
    let first = variants.clone().next().unwrap();
    // The base details use the original name even if a costume supplies
    // the catalog's representative portrait and display name.
    let name = match server {
        Server::Cn => &first.recognition_names_cn,
        Server::Jp => &first.recognition_names_jp,
        Server::Tw => &first.recognition_names_tw,
    }[0]
    .clone();
    let np_names = variants
        .flat_map(|s| match server {
            Server::Cn => &s.recognition_np_names_cn,
            Server::Jp => &s.recognition_np_names_jp,
            Server::Tw => &s.recognition_np_names_tw,
        })
        .cloned()
        .collect();
    ServantMetadata {
        id,
        names: localized_servant_names_by_id(id, server, &name),
        name,
        excluded_names: Vec::new(),
        support_faces: SupportFaces::default(),
        np_names,
        require_np_match: false,
        class_name: first.class.replace(' ', "").to_ascii_lowercase(),
    }
}

fn support_assets(faces: &[(u32, u32)]) -> tempfile::TempDir {
    let assets = tempfile::tempdir().unwrap();
    for (id, stage) in faces {
        let dir = assets.path().join(id.to_string());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("face_servant_{stage}.png")), []).unwrap();
    }
    assets
}

#[test]
fn ambiguous_servant_names_include_overlapping_names_from_other_ids() {
    // Includes both directions of 尼莫 / 尼莫／诺亚 and the punctuation
    // removed by the sidecar in 贞德〔Alter〕 / 贞德·Alter·Santa·Lily.
    for (id, key) in [(296, Some("296:1")), (452, None), (141, None)] {
        let base = support_base(id, Server::Cn);
        let meta = support_servant_metadata(base, Server::Cn, key, None).unwrap();
        assert!(meta.require_np_match, "servant #{id}");
        assert!(meta.excluded_names.is_empty());
    }
}

#[test]
fn support_portraits_include_all_allowed_stages_even_without_np_or_competitors() {
    let assets = support_assets(&[(16, 1), (16, 4), (16, 99)]);
    for key in [None, Some("16:1")] {
        let mut base = support_base(16, Server::Cn);
        base.np_names.clear();
        let meta = support_servant_metadata(base, Server::Cn, key, Some(assets.path())).unwrap();
        if key.is_none() {
            assert!(meta.np_names.is_empty());
        }
        assert!(!meta.require_np_match);
        assert!(meta.support_faces.competitor_sizes.is_empty());
        assert!(meta.support_faces.variant.is_none());
        assert_eq!(
            meta.support_faces.expected,
            [
                assets.path().join("16/face_servant_4.png"),
                assets.path().join("16/face_servant_1.png"),
            ]
        );
    }
}

#[test]
fn bb_shared_np_keeps_exact_names_and_separates_competing_faces() {
    let assets = support_assets(&[(166, 1), (220, 1), (220, 2300240), (421, 3)]);
    for (server, short, dubai) in [
        (Server::Cn, "BB", ["ＢＢ迪拜", "ＢＢ宇宙", "黄金ＢＢ"]),
        (Server::Tw, "BB", ["ＢＢ杜拜", "ＢＢ宇宙", "黃金ＢＢ"]),
        (
            Server::Jp,
            "ＢＢ",
            ["ＢＢドバイ", "ＢＢコスモ", "ゴールデンＢＢ"],
        ),
    ] {
        for (id, sizes) in [(166, [2, 1]), (220, [1, 1]), (421, [1, 2])] {
            let key = format!("{id}:1");
            for variant in [None, Some(key.as_str())] {
                let base = support_base(id, server);
                let meta =
                    support_servant_metadata(base, server, variant, Some(assets.path())).unwrap();
                assert!(meta.require_np_match);
                if id == 421 {
                    assert_eq!(meta.excluded_names, [short]);
                    assert!(dubai
                        .iter()
                        .all(|n| meta.names.iter().any(|name| name == n)));
                } else {
                    assert_eq!(meta.excluded_names, dubai);
                }
                let faces = meta.support_faces;
                assert_eq!(faces.competitor_sizes, sizes);
                assert!(faces.variant.is_none());
                let expected = assets.path().join(id.to_string());
                assert!(faces.expected.iter().all(|p| p.starts_with(&expected)));
                assert!(faces.excluded.iter().all(|p| !p.starts_with(&expected)));
                assert_eq!(faces.expected.len() + faces.excluded.len(), 4);
                if id == 220 {
                    assert!(faces
                        .expected
                        .contains(&expected.join("face_servant_2300240.png")));
                }
            }
        }
    }
}

#[test]
fn cross_class_namesakes_compete_as_one_group_even_when_their_assets_are_missing() {
    let assets = support_assets(&[(189, 2), (189, 603130), (262, 1)]);
    for server in Server::ALL {
        let base = support_base(262, server);
        let meta =
            support_servant_metadata(base.clone(), server, Some("262:1"), Some(assets.path()))
                .unwrap();
        assert!(meta.require_np_match);
        assert!(meta.excluded_names.is_empty());
        assert_eq!(meta.support_faces.competitor_sizes, [2]);
        assert_eq!(
            meta.support_faces.excluded,
            [
                assets.path().join("189/face_servant_603130.png"),
                assets.path().join("189/face_servant_2.png"),
            ]
        );

        let incomplete = support_assets(&[(262, 1)]);
        let missing =
            support_servant_metadata(base, server, None, Some(incomplete.path())).unwrap();
        assert_eq!(missing.support_faces.expected.len(), 1);
        assert!(missing.support_faces.excluded.is_empty());
        assert_eq!(missing.support_faces.competitor_sizes, [0]);
    }
}

#[test]
fn servant_variant_candidates_scope_np_names_for_same_name_siblings() {
    let young = servant_variant_name_candidates(394, "394:1", Server::Cn).unwrap();
    assert_eq!(young.target_names, ["托勒密"]);
    assert_eq!(young.np_names, ["月所未知，久远之光"]);
    assert!(young.shares_name_with_sibling);

    let old = servant_variant_name_candidates(394, "394:2", Server::Cn).unwrap();
    assert_eq!(old.target_names, ["托勒密"]);
    assert_eq!(old.np_names, ["王之书库"]);
    assert!(old.shares_name_with_sibling);
}

#[test]
fn selected_mash_form_uses_only_distinguishing_np_labels_and_its_own_stages() {
    let assets = support_assets(&[(1, 1), (1, 800140), (1, 800190), (1, 800200)]);
    for (server, expected, other) in [
        (Server::Cn, "构筑希望的人理之盾", "已然遥远的理想之城"),
        (Server::Jp, "希望築く人理の盾", "いまは遙か理想の城"),
        (Server::Tw, "構築希望的人理之盾", "已然遙遠的理想之城"),
    ] {
        let base = support_base(1, server);
        let meta =
            support_servant_metadata(base, server, Some("1:3"), Some(assets.path())).unwrap();
        let faces = meta.support_faces;
        assert_eq!(
            faces.expected,
            [
                assets.path().join("1/face_servant_800200.png"),
                assets.path().join("1/face_servant_800190.png"),
            ]
        );
        assert!(faces.competitor_sizes.is_empty());
        let variant = faces.variant.unwrap();
        assert!(variant.names.is_empty() && variant.excluded_names.is_empty());
        assert_eq!(variant.np_names, [expected]);
        assert!(variant.excluded_np_names.iter().any(|name| name == other));
        assert!(!variant
            .excluded_np_names
            .iter()
            .any(|name| name == "？？？"));
    }
}

#[test]
fn legacy_support_targets_keep_every_form_and_invalid_nonempty_keys_still_fail() {
    let assets = support_assets(&[(394, 1), (394, 4)]);
    let base = support_base(394, Server::Cn);
    for key in [None, Some(""), Some("  ")] {
        let meta =
            support_servant_metadata(base.clone(), Server::Cn, key, Some(assets.path())).unwrap();
        assert_eq!(meta.np_names, ["月所未知，久远之光", "王之书库"]);
        assert!(meta.support_faces.variant.is_none());
        assert_eq!(meta.support_faces.expected.len(), 2);
    }
    let err = support_servant_metadata(base, Server::Cn, Some("1:1"), None).unwrap_err();
    assert!(err.contains("从者 #394 不包含立绘集合 1:1"));
}

#[test]
fn applying_variant_candidates_scopes_or_inherits_np_names() {
    let mut meta = ServantMetadata {
        id: 394,
        name: "托勒密".into(),
        names: vec!["托勒密".into()],
        excluded_names: Vec::new(),
        support_faces: SupportFaces::default(),
        np_names: vec!["月所未知，久远之光".into(), "王之书库".into()],
        require_np_match: false,
        class_name: "archer".into(),
    };
    let old = servant_variant_name_candidates(394, "394:2", Server::Cn).unwrap();
    apply_servant_variant_candidates(&mut meta, old);
    assert_eq!(meta.np_names, ["王之书库"]);
    assert!(meta.require_np_match);
    let variant = meta.support_faces.variant.unwrap();
    assert!(variant.names.is_empty() && variant.excluded_names.is_empty());
    assert_eq!(variant.np_names, ["王之书库"]);
    assert_eq!(variant.excluded_np_names, ["月所未知，久远之光"]);

    let mut olga_meta = ServantMetadata {
        id: 444,
        name: "Ｕ－奥尔加玛丽".into(),
        names: vec!["Ｕ－奥尔加玛丽".into()],
        excluded_names: Vec::new(),
        support_faces: SupportFaces::default(),
        np_names: vec!["既已过去的人理之终".into()],
        require_np_match: false,
        class_name: "unbeastolgamarie".into(),
    };
    let olga_alias = servant_variant_name_candidates(444, "444:2", Server::Cn).unwrap();
    apply_servant_variant_candidates(&mut olga_meta, olga_alias);
    assert_eq!(olga_meta.np_names, ["既已过去的人理之终"]);
    assert!(!olga_meta.require_np_match);
    let variant = olga_meta.support_faces.variant.unwrap();
    assert_eq!(variant.names, ["奥尔加玛丽·阿尼姆斯菲亚"]);
    assert_eq!(variant.excluded_names, ["Ｕ－奥尔加玛丽"]);
    assert!(variant.np_names.is_empty() && variant.excluded_np_names.is_empty());
    let first = support_servant_metadata(
        support_base(444, Server::Cn),
        Server::Cn,
        Some("444:1"),
        None,
    )
    .unwrap();
    let variant = first.support_faces.variant.unwrap();
    assert_eq!(variant.names, ["Ｕ－奥尔加玛丽"]);
    assert_eq!(variant.excluded_names, ["奥尔加玛丽·阿尼姆斯菲亚"]);
    assert!(variant.np_names.is_empty() && variant.excluded_np_names.is_empty());
}

#[test]
fn same_name_sibling_variants_have_distinct_np_candidates() {
    let catalog_servants = servants_data().unwrap();
    for server in [Server::Cn, Server::Jp] {
        let servants = &catalog_servants;
        for (index, left) in servants.iter().enumerate() {
            for right in servants.iter().skip(index + 1) {
                if left.id != right.id {
                    continue;
                }
                let left_candidates =
                    servant_variant_name_candidates(left.id, &left.variant_key, server).unwrap();
                let right_candidates =
                    servant_variant_name_candidates(right.id, &right.variant_key, server).unwrap();
                let shares_name = left_candidates
                    .target_names
                    .iter()
                    .any(|name| right_candidates.target_names.contains(name));
                if !shares_name {
                    continue;
                }

                assert!(left_candidates.shares_name_with_sibling);
                assert!(right_candidates.shares_name_with_sibling);
                assert!(
                    !left_candidates.np_names.is_empty(),
                    "{} {} {:?} has no variant NP candidates",
                    left.id,
                    left.variant_key,
                    server
                );
                assert!(
                    !right_candidates.np_names.is_empty(),
                    "{} {} {:?} has no variant NP candidates",
                    right.id,
                    right.variant_key,
                    server
                );
                assert!(
                    left_candidates
                        .np_names
                        .iter()
                        .all(|name| !right_candidates.np_names.contains(name)),
                    "{} variants {} and {} share both a name and NP candidates for {:?}",
                    left.id,
                    left.variant_key,
                    right.variant_key,
                    server
                );
            }
        }
    }
}

#[test]
fn servant_variant_name_candidates_reject_mismatched_variant_key() {
    let err = servant_variant_name_candidates(444, "1:1", Server::Cn).unwrap_err();
    assert!(err.contains("从者 #444 不包含立绘集合 1:1"));
}

#[test]
fn servant_id_cn_index_keeps_same_jp_names_distinct() {
    let idx = servant_id_to_cn_index().unwrap();
    assert_eq!(idx.get(&23).map(|s| s.as_str()), Some("歌果"));
    assert_eq!(idx.get(&384).map(|s| s.as_str()), Some("美杜莎"));
    assert_eq!(localize_servant_name_by_id(384, "メドゥーサ"), "美杜莎");
}

#[test]
fn np_index_handles_both_shapes() {
    // Servant 1 uses the dict-of-variants `noble_phantasms`
    // shape; servant 2 uses the flat-list shape. Both must be
    // discoverable by the same builder.
    let idx = np_jp_to_cn_index().unwrap();
    // Dict-of-variants entry from servant 1 (variant "初始").
    assert_eq!(
        idx.get(&normalize_jp_key("いまは遙か理想の城"))
            .map(|s| s.as_str()),
        Some("已然遥远的理想之城"),
    );
    // Flat-list entry from servant 2.
    assert_eq!(
        idx.get(&normalize_jp_key("約束された勝利の剣"))
            .map(|s| s.as_str()),
        Some("誓约胜利之剑"),
    );
}

#[test]
fn np_index_prefers_cn_server_alias_and_keeps_jp_equal_cn() {
    let idx = np_jp_to_cn_index().unwrap();
    assert_eq!(
        idx.get(&normalize_jp_key("始皇帝")).map(|s| s.as_str()),
        Some("祖政")
    );
    assert_eq!(
        idx.get(&normalize_jp_key("流星一条")).map(|s| s.as_str()),
        Some("流星一条")
    );
}

#[test]
fn np_index_dedupes_repeated_jp_names() {
    // Servant 2 lists the same `name_jp` twice (two NP variants
    // share the same wording). The OnceLock builder uses
    // `entry().or_insert` so the duplicate is discarded; this
    // test pins that contract — if a refactor flips to
    // `insert()`, the second translation would silently overwrite
    // the first, which is harmless here but a footgun for cases
    // where the two CN translations actually disagree.
    let idx = np_jp_to_cn_index().unwrap();
    let key = normalize_jp_key("約束された勝利の剣");
    assert!(idx.contains_key(&key));
}

#[test]
fn localize_servant_name_falls_back_to_jp_when_unmapped() {
    // A name we know isn't in the index must come back unchanged
    // so OCR has *some* target.
    let unknown = "存在しないサーヴァント";
    assert_eq!(localize_servant_name(unknown), unknown);
}

#[test]
fn localize_np_names_drops_unmapped_and_dedupes() {
    // One known + one unknown -> only the known one survives.
    let mapped = localize_np_names(&[
        "約束された勝利の剣".to_string(),
        "存在しない宝具".to_string(),
    ]);
    assert_eq!(mapped, vec!["誓约胜利之剑".to_string()]);

    // Two inputs that translate to the same CN string -> single
    // output entry (preserves order, dedupes by post-translation
    // string).
    let mapped = localize_np_names(&[
        "約束された勝利の剣".to_string(),
        "約束された勝利の剣".to_string(),
    ]);
    assert_eq!(mapped, vec!["誓约胜利之剑".to_string()]);

    // All-unknown input collapses to empty list, which is the
    // signal `_find_supports` uses to switch into name-only mode.
    let mapped = localize_np_names(&["存在しない宝具".to_string()]);
    assert!(mapped.is_empty());
}
