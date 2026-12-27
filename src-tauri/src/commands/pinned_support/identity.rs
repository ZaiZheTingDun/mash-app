//! Catalog identification is solely for the portrait and the compatibility
//! warning. Even an unknown identity retains the original matching images.
use super::{PinnedSupport, ProfileApp, Project, ServantInfo, Server, SupportCaptureRow};
use crate::commands::catalog::{
    face_template_stage, is_selectable_servant_type, localized_variant_name, normalize_jp_key,
    pick_faces_desc_in, portrait_id_is_allowed,
};
use crate::commands::runtime::{resolve_resource_image_path, resolve_servant_assets_dir};
use crate::screen::SidecarClient;
use std::collections::HashMap;
use std::path::PathBuf;

pub(super) fn name(servant: &ServantInfo) -> String {
    localized_variant_name(servant, Server::Cn)
}

pub(super) fn label(raw: &str) -> String {
    raw.trim()
        .trim_start_matches("从者")
        .trim_start_matches([' ', '：', ':'])
        .to_owned()
}

fn key(raw: &str) -> String {
    normalize_jp_key(raw)
        .chars()
        .filter(|ch| ch.is_alphanumeric())
        .collect()
}

fn np_key(raw: &str) -> String {
    let text = normalize_jp_key(raw);
    let text = text.trim_start_matches("宝具");
    let end = ["等级", "Lv.", "LV."]
        .iter()
        .filter_map(|suffix| text.find(suffix))
        .min()
        .unwrap_or(text.len());
    key(&text[..end])
}

fn configured(servant: &ServantInfo, project: &Project) -> bool {
    Some(servant.id) == project.support_servant_id
        && project
            .support_servant_variant_key
            .as_ref()
            .is_none_or(|k| k == &servant.variant_key)
}

pub(super) fn warning(
    target: &PinnedSupport,
    project: &Project,
    catalog: &[ServantInfo],
) -> Option<String> {
    let Some(actual) = target.servant_id else {
        return Some("无法确认是否与配置一致，请检查技能和出卡".into());
    };
    let expected = project.support_servant_id?;
    if actual == expected
        && (project.support_servant_variant_key.is_none()
            || project.support_servant_variant_key == target.variant_key)
    {
        return None;
    }
    let configured = catalog.iter().find(|s| configured(s, project));
    let mut original = configured
        .map(name)
        .unwrap_or_else(|| format!("从者 #{expected}"));
    let mut selected = target.servant_name.clone();
    if original == selected {
        let detail = |id, variant: Option<&str>| {
            catalog
                .iter()
                .find(|s| s.id == id && Some(s.variant_key.as_str()) == variant)
                .map(|s| format!("（{}，{}）", s.class, s.variant_key))
                .unwrap_or_else(|| format!("（#{id}）"))
        };
        original += &detail(expected, configured.map(|s| s.variant_key.as_str()));
        selected += &detail(actual, target.variant_key.as_deref());
    }
    Some(format!(
        "固定的是{selected}，战斗仍按{original}的指令执行，请检查技能和出卡。"
    ))
}

struct Candidate<'a> {
    servant: &'a ServantInfo,
    name_matches: bool,
    np_matches: bool,
}

fn candidates<'a>(
    row: &SupportCaptureRow,
    catalog: &'a [ServantInfo],
    project: &Project,
) -> Vec<Candidate<'a>> {
    let observed = key(&label(&row.servant_name));
    let np = np_key(&row.np_name);
    let mut hits = Vec::new();
    for servant in catalog
        .iter()
        .filter(|s| is_selectable_servant_type(&s.servant_type))
    {
        let name_matches = !observed.is_empty()
            && (key(&name(servant)) == observed
                || servant
                    .recognition_names_cn
                    .iter()
                    .any(|n| key(n) == observed));
        let np_matches =
            !np.is_empty() && servant.recognition_np_names_cn.iter().any(|n| key(n) == np);
        if name_matches || np_matches {
            hits.push(Candidate {
                servant,
                name_matches,
                np_matches,
            });
        }
    }
    // Check the configured variant first, but never break a tie in its favour.
    hits.sort_by_key(|c| !configured(c.servant, project));
    hits
}

// Each face (including costumes) votes for a variant. Multiple templates
// belonging to one variant or class do not compete with each other.
fn strongest<'a>(
    owners: &[&'a str],
    scores: &[Option<f64>],
    threshold: f64,
    margin: f64,
) -> Option<&'a str> {
    if owners.len() != scores.len() {
        return None;
    }
    let mut best = HashMap::<&str, f64>::new();
    for (&owner, &score) in owners.iter().zip(scores) {
        if let Some(value) = score.filter(|n| n.is_finite()) {
            let current = best.entry(owner).or_default();
            *current = current.max(value);
        }
    }
    let (&winner, &score) = best.iter().max_by(|a, b| a.1.total_cmp(b.1))?;
    (score >= threshold
        && best
            .iter()
            .all(|(&owner, &other)| owner == winner || score - other >= margin))
    .then_some(winner)
}

fn class_files(class: &str) -> [String; 2] {
    let class = class.to_ascii_lowercase().replace(' ', "");
    let (gold, silver) = match class.as_str() {
        "mooncancer" => ("mooncell", "mooncell"),
        "pretender" => ("prentender", "pretender"),
        "foreigner" => ("forigner", "foreigner"),
        other => (other, other),
    };
    [
        format!("class/gold_{gold}.png"),
        format!("class/silver_{silver}.png"),
    ]
}

fn resolve<'a>(
    hits: &[Candidate<'a>],
    face: Option<&str>,
    class: Option<&str>,
) -> Option<&'a ServantInfo> {
    let has_name = hits.iter().any(|c| c.name_matches);
    let has_np = hits.iter().any(|c| c.np_matches);
    // A lone OCR label may be a truncated name. Require corroboration.
    if !(has_name && has_np) && face.is_none() && class.is_none() {
        return None;
    }
    let mut matches = hits.iter().filter(|c| {
        (!has_name || c.name_matches)
            && (!has_np || c.np_matches)
            && face.is_none_or(|v| v == c.servant.variant_key)
            && class.is_none_or(|v| v == c.servant.class)
    });
    let matched = matches.next()?;
    matches.next().is_none().then_some(matched.servant)
}

pub(super) fn identify<'a>(
    app: &ProfileApp,
    client: &mut SidecarClient,
    row: &SupportCaptureRow,
    catalog: &'a [ServantInfo],
    project: &Project,
) -> Option<&'a ServantInfo> {
    let hits = candidates(row, catalog, project);
    if hits.is_empty() || row.reference.is_none() {
        return None;
    }
    let mut faces: Vec<PathBuf> = Vec::new();
    let mut variants = Vec::new();
    let mut classes = Vec::new();
    let mut class_names = Vec::new();
    let assets = resolve_servant_assets_dir(app);
    for hit in &hits {
        let s = hit.servant;
        if let Some(root) = &assets {
            for path in pick_faces_desc_in(&root.join(s.id.to_string())) {
                if portrait_id_is_allowed(&s.portrait_ids, face_template_stage(&path)) {
                    faces.push(path);
                    variants.push(s.variant_key.as_str());
                }
            }
        }
        if !class_names.contains(&s.class.as_str()) {
            for file in class_files(&s.class) {
                if let Some(path) = resolve_resource_image_path(app, &file) {
                    classes.push(path);
                    class_names.push(s.class.as_str());
                }
            }
        }
    }
    if !faces.is_empty() || !classes.is_empty() {
        if let Ok(scores) = client.compare_pinned_support_assets(row, &faces, &classes) {
            let face = strongest(&variants, &scores.face_scores, 0.90, 0.05);
            let class = strongest(&class_names, &scores.class_scores, 0.75, 0.10);
            return resolve(&hits, face, class);
        }
    }
    resolve(&hits, None, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{catalog::servants_data_for_server, projects::new_project};
    use crate::GrandClass;

    fn servant(id: u32, name: &str, np: &str, class: &str) -> ServantInfo {
        let mut s = servants_data_for_server(Server::Cn).unwrap()[0].clone();
        s.id = id;
        s.variant_key = format!("{id}:1");
        s.servant_type = "normal".into();
        s.name_cn = name.into();
        s.name_cn_server = None;
        s.recognition_names_cn = vec![name.into()];
        s.recognition_np_names_cn = vec![np.into()];
        s.class = class.into();
        s
    }

    fn row(name: &str, np: &str) -> SupportCaptureRow {
        SupportCaptureRow {
            master_name: "☆".into(),
            servant_name: name.into(),
            np_name: np.into(),
            avatar_png: Some("image".into()),
            class_png: None,
            reference: None,
            preview_png: String::new(),
        }
    }

    #[test]
    fn exact_np_class_and_costume_votes_disambiguate_without_preferring_the_configuration() {
        let mut p = new_project("同名".into(), false, GrandClass::Caster);
        p.support_servant_id = Some(1);
        let mut catalog = vec![
            servant(2, "同名", "不一样的宝具", "Saber"),
            servant(1, "同名", "相同宝具", "Caster"),
        ];
        let r = row("从者：同名", "宝具 不一样的·宝具 等级5");
        let matches = candidates(&r, &catalog, &p);
        assert_eq!(matches[0].servant.id, 1);
        assert_eq!(resolve(&matches, None, None).unwrap().id, 2);
        assert!(resolve(&matches, Some("1:1"), None).is_none());
        let r = row("同名", "");
        let matches = candidates(&r, &catalog, &p);
        assert!(resolve(&matches, None, None).is_none());
        assert_eq!(resolve(&matches, None, Some("Saber")).unwrap().id, 2);
        assert!(resolve(&matches, Some("1:1"), Some("Saber")).is_none());
        let mut second_form = catalog[1].clone();
        second_form.variant_key = "1:2".into();
        catalog.push(second_form);
        let matches = candidates(&row("同名", "相同宝具"), &catalog, &p);
        assert!(resolve(&matches, None, Some("Caster")).is_none());
        let owners = ["1:1", "1:2", "1:2"];
        let face = strongest(&owners, &[Some(0.7), Some(0.98), Some(0.99)], 0.9, 0.05);
        assert_eq!(resolve(&matches, face, None).unwrap().variant_key, "1:2");
        assert!(strongest(&owners, &[Some(0.96), Some(0.98), None], 0.9, 0.05).is_none());
        assert!(strongest(&owners, &[None, None, None], 0.9, 0.05).is_none());
        assert!(strongest(&owners, &[Some(0.65), None, None], 0.9, 0.05).is_none());
        assert!(candidates(&r, &[], &p).is_empty());
        assert!(candidates(&row("同", ""), &catalog, &p).is_empty());
    }

    #[test]
    fn warning_rechecks_current_configuration_and_keeps_unknown_distinct_from_mismatch() {
        let mut p = new_project("队伍".into(), false, GrandClass::Caster);
        let mut target = crate::pinned_support::test_target();
        let catalog = [
            servant(150, "梅林", "永世隔绝的理想乡", "Caster"),
            servant(316, "奥伯龙", "梦之童话", "Pretender"),
        ];
        assert!(warning(&target, &p, &catalog).is_none());
        p.support_servant_id = Some(150);
        assert!(warning(&target, &p, &catalog).is_none());
        p.support_servant_id = Some(316);
        let message = warning(&target, &p, &catalog).unwrap();
        assert!(
            message.contains("梅林")
                && message.contains("奥伯龙")
                && message.contains("技能和出卡")
        );
        std::sync::Arc::get_mut(&mut target).unwrap().servant_id = None;
        let message = warning(&target, &p, &[]).unwrap();
        assert_eq!(message, "无法确认是否与配置一致，请检查技能和出卡");
        p.support_servant_id = None;
        assert_eq!(warning(&target, &p, &[]), Some(message));
    }
}
