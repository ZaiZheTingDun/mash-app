//! Resolve Laplace recordings once, then build commands for the selected mode.
use super::*;
use crate::{GrandClass, Server};
use serde_json::Value;

mod grand;
mod replay;
mod source;
pub(crate) use source::Cache;

#[derive(Deserialize)]
struct Share {
    team: Team,
    quest: Option<Quest>,
    #[serde(default)]
    actions: Vec<Value>,
    delegate: Option<Value>,
}

#[derive(Deserialize)]
struct Quest {
    id: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Team {
    name: Option<String>,
    on_field_svts: Vec<Option<Servant>>,
    #[serde(default)]
    backup_svts: Vec<Option<Servant>>,
    mystic_code: Option<MysticCode>,
}

#[derive(Deserialize)]
struct MysticCode {
    #[serde(rename = "mysticCodeId")]
    id: Option<u32>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Servant {
    svt_id: Option<u32>,
    support_type: Option<String>,
    limit_count: Option<u32>,
    lv: Option<u32>,
    td_lv: Option<u32>,
    skill_lvs: Vec<u32>,
    append_lvs: Vec<u32>,
    grand_svt: bool,
    class_board_data: Option<ClassBoard>,
    ce_id: Option<u32>,
    ce_limit_break: bool,
    equip1: Option<Equip>,
    equip2: Option<Equip>,
    equip3: Option<Equip>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct ClassBoard {
    grand_bond_equip_skill_change: Option<bool>,
    class_board_squares: Option<HashSet<u32>>,
    grand_class_board_squares: Option<HashSet<u32>>,
    class_statistics: Option<Vec<ClassStatistic>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClassStatistic {
    class_id: Option<u32>,
    #[serde(rename = "type")]
    kind: Option<u32>,
    type_val: Option<u32>,
}

impl ClassBoard {
    fn score(&self, class_id: Option<u32>) -> Option<u32> {
        // Chaldea's enhancedSquareNum (type 1) may be populated even when
        // the simulation omits the individual squares for this class.
        self.class_statistics
            .iter()
            .flatten()
            .filter(|s| s.kind == Some(1) && class_id.is_some() && s.class_id == class_id)
            .filter_map(|s| s.type_val)
            .filter(|v| (1..=62).contains(v))
            .max()
            .or_else(|| Self::unlocked(&self.class_board_squares, 62))
    }

    fn unlocked(squares: &Option<HashSet<u32>>, max: u32) -> Option<u32> {
        let count = squares.as_ref()?.len() as u32;
        (1..=max).contains(&count).then_some(count)
    }
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Equip {
    id: Option<u32>,
    limit_break: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Preview {
    team_id: Option<u64>,
    quest_id: Option<u32>,
    support_slot: usize,
    support_choices: Vec<usize>,
    warnings: Vec<String>,
    turns: Vec<String>,
}

pub(crate) fn preview(
    app: &ProfileApp,
    cache: &Cache,
    text: &str,
    server: Server,
    support_slot: Option<usize>,
) -> Result<Option<(Recording, Preview)>, String> {
    let Some(source) = source::parse(text)? else {
        return Ok(None);
    };
    let (share, id) = cache.read(source)?;
    convert(
        share,
        id,
        server,
        support_slot,
        &replay::GameSkills::new(app, server),
    )
    .map(Some)
}

fn convert(
    share: Share,
    id: Option<u64>,
    server: Server,
    support_slot: Option<usize>,
    skills: &impl replay::Skills,
) -> Result<(Recording, Preview), String> {
    let mut team = share.team;
    let quest_id = share.quest.map(|q| q.id);
    let name = team
        .name
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| match (id, quest_id) {
            (Some(id), _) => format!("Chaldea #{id}"),
            (_, Some(q)) => format!("Chaldea 关卡 {q}"),
            _ => "Chaldea 编队".into(),
        });
    if team.on_field_svts.len() > 3 || team.backup_svts.len() > 3 {
        return Err("Chaldea 前排和后排各最多三人".into());
    }
    team.on_field_svts.resize_with(3, || None);
    team.on_field_svts.extend(team.backup_svts);
    let members = team.on_field_svts;
    let mut warnings = vec![];
    let support_choices: Vec<usize> = (1..=6)
        .filter(|slot| {
            let mut ids = HashSet::new();
            members
                .iter()
                .enumerate()
                .filter(|(i, _)| i + 1 != *slot)
                .filter_map(|(_, m)| m.as_ref()?.svt_id)
                .all(|id| id == 0 || ids.insert(id))
        })
        .collect();
    let support = support_position(&members, support_slot, &support_choices, &mut warnings)?;
    let mut project = projects::new_project(name, false, Default::default());
    project.slots.swap(2, support);
    project.mystic_code_id = team.mystic_code.and_then(|m| m.id).filter(|id| *id != 0);
    if let Some(code) = project.mystic_code_id {
        if !skills.has_code(code) {
            warnings.push(format!("无法核对御主礼装 #{code}，请检查当前区服资源"));
        }
    }
    let catalog = catalog::selectable_servants_for_server(server)?;
    let mut owned = HashSet::new();
    let mut ambiguous = false;
    for (i, member) in members.into_iter().enumerate() {
        let Some(s) = member else { continue };
        let slot = &mut project.slots[i];
        let number = i + 1;
        let servant = if let Some(atlas) = s.svt_id.filter(|id| *id > 0) {
            let mut variants = catalog.iter().filter(|v| v.atlas_id == atlas);
            let first = variants.next();
            if first.is_none() {
                warnings.push(format!(
                    "第 {number} 位从者 #{atlas} 未在当前目录中找到，已留空"
                ));
                ambiguous = true;
            }
            if variants.next().is_some() {
                let face = s.limit_count.map(|n| match n {
                    0 => 1,
                    1 | 2 => 2,
                    3 => 3,
                    _ => n,
                });
                let matched = catalog.iter().find(|v| {
                    v.atlas_id == atlas && face.is_some_and(|n| v.portrait_ids.contains(&n))
                });
                if matched.is_none() {
                    warnings.push(format!("请核对第 {number} 位的从者形态"));
                }
                matched.or(first)
            } else {
                first
            }
        } else {
            None
        };
        let mut equip = [
            s.equip1.unwrap_or_default(),
            s.equip2.unwrap_or_default(),
            s.equip3.unwrap_or_default(),
        ];
        if equip[0].id.is_none() {
            equip[0] = Equip {
                id: s.ce_id,
                limit_break: s.ce_limit_break,
            };
        }
        let mut ces = [None; 3];
        for (j, e) in equip.iter().enumerate() {
            if let Some(atlas) = e.id.filter(|id| *id > 0) {
                match catalog::essence_collection_number(server, atlas) {
                    Ok(Some(id)) => ces[j] = Some(id),
                    Ok(None) => warnings.push(format!(
                        "第 {number} 位礼装 #{atlas} 未在当前目录中找到，已留空"
                    )),
                    Err(_) => warnings.push(format!(
                        "暂时无法读取第 {number} 位礼装 #{atlas} 的目录，已留空"
                    )),
                }
            }
        }
        slot.craft_essence_id = ces[0];
        slot.craft_essence_ids = ces[0].into_iter().collect();
        if i == support {
            project.support_servant_id = servant.map(|v| v.id);
            project.support_servant_variant_key = servant.map(|v| v.variant_key.clone());
            project.support_servant_level_min = s.lv.filter(|v| (1..=120).contains(v));
            project.support_noble_phantasm_level_min = s.td_lv.filter(|v| (1..=5).contains(v));
            let level = |v: Option<&u32>| v.copied().filter(|l| (1..=10).contains(l));
            project.support_skill_level_mins = std::array::from_fn(|i| level(s.skill_lvs.get(i)));
            project.support_append_skill_level_mins =
                std::array::from_fn(|i| level(s.append_lvs.get(i)));
            if let (Some(servant), Some(board)) = (servant, &s.class_board_data) {
                project.support_star_map_score_min = board.score(servant.class_id);
                if s.grand_svt {
                    project.support_grand_star_map_score_min =
                        ClassBoard::unlocked(&board.grand_class_board_squares, 16);
                }
            }
            slot.craft_essence_mlb_required = equip[0].limit_break;
            if s.grand_svt {
                project.support_grand_mode = true;
                if ces[1].is_some() {
                    project.support_grand_bond_ce_mode = match s
                        .class_board_data
                        .and_then(|board| board.grand_bond_equip_skill_change)
                    {
                        Some(true) => crate::SupportGrandBondCeMode::BondNp,
                        Some(false) => crate::SupportGrandBondCeMode::Bond,
                        None => crate::SupportGrandBondCeMode::Any,
                    };
                }
                project.support_grand_craft_essence_ids = ces;
                project.support_grand_craft_essence_id_lists =
                    ces.map(|ce| ce.into_iter().collect());
                project.support_grand_craft_essence_mlb_required = equip.map(|e| e.limit_break);
            }
        } else if let Some(v) = servant {
            if !owned.insert(v.id) {
                return Err(format!("第 {number} 位与自有从者重复，请核对助战位置"));
            }
            slot.servant_id = Some(v.id);
            slot.servant_variant_key = Some(v.variant_key.clone());
            slot.owned_craft_essence_mlb = ces[0].map(|_| equip[0].limit_break);
            if s.grand_svt {
                slot.owned_grand_mode = true;
                slot.owned_grand_bond_craft_essence_id = ces[1];
                slot.owned_grand_craft_essence_id = ces[2];
                slot.owned_grand_craft_essence_mlb = ces[2].map(|_| equip[2].limit_break);
            }
        }
    }
    if owned.is_empty() && project.support_servant_id.is_none() {
        return Err("未识别到可导入的从者，请检查分享内容和当前区服资源".into());
    }
    let mut turns = vec![];
    let mut summaries = vec![];
    if !share.actions.is_empty() && !ambiguous {
        match replay::compile(
            &project,
            skills,
            &share.actions,
            share.delegate,
            &mut warnings,
        ) {
            Ok((converted, details)) => {
                turns = converted;
                summaries = details;
            }
            Err(error) => warnings.push(format!("{error}。未导入战斗指令，请在创建后手动编排")),
        }
    } else if ambiguous && !share.actions.is_empty() {
        warnings.push("从者信息不完整，未导入战斗指令".into());
    }
    Ok((
        Recording { project, turns },
        Preview {
            team_id: id,
            quest_id,
            support_slot: support + 1,
            support_choices,
            warnings,
            turns: summaries,
        },
    ))
}

fn support_position(
    members: &[Option<Servant>],
    requested: Option<usize>,
    choices: &[usize],
    warnings: &mut Vec<String>,
) -> Result<usize, String> {
    if choices.is_empty() {
        return Err("有多组重复的自有从者，无法对应到一个助战位".into());
    }
    if let Some(slot) = requested {
        return choices
            .contains(&slot)
            .then(|| slot - 1)
            .ok_or_else(|| "请选择第 1 至 6 位助战".into());
    }
    let mut marked = vec![];
    let mut duplicate = None;
    let mut ids = HashSet::new();
    for (i, member) in members.iter().enumerate() {
        let Some(s) = member else { continue };
        match s.support_type.as_deref() {
            Some("friend") => marked.push(i),
            Some("npc") => {
                marked.push(i);
                warnings.push("剧情助战无法直接借用，请核对助战条件".into());
            }
            _ => {}
        }
        if s.svt_id.is_some_and(|id| id != 0 && !ids.insert(id)) {
            duplicate = Some(i);
        }
    }
    if let [i] = marked[..] {
        if choices.contains(&(i + 1)) {
            return Ok(i);
        }
    }
    let index = duplicate.unwrap_or(2);
    warnings.push(format!("未标明唯一助战，暂选第 {} 位，请核对", index + 1));
    Ok(index)
}

/// Keep the preview independent of the mode selected at import time.
pub(crate) struct Recording {
    pub(crate) project: Project,
    turns: Vec<ResolvedTurn>,
}

impl Recording {
    pub(crate) fn to_entry(
        &self,
        new_waves: Option<&[bool]>,
        grand_class: Option<GrandClass>,
    ) -> Result<projects::ConfigExportEntry, String> {
        let turns = match new_waves {
            Some([]) => vec![], // Only import the lineup.
            Some(waves) if waves.len() != self.turns.len() => {
                return Err("回合数与预览不一致，请重新读取".into());
            }
            _ => self.turns.clone(),
        };
        let mut project = self.project.clone();
        let mut battle_scenes: Vec<BattleScene> = vec![];
        let mut advanced_battle_scenes = vec![];
        if let Some(class) = grand_class {
            grand::configure(&mut project, class);
            if !turns.is_empty() {
                advanced_battle_scenes.push(grand::scene(turns));
            }
        } else {
            // Laplace records turns, not wave boundaries. Only merge on an explicit edit.
            for (i, turn) in turns.into_iter().map(ResolvedTurn::into_normal).enumerate() {
                let start = new_waves.is_none_or(|waves| waves[i]);
                if let Some(previous) = battle_scenes.last_mut().filter(|_| !start) {
                    previous.turns.push(turn);
                } else {
                    battle_scenes.push(scene(vec![turn]));
                }
            }
        }
        Ok(projects::ConfigExportEntry {
            project,
            battle_scenes,
            advanced_battle_scenes,
        })
    }
}

#[cfg(test)]
pub(crate) mod tests;
