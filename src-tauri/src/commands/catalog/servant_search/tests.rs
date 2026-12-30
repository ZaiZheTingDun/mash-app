use super::*;
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicUsize, Ordering};
use unicode_normalization::UnicodeNormalization;

const LEGACY: &str = include_str!("../../../../tests/fixtures/catalogs/servant-search/legacy.json");
const WITH_RUBY: &str =
    include_str!("../../../../tests/fixtures/catalogs/servant-search/with-ruby.json");

fn sample(json: &str) -> Index {
    load_index(|_| Ok(serde_json::from_str(json).unwrap())).unwrap()
}

fn form(id: u32, key: &str) -> ServantInfo {
    let mut servant = selectable_servants_for_server(Server::Jp).unwrap()[0].clone();
    servant.id = id;
    servant.variant_key = key.into();
    servant.noble_phantasm_name = None;
    servant
}

#[test]
fn nickname_source_has_reviewable_ids_and_unique_nonempty_aliases() {
    let entries: serde_json::Map<String, Value> = serde_json::from_str(NICKNAMES).unwrap();
    assert!(!entries.is_empty());
    for (id, row) in entries {
        let number = id.parse::<u32>().unwrap();
        assert!(number > 0 && number.to_string() == id, "{id}");
        assert!(
            row["name"].as_str().is_some_and(|s| !s.trim().is_empty()),
            "{id}"
        );
        let mut seen = HashSet::new();
        for field in ["aliases", "exactAliases"] {
            if field == "exactAliases" && row.get(field).is_none() {
                continue;
            }
            let names = row[field]
                .as_array()
                .unwrap_or_else(|| panic!("{id} {field}"));
            assert!(!names.is_empty(), "{id} {field}");
            for name in names {
                let word = name.as_str().unwrap_or_else(|| panic!("{id}"));
                let normalized: String = word
                    .nfkc()
                    .filter(|c| !c.is_whitespace())
                    .flat_map(char::to_lowercase)
                    .collect();
                assert!(
                    !normalized.is_empty() && seen.insert(normalized),
                    "{id} {word}"
                );
            }
        }
    }
}

#[test]
fn regional_renames_do_not_depend_on_the_catalog_including_both_names() {
    // Test both directions without relying on a JP or TW name to supply the other spelling.
    let index = sample(
        r#"[
        {"id":229,"type":"normal","nameCN":"祖政"},
        {"id":170,"type":"normal","nameCN":"武则天"},
        {"id":358,"type":"normal","nameCN":"周照"},
        {"id":365,"type":"normal","nameCN":"吾绰"},
        {"id":447,"type":"normal","nameCN":"呼延灼"},
        {"id":241,"type":"normal","nameCN":"莱妮丝"},
        {"id":42,"type":"normal","nameCN":"荆轲"},
        {"id":1,"type":"heroine","nameCN":"玛修"}
    ]"#,
    );
    let forms = [229, 170, 358, 365, 447, 241, 42, 1].map(|id| form(id, &id.to_string()));
    let find = |q| rank(&index, &Query::new(q), &forms);
    for q in [
        "始皇帝",
        "祖政",
        "嬴政",
        "秦始皇",
        "shihuangdi",
        "zuzheng",
        "shd",
        "始皇地",
        "裁定者２２９",
    ] {
        assert_eq!(find(q), ["229"], "{q}");
    }
    for q in ["武则天", "周照", "wuzetian"] {
        assert_eq!(find(q), ["170", "358"], "{q}");
    }
    for q in ["吾绰", "呼延灼"] {
        assert_eq!(find(q), ["365", "447"], "{q}");
    }
    assert_eq!(find("司马懿〔莱妮丝〕"), ["241"]);
    assert_eq!(find("暗匿者170"), ["170"]);
    assert_eq!(find("暗匿者 042"), ["42"]);
    assert_eq!(find("匕见"), ["42"]);
    assert_eq!(find("1"), ["1"]);
    assert!(find("裁定者22").is_empty());
}

#[test]
fn community_aliases_preserve_class_distinctions_and_shared_names() {
    let index = sample(LEGACY);
    let forms = [215, 284, 386].map(|id| form(id, &id.to_string()));
    let find = |q| rank(&index, &Query::new(q), &forms);
    assert_eq!(find("cba")[0], "215");
    assert_eq!(find("C呆"), ["284"]);
    assert_eq!(find("水ｃ呆"), ["386"]);
    assert_eq!(find("汇呆"), ["386"]);
    let index = sample(
        r#"[
        {"id":65,"type":"normal","nameCN":"弗朗西斯·德雷克"},
        {"id":296,"type":"normal","nameCN":"尼莫"}
    ]"#,
    );
    let forms = [form(296, "296"), form(65, "65")];
    assert_eq!(rank(&index, &Query::new("船长"), &forms), ["296", "65"]);
}

#[test]
fn summer_duo_nickname_does_not_select_either_solo_servant() {
    let index = sample(
        r#"[
        {"id":292,"type":"normal","nameCN":"卑弥呼"},
        {"id":364,"type":"normal","nameCN":"壹与"},
        {"id":484,"type":"normal","nameCN":"卑弥呼＆壱与"}
    ]"#,
    );
    let forms = [292, 364, 484].map(|id| form(id, &id.to_string()));
    for q in ["水一杯", "shuiyibei", "syb", "水一背"] {
        assert_eq!(rank(&index, &Query::new(q), &forms), ["484"], "{q}");
    }
    assert!(rank(&index, &Query::new("水一杯"), &forms[..2]).is_empty());
}

#[test]
fn nicknames_are_optional_and_broken_rows_do_not_hide_names_or_other_aliases() {
    let mut index = sample(LEGACY);
    let initial = index.len();
    add_nicknames(&mut index, "invalid");
    add_nicknames(
        &mut index,
        r#"{
        "27":{"aliases":null,"exactAliases":[false," ", " 旧称027 "]},
        "999":{"aliases":["敌人"]}, "missing":{},
        "1":{"name":"只供复核","aliases":[" 共用称呼 ","共用称呼"," ",false],"exactAliases":{}},
        "16":{"aliases":["共用称呼"]}, "777":{"aliases":["目录外"]}
    }"#,
    );
    assert_eq!(index.len(), initial);
    assert!(!index.contains_key(&999));
    let forms = [
        form(1, "1:2"),
        form(16, "16"),
        form(1, "1:1"),
        form(16, "16"),
        form(27, "27"),
    ];
    let find = |q| rank(&index, &Query::new(q), &forms);
    assert_eq!(find("共用称呼"), ["1:2", "16", "1:1"]);
    assert!(find("只供复核").is_empty());
    assert_eq!(find("旧称027"), ["27"]);
    assert!(find("旧称").is_empty());
    assert_eq!(find("牛若丸"), ["27"]);
}

#[test]
fn search_reads_only_the_summary_with_or_without_ruby() {
    for (json, has_ruby) in [(LEGACY, false), (WITH_RUBY, true)] {
        let paths = RefCell::new(Vec::new());
        let cache = CatalogCache::new();
        let forms = Arc::new(vec![
            form(27, "27"),
            form(150, "150"),
            form(316, "316"),
            form(397, "397"),
        ]);
        let find = |q| {
            search(
                q,
                || 0,
                || {
                    cache.get_at(0, || {
                        load_index(|path| {
                            paths.borrow_mut().push(path.to_owned());
                            Ok(serde_json::from_str(json).unwrap())
                        })
                    })
                },
                || Ok(forms.clone()),
            )
            .unwrap()
        };
        assert_eq!(find("   "), ["27", "150", "316", "397"]);
        assert!(paths.borrow().is_empty());
        for q in ["うしわかまる", "ウシワカマル", "ushiwakamaru"] {
            assert_eq!(find(q) == ["27"], has_ruby, "{q}");
        }
        for q in ["牛若丸", "niuruowan", "nrw"] {
            assert_eq!(find(q), ["27"], "{q}");
        }
        for q in ["まーりん", "maarin", "梅琳"] {
            assert_eq!(find(q), ["150"], "{q}");
        }
        assert_eq!(find("oberon"), ["316"]);
        assert_eq!(find("武田晴信"), ["397"]);
        assert!(find("invalid").is_empty());
        assert_eq!(*paths.borrow(), ["servants.json"]);
    }
}

#[test]
fn shared_terms_preserve_distinct_names_nicknames_and_exact_numbers() {
    let index = sample(LEGACY);
    let forms: Vec<_> = [
        1, 2, 16, 27, 29, 150, 215, 244, 284, 314, 316, 334, 386, 397,
    ]
    .map(|id| form(id, &id.to_string()))
    .into();
    let find = |q| rank(&index, &Query::new(q), &forms);
    for (id, queries) in [
        ("1", &["1", "马修", "学妹"][..]),
        (
            "150",
            &[
                "MEILIN",
                "mei lin",
                "meiln",
                "meiliin",
                "meilon",
                "meilni",
                "ERLIN",
                "花之魔术师",
            ][..],
        ),
        ("215", &["斯卡哈", "斯卡薩哈", "sikaha", "sikasaha"][..]),
        ("244", &["石像神", "shixiangshen", "大いなる"][..]),
        ("284", &["２８４", "C呆", "c呆"][..]),
        (
            "314",
            &["杀狐", "沙狐", "shahu", "shah", "shau", "shhau"][..],
        ),
        (
            "316",
            &["奥伯龙", "奧伯隆", "オベロン", "おべろん", "奥宝"][..],
        ),
        ("334", &["暗狐"][..]),
        ("386", &["狂呆"][..]),
        ("397", &["武田晴信", "武田信玄"][..]),
    ] {
        for &q in queries {
            assert_eq!(find(q), [id], "{q}");
        }
    }
    assert_eq!(find("阿尔托莉雅·卡斯特"), ["284", "386"]);
    for q in ["阿尔托莉亚", "阿托雅", "aetly"] {
        assert_eq!(find(q), ["2", "284", "386"], "{q}");
    }
    assert_eq!(find("ml")[..2], ["150", "29"]);
    assert_eq!(find("sh")[0], "314");
    // 334 also matches "sh" via the alternate reading shi of 斯 in its name.
    assert_eq!(
        index[&334].score(&Query::new("sh")),
        Some(Score::OtherSubstring)
    );
    assert_eq!(find("大雄"), ["16"]);
    for q in ["梅玲", "雄大", "雅托阿", "术梅林", "800100"] {
        assert!(find(q).is_empty(), "{q}");
    }
}

#[test]
fn polyphonic_names_and_nicknames_survive_changed_or_omitted_neighbors() {
    let index = sample(
        r#"[
        {"id":75,"type":"normal","nameCN":"雾都弃子"},
        {"id":113,"type":"normal","nameCN":"西行者"},
        {"id":186,"type":"normal","nameCN":"宝藏院胤舜"}
    ]"#,
    );
    let forms = [form(75, "75"), form(113, "113"), form(186, "186")];
    for (id, queries) in [
        ("75", &["武都弃子", "wudou"][..]),
        ("113", &["叁藏", "sancagn"][..]),
        ("186", &["藏院音舜", "bcyys", "baocangyuanyinshnu"][..]),
    ] {
        for &q in queries {
            assert_eq!(rank(&index, &Query::new(q), &forms), [id], "{q}");
        }
    }
}

#[test]
fn polyphonic_form_alias_combines_readings_independently() {
    let index = sample(LEGACY);
    let forms = [form(244, "244")];
    // The form alias 伟大的石像神 has three independent polyphonic characters.
    for da in ["da", "dai", "tai"] {
        for de in ["de", "di"] {
            for shi in ["shi", "dan"] {
                let q = format!("wei{da}{de}{shi}xiangshen");
                assert_eq!(rank(&index, &Query::new(&q), &forms), ["244"], "{q}");
            }
        }
    }
}

#[test]
fn polyphonic_ranking_prefers_primary_readings_within_each_tier() {
    let index = sample(
        r#"[
        {"id":901,"type":"normal","nameCN":"宝藏"},
        {"id":902,"type":"normal","nameCN":"宝藏","nameCNServer":"宝仓"},
        {"id":903,"type":"normal","nameCN":"保仓库"}
    ]"#,
    );
    let forms = [
        form(901, "901:2"),
        form(902, "902"),
        form(901, "901:1"),
        form(901, "901:2"),
        form(903, "903"),
    ];
    let find = |q| rank(&index, &Query::new(q), &forms);
    // The later name 宝仓 promotes 902's existing alternative baocang to primary.
    for q in ["baocang", "bc"] {
        assert_eq!(find(q), ["902", "901:2", "901:1", "903"], "{q}");
    }
    for q in ["baoc", "ocang", "宝苍"] {
        assert_eq!(find(q), ["902", "903", "901:2", "901:1"], "{q}");
    }
    assert_eq!(find("baocagn"), ["902", "901:2", "901:1"]);
}

#[test]
fn real_selectable_catalog_keeps_form_keys_in_order_and_np_local_to_a_form() {
    let forms = selectable_servants_for_server(Server::Jp).unwrap();
    let before = serde_json::to_value(&*forms).unwrap();
    let names = forms[0].recognition_names_cn.clone();
    for server in [Server::Cn, Server::Jp] {
        let find = |q| search_for_server(server, q).unwrap();
        assert_eq!(find("1"), ["1:1", "1:2", "1:3"]);
        assert_eq!(find("学妹"), ["1:1", "1:2", "1:3"]);
        assert_eq!(find("梦想之城"), ["1:2"]);
        assert!(find("玛梦想").is_empty());
        assert_eq!(find("大英雄"), ["16:1"]);
        assert!(find("83").is_empty());
        assert_eq!(
            find(""),
            forms
                .iter()
                .map(|s| s.variant_key.clone())
                .collect::<Vec<_>>()
        );
    }
    assert_eq!(serde_json::to_value(&*forms).unwrap(), before);
    assert_eq!(forms[0].recognition_names_cn, names);
    assert_eq!(before[0]["variantKey"], "1:1");
    assert!(before[0].get("ruby").is_none());
}

#[test]
fn ranking_keeps_all_tiers_and_stable_order() {
    let index = sample(
        r#"[
        {"id":1,"type":"normal","nameCN":"梅林"},
        {"id":2,"type":"normal","nameCN":"无名","nameEN":"meiln"},
        {"id":3,"type":"normal","nameCN":"其他","nameCNServer":"临时名","nameOther":"some meiln"},
        {"id":4,"type":"normal","nameCN":"测试","nameJP":"meilnmore"}
    ]"#,
    );
    let forms = [
        form(1, "1"),
        form(3, "3"),
        form(4, "4"),
        form(2, "2:2"),
        form(2, "2:1"),
        form(2, "2:2"),
    ];
    assert_eq!(
        rank(&index, &Query::new("meiln"), &forms),
        ["2:2", "2:1", "4", "3", "1"]
    );
    assert_eq!(rank(&index, &Query::new("临时名"), &forms), ["3"]);
}

#[test]
fn regional_order_and_concurrent_windows_share_one_build_and_retry_after_failure() {
    let jp = Arc::new(vec![form(316, "316:1"), form(27, "27")]);
    let tw = Arc::new(vec![form(316, "316:2")]);
    for first in [Some(Server::Tw), Some(Server::Jp), None] {
        let builds = AtomicUsize::new(0);
        let cache = CatalogCache::new();
        let find = |server, q: &str| {
            search(
                q,
                || 1,
                || {
                    cache.get_at(1, || {
                        builds.fetch_add(1, Ordering::Relaxed);
                        Ok(sample(LEGACY))
                    })
                },
                || {
                    Ok(if server == Server::Tw {
                        tw.clone()
                    } else {
                        jp.clone()
                    })
                },
            )
            .unwrap()
        };
        assert!(cache.get_at(1, || Err("unavailable".into())).is_err());
        if let Some(server) = first {
            assert_eq!(find(server, "奥宝").len(), 1);
        }
        let start = std::sync::Barrier::new(6);
        std::thread::scope(|scope| {
            let start = &start;
            for server in Server::ALL.into_iter().cycle().take(6) {
                let find = &find;
                scope.spawn(move || {
                    start.wait();
                    let is_tw = server == Server::Tw;
                    for q in ["奥伯龙", "奧伯隆", "オベロン", "奥宝", "oberon"] {
                        assert_eq!(find(server, q), [if is_tw { "316:2" } else { "316:1" }]);
                    }
                    assert_eq!(find(server, "nrw").is_empty(), is_tw);
                });
            }
        });
        assert_eq!(builds.load(Ordering::Relaxed), 1);
    }
}

#[test]
fn reinstallation_replaces_readings_and_forms_without_mixing_generations() {
    let cache = CatalogCache::new();
    let revision = Cell::new(1);
    let builds = Cell::new(0);
    let replace_during_load = Cell::new(false);
    let find = |q| {
        search(
            q,
            || revision.get(),
            || {
                let v = revision.get();
                cache.get_at(v, || {
                    builds.set(builds.get() + 1);
                    if replace_during_load.replace(false) {
                        revision.set(v + 1);
                    }
                    Ok(sample(if v % 2 == 0 { WITH_RUBY } else { LEGACY }))
                })
            },
            || Ok(Arc::new(vec![form(27, &format!("27:{}", revision.get()))])),
        )
        .unwrap()
    };
    assert!(find("ushiwakamaru").is_empty());
    assert_eq!(builds.get(), 1);
    revision.set(2);
    assert_eq!(find(""), ["27:2"]);
    assert_eq!(builds.get(), 1);
    assert_eq!(find("ushiwakamaru"), ["27:2"]);
    assert_eq!(find("うしわかまる"), ["27:2"]);
    assert_eq!(builds.get(), 2);
    revision.set(3);
    assert!(find("ushiwakamaru").is_empty());
    revision.set(4);
    replace_during_load.set(true);
    assert!(find("ushiwakamaru").is_empty());
    assert_eq!(find("牛若丸"), ["27:5"]);
    assert_eq!(builds.get(), 5);
}

#[test]
fn failed_or_continuously_changing_catalogs_return_an_error_for_text_fallback() {
    let missing = search(
        "学妹",
        || 1,
        || panic!("no catalog"),
        || Err("missing variants".into()),
    );
    assert_eq!(missing.unwrap_err(), "missing variants");
    let n = Cell::new(0);
    let unstable = search(
        "学妹",
        || n.get(),
        || {
            n.set(n.get() + 1);
            Ok(Arc::new(sample(LEGACY)))
        },
        || Ok(Arc::new(vec![form(1, "1")])),
    );
    assert!(unstable.is_err());
    assert_eq!(n.get(), 2);
}

#[test]
fn missing_tw_translation_preserves_both_forms_and_local_np_search() {
    let tw = |q| search_for_server(Server::Tw, q).unwrap();
    assert_eq!(tw("444"), ["444:1", "444:2"]);
    assert_eq!(tw("奥尔加玛丽"), ["444:1", "444:2"]);
    assert_eq!(tw("既已过去的人理之终"), ["444:1"]);
    assert_eq!(tw("構築希望的人理之盾"), ["1:3"]);
    assert_eq!(tw(""), search_for_server(Server::Cn, "").unwrap());
}
