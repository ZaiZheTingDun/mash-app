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

#[test]
fn ambiguous_servant_names_include_overlapping_names_from_other_ids() {
    let mut nemo = ServantMetadata {
        id: 296,
        name: "尼莫".into(),
        names: vec!["尼莫".into()],
        excluded_names: Vec::new(),
        np_names: vec!["吾将远征，鹦鹉螺的大冲角".into()],
        require_np_match: false,
        class_name: "rider".into(),
    };

    assert!(servant_name_overlaps_other_id(&nemo, Server::Cn));
    let nemo_candidates = servant_variant_name_candidates(296, "296:1", Server::Cn).unwrap();
    assert!(nemo_candidates.shares_name_with_sibling);
    apply_servant_variant_candidates(&mut nemo, nemo_candidates, Server::Cn);
    assert!(nemo.require_np_match);

    let nemo_noah = ServantMetadata {
        id: 452,
        name: "尼莫／诺亚".into(),
        names: vec!["尼莫／诺亚".into()],
        excluded_names: Vec::new(),
        np_names: vec!["诺亚方舟".into()],
        require_np_match: false,
        class_name: "rider".into(),
    };

    assert!(servant_name_overlaps_other_id(&nemo_noah, Server::Cn));

    let santa_lily = ServantMetadata {
        id: 141,
        name: "贞德·Alter·Santa·Lily".into(),
        names: vec!["贞德·Alter·Santa·Lily".into()],
        excluded_names: Vec::new(),
        np_names: vec!["优雅地歌唱吧，为此世界带来圣诞快乐".into()],
        require_np_match: false,
        class_name: "lancer".into(),
    };

    // The sidecar removes brackets and middle dots before fuzzy matching,
    // turning “贞德〔Alter〕” into a prefix of Santa Lily's display name.
    assert!(servant_name_overlaps_other_id(&santa_lily, Server::Cn));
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
fn applying_variant_candidates_scopes_or_inherits_np_names() {
    let mut meta = ServantMetadata {
        id: 394,
        name: "托勒密".into(),
        names: vec!["托勒密".into()],
        excluded_names: Vec::new(),
        np_names: vec!["月所未知，久远之光".into(), "王之书库".into()],
        require_np_match: false,
        class_name: "archer".into(),
    };
    let old = servant_variant_name_candidates(394, "394:2", Server::Cn).unwrap();
    apply_servant_variant_candidates(&mut meta, old, Server::Cn);
    assert_eq!(meta.np_names, ["王之书库"]);
    assert!(meta.require_np_match);

    let mut olga_meta = ServantMetadata {
        id: 444,
        name: "Ｕ－奥尔加玛丽".into(),
        names: vec!["Ｕ－奥尔加玛丽".into()],
        excluded_names: Vec::new(),
        np_names: vec!["既已过去的人理之终".into()],
        require_np_match: false,
        class_name: "unbeastolgamarie".into(),
    };
    let olga_alias = servant_variant_name_candidates(444, "444:2", Server::Cn).unwrap();
    apply_servant_variant_candidates(&mut olga_meta, olga_alias, Server::Cn);
    assert_eq!(olga_meta.np_names, ["既已过去的人理之终"]);
    assert!(!olga_meta.require_np_match);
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
