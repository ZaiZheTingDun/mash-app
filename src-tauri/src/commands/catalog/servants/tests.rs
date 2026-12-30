use super::super::variants::regional_variant;
use super::*;

#[test]
fn shared_form_identity_survives_missing_translations_and_costumes() {
    let identities = |server| {
        selectable_servants_for_server(server)
            .unwrap()
            .iter()
            .map(|s| {
                (
                    s.id,
                    s.variant_key.clone(),
                    s.face_id,
                    s.portrait_ids.clone(),
                )
            })
            .collect::<Vec<_>>()
    };
    let jp = identities(Server::Jp);
    assert_eq!(identities(Server::Cn), jp);
    assert!(jp.iter().any(|(id, key, ..)| *id == 2 && key == "2:1"));
    assert!(jp.iter().any(|(id, key, ..)| key == &id.to_string()));
    let tw = identities(Server::Tw);
    assert_eq!(
        tw.iter().find(|r| r.1 == "1:3"),
        jp.iter().find(|r| r.1 == "1:3")
    );
    assert_eq!(tw, jp);
}

#[test]
fn regional_rows_do_not_define_or_reorder_shared_forms() {
    use serde_json::json;
    let base = [json!({"ids":[1,2,3,4,2801130]})];
    let split = [json!({"ids":[1,2,2801130]}), json!({"ids":[3,4]})];
    assert_eq!(regional_variant(&base, 0, &split), Some(&split[0]));
    let forms = [
        json!({"ids":[1,2]}),
        json!({"ids":[3,4]}),
        json!({"ids":[5]}),
    ];
    let reversed = [forms[1].clone(), forms[0].clone()];
    assert_eq!(regional_variant(&forms, 0, &reversed), Some(&forms[0]));
    assert_eq!(regional_variant(&forms, 1, &reversed), Some(&forms[1]));
    assert_eq!(regional_variant(&forms, 2, &reversed), None);
    assert_eq!(regional_variant(&base, 0, &[]), None);
    let no_ids = [json!({"skills":{}})];
    assert_eq!(regional_variant(&no_ids, 0, &no_ids), Some(&no_ids[0]));
}

#[test]
fn label_fallback_is_specific_to_the_form_and_does_not_replace_ocr_names() {
    use serde_json::json;
    let mut row = json!({"id":8, "type":"normal","nameJP":"原文","nameCN":"简体",
        "nameCNServer":"国服名", "nameTW":"繁體", "className":"caster","rarity":4,
        "overWriteServantNames":[{"ids":[3],"nameCN":"第二形态","nameTW":"  "}]});
    let forms = Variants::from([(
        8,
        vec![
            json!({"ids":[1,2],"noblePhantasms":["第一宝具"]}),
            json!({"ids":[3],"noblePhantasms":[]}),
        ],
    )]);
    let entries = expand_servant(&row, &forms).unwrap();
    let first = &entries[0];
    assert_eq!(first.for_picker(Server::Jp).name_cn, "简体");
    assert_eq!(first.display_name(Server::Cn), "国服名");
    assert_eq!(first.for_picker(Server::Tw).name_cn, "繁體");
    assert!(first.for_picker(Server::Tw).name_cn_server.is_none());
    assert_eq!(first.name_cn, "简体");
    assert_eq!(entries[1].display_name(Server::Tw), "第二形态");
    assert!(entries[1]
        .recognition_names_tw
        .iter()
        .all(|s| s != "第二形态"));
    assert!(entries[1].noble_phantasm_name.is_none());

    row["nameTW"] = json!(" ");
    row["nameCN"] = Value::Null;
    row["nameCNServer"] = Value::Null;
    let rows = expand_servant(&row, &Variants::new()).unwrap();
    assert_eq!(rows[0].variant_key, "8");
    let empty = expand_servant(&row, &Variants::from([(8, vec![])])).unwrap();
    assert_eq!(empty[0].variant_key, "8");
    assert_eq!(rows[0].display_name(Server::Tw), "原文");
    assert_eq!(rows[0].display_name(Server::Cn), "原文");
    assert!(rows[0].recognition_names_tw.is_empty());
}

#[test]
fn empty_regional_nps_preserve_same_form_summary_for_display_and_recognition() {
    use serde_json::json;
    let row = json!({"id":8, "type":"normal","nameJP":"名前","className":"caster","rarity":4,
        "noblePhantasms":[{"nameJP":"原文","nameCN":"简体宝具","nameTW":"繁體寶具"}]});
    let shared = Variants::from([(
        8,
        vec![
            json!({"ids":[1],"noblePhantasms":["原文"]}),
            json!({"ids":[2],"noblePhantasms":[]}),
        ],
    )]);
    for blank in [
        json!({"skills":{}}),
        json!({"noblePhantasms":[]}),
        json!({"noblePhantasms":["  "]}),
    ] {
        let mut entries = expand_servant(&row, &shared).unwrap();
        let regional = Variants::from([(8, vec![blank.clone(), blank])]);
        apply_regional_nps(&mut entries, Server::Cn, &regional);
        assert_eq!(entries[0].recognition_np_names_cn, ["简体宝具"]);
        assert_eq!(entries[0].noble_phantasm_name.as_deref(), Some("简体宝具"));
        apply_regional_nps(&mut entries, Server::Tw, &regional);
        assert_eq!(entries[0].recognition_np_names_tw, ["繁體寶具"]);
        assert_eq!(entries[0].noble_phantasm_name.as_deref(), Some("繁體寶具"));
        assert!(entries[1].recognition_np_names_tw.is_empty());
        assert!(entries[1].noble_phantasm_name.is_none());
        let translated = Variants::from([(8, vec![json!({"noblePhantasms":["", "新譯名"]})])]);
        apply_regional_nps(&mut entries, Server::Tw, &translated);
        assert_eq!(entries[0].recognition_np_names_tw, ["新譯名"]);
        assert_eq!(entries[0].noble_phantasm_name.as_deref(), Some("新譯名"));
    }
}

#[test]
fn a_single_regional_record_can_supply_text_without_creating_a_form_key() {
    use super::super::variants::align_regional_variants;
    use serde_json::json;
    let row = json!({"id":8,"type":"normal","nameJP":"名前","className":"caster","rarity":4});
    let shared = Variants::new();
    let mut regional =
        Variants::from([(8, vec![json!({"ids":[3,4],"noblePhantasms":["本服寶具"]})])]);
    align_regional_variants(&shared, &mut regional);
    let mut entries = expand_servant(&row, &shared).unwrap();
    apply_regional_nps(&mut entries, Server::Tw, &regional);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].variant_key, "8");
    assert!(entries[0].portrait_ids.is_empty());
    assert_eq!(entries[0].recognition_np_names_tw, ["本服寶具"]);
    assert!(entries[0].recognition_np_names_cn.is_empty());
}

#[test]
fn picker_preserves_names_hidden_by_the_display_label_for_literal_search() {
    let row = serde_json::json!({"id":8,"type":"normal","className":"caster","rarity":4,
        "nameCN":"正式中文名","nameCNServer":"国服名","nameJP":"原文","nameTW":"繁體名"});
    let entries = expand_servant(&row, &Variants::new()).unwrap();
    let picker = |server| serde_json::to_value(entries[0].for_picker(server)).unwrap();
    let cn = picker(Server::Cn);
    assert_eq!(cn["name_cn"], "国服名");
    assert_eq!(cn["searchNames"], serde_json::json!(["正式中文名"]));
    let tw = picker(Server::Tw);
    assert_eq!(tw["name_cn"], "繁體名");
    assert!(tw.get("name_cn_server").is_none());
    assert_eq!(
        tw["searchNames"],
        serde_json::json!(["正式中文名", "国服名"])
    );
    let jp = picker(Server::Jp);
    assert_eq!(jp["name_cn"], "正式中文名");
    assert!(jp.get("searchNames").is_none());
    assert_eq!(entries[0].name_cn, "正式中文名");
}
