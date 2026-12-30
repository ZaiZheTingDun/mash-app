//! Mystic-code catalog and skill metadata.

use super::data::display_order;
use super::servants::{string_field, u32_field};
use crate::commands::runtime::resolve_mystic_code_assets_dir;
use crate::Server;
use std::fs;
use std::path::Path;

#[derive(serde::Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) enum MysticCodeSkillMode {
    NeedsTarget,
    NoTarget,
    OrderChange,
    Unknown,
}

#[derive(serde::Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MysticCodeSkillInfo {
    pub(crate) id: u32,
    pub(crate) slot: u32,
    pub(crate) name: String,
    pub(crate) icon_path: Option<String>,
    pub(crate) targeting_mode: MysticCodeSkillMode,
}

#[derive(serde::Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MysticCodeInfo {
    pub(crate) id: u32,
    pub(crate) name: String,
    pub(crate) item_male_path: Option<String>,
    pub(crate) item_female_path: Option<String>,
    pub(crate) master_figure_male_path: Option<String>,
    pub(crate) master_figure_female_path: Option<String>,
    pub(crate) master_face_male_path: Option<String>,
    pub(crate) master_face_female_path: Option<String>,
    pub(crate) skills: Vec<MysticCodeSkillInfo>,
}

fn mystic_code_skill_mode(skill: &serde_json::Value) -> MysticCodeSkillMode {
    let Some(functions) = skill.get("functions").and_then(|value| value.as_array()) else {
        return MysticCodeSkillMode::Unknown;
    };
    let target_types: Vec<&str> = functions
        .iter()
        .filter_map(|function| {
            function
                .get("funcTargetType")
                .and_then(|value| value.as_str())
        })
        .collect();
    if target_types.iter().any(|value| *value == "ptselectOneSub") {
        MysticCodeSkillMode::OrderChange
    } else if target_types
        .iter()
        .any(|value| matches!(*value, "ptOne" | "ptOneOther"))
    {
        MysticCodeSkillMode::NeedsTarget
    } else {
        MysticCodeSkillMode::NoTarget
    }
}

fn mystic_code_item_path(code_dir: &Path, gender: &str) -> Option<String> {
    let path = code_dir.join(format!("item-{gender}.png"));
    path.is_file().then(|| path.to_string_lossy().into_owned())
}

fn master_image_path(code_dir: &Path, kind: &str, gender: &str) -> Option<String> {
    let path = code_dir.join(format!("master-{kind}-{gender}.png"));
    path.is_file().then(|| path.to_string_lossy().into_owned())
}

fn mystic_code_icon_path(assets_root: &Path, skill: &serde_json::Value) -> Option<String> {
    let filename = skill
        .get("icon")
        .and_then(|value| value.as_str())
        .and_then(|value| value.rsplit('/').next())?;
    let path = assets_root.join("icons").join(filename);
    path.is_file().then(|| path.to_string_lossy().into_owned())
}

fn load_mystic_codes_from_dir(root: &Path, server: crate::Server) -> Vec<MysticCodeInfo> {
    let assets_root = root.parent().unwrap_or(root);
    let mut ids = fs::read_dir(root)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| {
            let path = entry.path();
            path.is_dir()
                .then(|| entry.file_name().to_string_lossy().parse::<u32>().ok())
                .flatten()
        })
        .collect::<Vec<_>>();
    ids.sort_unstable();

    ids.into_iter()
        .filter_map(|id| {
            let code_dir = root.join(id.to_string());
            let read = |file: &str| {
                serde_json::from_slice::<serde_json::Value>(&fs::read(code_dir.join(file)).ok()?)
                    .ok()
            };
            let primary = read("mystic-code.json")?;
            let translations: Vec<_> = display_order(server)
                .iter()
                .filter_map(|region| match region {
                    Server::Tw => read("mystic-code-tw.json"),
                    Server::Cn => read("mystic-code-cn.json"),
                    Server::Jp => None,
                })
                .filter(|code| u32_field(code, &["id"]).is_none_or(|value| value == id))
                .collect();
            let name = translations
                .iter()
                .chain([&primary])
                .find_map(|code| string_field(code, &["name"]))
                .unwrap_or_else(|| format!("御主礼装 {id}"));
            let primary_skills = primary.get("skills")?.as_array()?;
            let skills = primary_skills
                .iter()
                .enumerate()
                .filter_map(|(index, skill)| {
                    let slot = index as u32 + 1;
                    let skill_id = u32_field(skill, &["id"])?;
                    let localized = translations
                        .iter()
                        .find_map(|code| {
                            let matching = code
                                .get("skills")?
                                .as_array()?
                                .iter()
                                .find(|other| u32_field(other, &["id"]) == Some(skill_id))?;
                            string_field(matching, &["name"])
                        })
                        .or_else(|| string_field(skill, &["name"]))
                        .unwrap_or_else(|| format!("技能 {slot}"));
                    Some(MysticCodeSkillInfo {
                        id: skill_id,
                        slot,
                        name: localized,
                        icon_path: mystic_code_icon_path(assets_root, skill),
                        targeting_mode: mystic_code_skill_mode(skill),
                    })
                })
                .take(3)
                .collect();
            Some(MysticCodeInfo {
                id,
                name,
                item_male_path: mystic_code_item_path(&code_dir, "male"),
                item_female_path: mystic_code_item_path(&code_dir, "female"),
                master_figure_male_path: master_image_path(&code_dir, "figure", "male"),
                master_figure_female_path: master_image_path(&code_dir, "figure", "female"),
                master_face_male_path: master_image_path(&code_dir, "face", "male"),
                master_face_female_path: master_image_path(&code_dir, "face", "female"),
                skills,
            })
        })
        .collect()
}

#[tauri::command]
pub(crate) fn get_mystic_codes(app: crate::ProfileApp) -> Result<Vec<MysticCodeInfo>, String> {
    let server = *app
        .state::<std::sync::Mutex<crate::Server>>()
        .lock()
        .unwrap();
    mystic_codes_for_server(&app, server)
}

pub(crate) fn mystic_codes_for_server(
    app: &crate::ProfileApp,
    server: crate::Server,
) -> Result<Vec<MysticCodeInfo>, String> {
    let root =
        resolve_mystic_code_assets_dir(app).ok_or_else(|| "未找到御主礼装资源目录".to_string())?;
    Ok(load_mystic_codes_from_dir(&root, server))
}

#[cfg(test)]
mod tests;
