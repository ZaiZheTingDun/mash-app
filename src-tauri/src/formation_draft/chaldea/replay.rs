use super::*;
use catalog::{MysticCodeSkillMode, SkillSelectionEntry, SkillTargetingMode};
use std::collections::VecDeque;

pub(super) trait Skills {
    fn has_code(&self, code: u32) -> bool;
    fn master(&self, code: u32, skill: u32) -> MysticCodeSkillMode;
    fn servant(
        &self,
        id: u32,
        variant: &str,
        skill: u32,
    ) -> (SkillTargetingMode, Option<SkillSelectionEntry>);
}

pub(super) struct GameSkills<'a> {
    app: &'a ProfileApp,
    codes: Vec<catalog::MysticCodeInfo>,
}

impl<'a> GameSkills<'a> {
    pub(super) fn new(app: &'a ProfileApp, server: Server) -> Self {
        Self {
            app,
            codes: catalog::mystic_codes_for_server(app, server).unwrap_or_default(),
        }
    }
}

impl Skills for GameSkills<'_> {
    fn has_code(&self, code: u32) -> bool {
        self.codes.iter().any(|c| c.id == code)
    }
    fn master(&self, code: u32, skill: u32) -> MysticCodeSkillMode {
        self.codes
            .iter()
            .find(|c| c.id == code)
            .and_then(|c| c.skills.iter().find(|s| s.slot == skill))
            .map(|s| s.targeting_mode)
            .unwrap_or(MysticCodeSkillMode::Unknown)
    }
    fn servant(
        &self,
        id: u32,
        variant: &str,
        skill: u32,
    ) -> (SkillTargetingMode, Option<SkillSelectionEntry>) {
        let mode = catalog::get_servant_skill_targeting(self.app.clone(), id, variant.into())
            .ok()
            .and_then(|v| v.into_iter().find(|s| s.skill_num == skill))
            .map(|s| s.targeting_mode)
            .unwrap_or(SkillTargetingMode::Unknown);
        let option = catalog::get_servant_skill_selection(self.app.clone(), id, variant.into())
            .ok()
            .and_then(|v| v.into_iter().find(|s| s.skill_num == skill));
        (mode, option)
    }
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Choices {
    replace_member_indexes: VecDeque<[u32; 2]>,
    skill_act_select_selections: VecDeque<Option<u32>>,
    td_type_changes: VecDeque<Value>,
}

fn color(value: &Value) -> Result<Card, String> {
    match value
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| value.to_string())
        .as_str()
    {
        "1" | "arts" => Ok(Card::Arts),
        "2" | "buster" => Ok(Card::Buster),
        "3" | "quick" => Ok(Card::Quick),
        _ => Err("无法识别指令卡颜色".into()),
    }
}

impl Choices {
    fn select(&mut self, entry: SkillSelectionEntry) -> Result<SkillSelection, String> {
        let index = match entry.selection_type.as_str() {
            "SelectAddInfo" => self
                .skill_act_select_selections
                .pop_front()
                .flatten()
                .ok_or("缺少技能选项")?,
            "commandTypeSelfTreasureDevice" => {
                match color(&self.td_type_changes.pop_front().ok_or("缺少宝具卡色选项")?)? {
                    Card::Quick => 0,
                    Card::Arts => 1,
                    Card::Buster => 2,
                    Card::Np => unreachable!(),
                }
            }
            _ => return Err("无法对应这项特殊技能选择".into()),
        };
        let option = entry
            .options
            .iter()
            .find(|o| o.index == index)
            .ok_or("技能选项超出范围")?;
        Ok(SkillSelection {
            selection_type: entry.selection_type,
            index,
            option_count: Some(entry.options.len() as u32),
            label: Some(option.label.clone()),
        })
    }
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Targets {
    player_target: Option<u32>,
    enemy_target: Option<u32>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum Step {
    Skill {
        svt: Option<u32>,
        skill: u32,
        #[serde(default)]
        options: Targets,
    },
    Attack {
        #[serde(default)]
        attacks: Vec<Attack>,
        #[serde(default)]
        options: Targets,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Attack {
    svt: u32,
    #[serde(default, rename = "isTD")]
    np: bool,
    #[serde(default)]
    card_type: Value,
    #[serde(default)]
    critical: bool,
}

fn front(index: u32) -> Result<u32, String> {
    if index >= 3 {
        return Err("前排位置超出范围".into());
    }
    Ok(index + 1)
}

fn skill_action(
    party: &DraftParty,
    skills: &impl Skills,
    choices: &mut Choices,
    svt: Option<u32>,
    skill: u32,
    options: Targets,
    warnings: &mut Vec<String>,
) -> Result<(Action, String), String> {
    let skill = front(skill)?;
    // Laplace includes the current ally cursor even on skills that need no target.
    let target = || front(options.player_target.unwrap_or(0));
    if let Some(svt) = svt {
        let slot = front(svt)?;
        let member = party.skill_member(slot)?;
        let (mode, selection) = skills.servant(
            member.servant_id.ok_or("未指定从者")?,
            member.variant.ok_or("未指定从者形态")?,
            skill,
        );
        let target = match mode {
            SkillTargetingMode::NoTarget => None,
            SkillTargetingMode::NeedsTarget => Some(target()?),
            _ => {
                warnings.push(format!("请核对前排 {slot} 号位技能 {skill} 的目标"));
                options.player_target.map(front).transpose()?
            }
        };
        let selection = selection.map(|entry| choices.select(entry)).transpose()?;
        let mut label = format!("{slot} 号位技能 {skill}");
        if let Some(s) = &selection {
            label.push_str(&format!("（选项 {}）", s.index + 1));
        }
        if let Some(t) = target {
            label.push_str(&format!(" → {t} 号位"));
        }
        Ok((party.servant_action(slot, skill, target, selection)?, label))
    } else {
        let code = party.project.mystic_code_id.ok_or("缺少御主礼装")?;
        let mut label = format!("御主技能 {skill}");
        let (target, swap) = match skills.master(code, skill) {
            MysticCodeSkillMode::OrderChange => {
                let [a, b] = choices
                    .replace_member_indexes
                    .pop_front()
                    .ok_or("缺少换人位置")?;
                let front_slot = front(a)?;
                let back_slot = front(b)? + 3;
                label = format!("换人 {front_slot} ↔ {back_slot}");
                (
                    None,
                    Some(DraftOrderChange {
                        front_slot,
                        back_slot,
                    }),
                )
            }
            MysticCodeSkillMode::NeedsTarget => (Some(target()?), None),
            MysticCodeSkillMode::NoTarget => (None, None),
            MysticCodeSkillMode::Unknown => {
                return Err(format!("无法核对御主礼装 #{code} 的技能 {skill}"))
            }
        };
        if let Some(t) = target {
            label.push_str(&format!(" → {t} 号位"));
        }
        Ok((party.equipment_action(skill, target, swap)?, label))
    }
}

pub(super) fn compile(
    project: &Project,
    skills: &impl Skills,
    records: &[Value],
    delegate: Option<Value>,
    warnings: &mut Vec<String>,
) -> Result<(Vec<ResolvedTurn>, Vec<String>), String> {
    let mut party = DraftParty::new(project);
    let mut choices: Choices = delegate
        .map(serde_json::from_value)
        .transpose()
        .map_err(|_| "无法理解换人或技能选择记录")?
        .unwrap_or_default();
    let mut turns = vec![];
    let mut details = vec![];
    let mut labels = vec![];
    let mut actions = vec![];
    let mut enemy = None;
    let mut crit = false;
    for (i, raw) in records.iter().enumerate() {
        let location = format!("第 {} 回合（记录 {}）", turns.len() + 1, i + 1);
        let step: Step = serde_json::from_value(raw.clone()).map_err(|_| {
            format!(
                "{location} 无法识别的操作 {}",
                raw["type"].as_str().unwrap_or("未知")
            )
        })?;
        let options = match &step {
            Step::Skill { options, .. } | Step::Attack { options, .. } => options,
        };
        let mut attack_target = None;
        if let Some(index) = options.enemy_target {
            // Enemy cards in each row run right-to-left in Laplace.
            let slot = [3, 2, 1, 6, 5, 4]
                .get(index as usize)
                .ok_or_else(|| format!("{location} 敌方位置无效"))?;
            if enemy != Some(index) {
                // Skill targets must take effect before the skill. Only a new
                // target at card selection belongs to the separate attack step.
                let target = Some(format!("enemy_{slot}"));
                if matches!(step, Step::Attack { .. }) {
                    attack_target = target;
                } else {
                    actions.push(Action::EnemyTarget {
                        id: new_id(),
                        target,
                    });
                }
                labels.push(format!("敌方 {slot} 号位"));
            }
            enemy = Some(index);
        }
        match step {
            Step::Skill {
                svt,
                skill,
                options,
            } => {
                let (action, label) =
                    skill_action(&party, skills, &mut choices, svt, skill, options, warnings)
                        .map_err(|e| format!("{location} {e}"))?;
                party
                    .apply_action(&action)
                    .map_err(|e| format!("{location} {e}"))?;
                actions.push(action);
                labels.push(label);
            }
            Step::Attack { attacks, .. } => {
                let mut cards = vec![];
                for attack in attacks {
                    // An automatically triggered Extra Attack is not a fourth selectable card.
                    if !attack.np && (attack.card_type == 4 || attack.card_type == "extra") {
                        continue;
                    }
                    let slot = front(attack.svt).map_err(|e| format!("{location} {e}"))?;
                    let card = if attack.np {
                        Card::Np
                    } else {
                        color(&attack.card_type).map_err(|e| format!("{location} {e}"))?
                    };
                    let name = match card {
                        Card::Np => "宝具",
                        Card::Quick => "绿卡",
                        Card::Arts => "蓝卡",
                        Card::Buster => "红卡",
                    };
                    labels.push(format!("{slot} 号位{name}"));
                    crit |= attack.critical;
                    cards.push(
                        party
                            .resolve_attack(slot, card)
                            .map_err(|e| format!("{location} {e}"))?,
                    );
                }
                if cards.len() > 3 {
                    return Err(format!("{location} 出卡超过三张"));
                }
                if cards.is_empty() {
                    labels.push("自动出卡".into());
                }
                let turn = ResolvedTurn {
                    actions: std::mem::take(&mut actions),
                    enemy_target: attack_target,
                    attacks: cards,
                };
                party.finish_turn(&turn);
                turns.push(turn);
                details.push(labels.join(" · "));
                labels.clear();
                enemy = None;
            }
        }
    }
    if !actions.is_empty() {
        return Err("末尾技能缺少对应的出卡回合".into());
    }
    if !choices.replace_member_indexes.is_empty() {
        return Err("有未能匹配的换人记录".into());
    }
    if !choices.skill_act_select_selections.is_empty() || !choices.td_type_changes.is_empty() {
        warnings.push("存在未匹配的技能选项，请核对特殊技能".into());
    }
    if crit {
        warnings.push("只导入出卡优先级，无法保证模拟中的暴击".into());
    }
    Ok((turns, details))
}
