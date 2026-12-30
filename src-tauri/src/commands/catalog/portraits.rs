//! Servant portrait and face asset selection.

use super::servants::{shared_servants, ServantInfo};
use crate::commands::projects::update_app_ui_settings;
use crate::commands::runtime::resolve_servant_assets_dir;
use crate::paths::AppUiSettings;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Return the first available portrait in natural numeric order.
pub(crate) fn pick_portrait_in(servant_dir: &Path) -> Option<PathBuf> {
    list_portraits_in(servant_dir)
        .into_iter()
        .next()
        .map(|(_, path)| path)
}

pub(crate) fn pick_portrait_by_id_in(servant_dir: &Path, portrait_id: u32) -> Option<PathBuf> {
    let candidate = servant_dir.join(format!("narrow_servant_{portrait_id}.png"));
    candidate.is_file().then_some(candidate)
}

pub(crate) fn pick_face_in(servant_dir: &Path) -> Option<PathBuf> {
    pick_faces_desc_in(servant_dir).into_iter().next_back()
}

pub(crate) fn pick_faces_desc_in(servant_dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(servant_dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| is_face_template_path(path))
        .collect();
    paths.sort_by(|a, b| face_template_stage(b).cmp(&face_template_stage(a)));
    paths
}

fn is_face_template_path(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_prefix("face_servant_")?.strip_suffix(".png"))
        .and_then(|id| id.parse::<u32>().ok())
        .is_some()
}

pub(crate) fn face_template_stage(path: &Path) -> u32 {
    path.file_stem()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_prefix("face_servant_"))
        .and_then(|name| name.parse::<u32>().ok())
        .unwrap_or(0)
}

fn pick_face_by_id_in(servant_dir: &Path, face_id: u32) -> Option<PathBuf> {
    let candidate = servant_dir.join(format!("face_servant_{face_id}.png"));
    candidate.is_file().then_some(candidate)
}

/// Enumerate all `narrow_servant_*.png` files in `servant_dir` in
/// natural numeric order, returning `(id, path)` pairs.
pub(crate) fn list_portraits_in(servant_dir: &Path) -> Vec<(u32, PathBuf)> {
    let Ok(entries) = fs::read_dir(servant_dir) else {
        return Vec::new();
    };
    let mut portraits: Vec<(u32, PathBuf)> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter_map(|path| {
            let name = path.file_name()?.to_str()?;
            let stem = name.strip_prefix("narrow_servant_")?.strip_suffix(".png")?;
            let id = stem.parse::<u32>().ok()?;
            Some((id, path))
        })
        .collect();
    portraits.sort_by_key(|(id, _)| *id);
    portraits
}

pub(crate) fn portrait_id_is_allowed(allowed_ids: &[u32], portrait_id: u32) -> bool {
    allowed_ids.is_empty() || allowed_ids.contains(&portrait_id)
}

pub(crate) fn list_portraits_for_ids_in(
    servant_dir: &Path,
    allowed_ids: &[u32],
) -> Vec<(u32, PathBuf)> {
    list_portraits_in(servant_dir)
        .into_iter()
        .filter(|(id, _)| portrait_id_is_allowed(allowed_ids, *id))
        .collect()
}

// `face_id` represents the collection for catalog names and legacy callers.
// A known collection defaults to its first image; only saved choices override it.
pub(crate) fn pick_portrait_for_ids_with_preferences_in(
    servant_dir: &Path,
    global_id: Option<u32>,
    face_id: Option<u32>,
    allowed_ids: &[u32],
) -> Option<PathBuf> {
    global_id
        .filter(|id| portrait_id_is_allowed(allowed_ids, *id))
        .and_then(|id| pick_portrait_by_id_in(servant_dir, id))
        .or_else(|| {
            face_id
                .filter(|_| allowed_ids.is_empty())
                .and_then(|id| pick_portrait_by_id_in(servant_dir, id))
        })
        .or_else(|| {
            if allowed_ids.is_empty() {
                pick_portrait_in(servant_dir)
            } else {
                list_portraits_for_ids_in(servant_dir, allowed_ids)
                    .into_iter()
                    .next()
                    .map(|(_, path)| path)
            }
        })
}

pub(crate) fn pick_portrait_with_preferences_in(
    servant_dir: &Path,
    global_id: Option<u32>,
    face_id: Option<u32>,
) -> Option<PathBuf> {
    pick_portrait_for_ids_with_preferences_in(servant_dir, global_id, face_id, &[])
}

pub(crate) fn pick_face_for_ids_with_preferences_in(
    servant_dir: &Path,
    global_id: Option<u32>,
    face_id: Option<u32>,
    allowed_ids: &[u32],
) -> Option<PathBuf> {
    global_id
        .filter(|id| portrait_id_is_allowed(allowed_ids, *id))
        .and_then(|id| pick_face_by_id_in(servant_dir, id))
        .or_else(|| {
            face_id
                .filter(|_| allowed_ids.is_empty())
                .and_then(|id| pick_face_by_id_in(servant_dir, id))
        })
        .or_else(|| {
            if allowed_ids.is_empty() {
                pick_face_in(servant_dir)
            } else {
                pick_faces_desc_in(servant_dir)
                    .into_iter()
                    .rev()
                    .find(|path| portrait_id_is_allowed(allowed_ids, face_template_stage(path)))
            }
        })
}

fn servant_for_variant(servant_id: u32, variant_key: &str) -> Result<ServantInfo, String> {
    shared_servants()?
        .iter()
        .find(|servant| servant.id == servant_id && servant.variant_key == variant_key)
        .cloned()
        .ok_or_else(|| format!("从者 #{servant_id} 不包含立绘集合 {variant_key}"))
}

fn servant_by_variant_key(variant_key: &str) -> Result<ServantInfo, String> {
    shared_servants()?
        .iter()
        .find(|servant| servant.variant_key == variant_key)
        .cloned()
        .ok_or_else(|| format!("未找到立绘集合 {variant_key}"))
}

fn allowed_portrait_ids(servant_id: u32, variant_key: Option<&str>) -> Result<Vec<u32>, String> {
    variant_key
        .map(|key| servant_for_variant(servant_id, key))
        .transpose()
        .map(|servant| {
            servant
                .map(|servant| servant.portrait_ids)
                .unwrap_or_default()
        })
}

fn saved_portrait_id(settings: &Mutex<AppUiSettings>, variant_key: Option<&str>) -> Option<u32> {
    let settings = settings.lock().unwrap();
    variant_key.and_then(|key| settings.servant_portrait_selections.get(key).copied())
}

/// Resolve the full-art portrait file for a single servant, returning
/// the absolute path so the frontend can hand it to `convertFileSrc()`.
///
/// Priority: (1) global portrait selection stored in `app_ui_settings.json`
/// for this `variant_key`, (2) explicit `face_id` when no collection is known,
/// (3) first available portrait in numeric order within the current collection.
/// Returning `Ok(None)` on a missing file lets the UI fall back to a
/// placeholder without surfacing an error toast.
#[tauri::command]
pub(crate) fn get_servant_portrait_path(
    app: crate::ProfileApp,
    settings_state: crate::ProfileState<Mutex<AppUiSettings>>,
    servant_id: u32,
    face_id: Option<u32>,
    variant_key: Option<String>,
) -> Result<Option<String>, String> {
    let Some(root) = resolve_servant_assets_dir(&app) else {
        return Ok(None);
    };
    let servant_dir = root.join(servant_id.to_string());
    let allowed_ids = allowed_portrait_ids(servant_id, variant_key.as_deref())?;
    let global_id = saved_portrait_id(settings_state.inner(), variant_key.as_deref());
    let picked = if allowed_ids.is_empty() {
        pick_portrait_with_preferences_in(&servant_dir, global_id, face_id)
    } else {
        pick_portrait_for_ids_with_preferences_in(&servant_dir, global_id, face_id, &allowed_ids)
    };
    Ok(picked.map(|path| path.to_string_lossy().into_owned()))
}

#[derive(serde::Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PortraitOption {
    pub(crate) id: u32,
    pub(crate) path: String,
}

#[derive(serde::Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ServantPortraitOptions {
    pub(crate) options: Vec<PortraitOption>,
    pub(crate) selected_id: Option<u32>,
}

fn portrait_options_in(
    servant_dir: &Path,
    global_id: Option<u32>,
    face_id: Option<u32>,
    allowed_ids: &[u32],
) -> ServantPortraitOptions {
    let options: Vec<PortraitOption> = list_portraits_for_ids_in(servant_dir, allowed_ids)
        .into_iter()
        .map(|(id, path)| PortraitOption {
            id,
            path: path.to_string_lossy().into_owned(),
        })
        .collect();
    let selected_path =
        pick_portrait_for_ids_with_preferences_in(servant_dir, global_id, face_id, allowed_ids);
    let selected_id = selected_path.and_then(|path| {
        options
            .iter()
            .find(|option| Path::new(&option.path) == path.as_path())
            .map(|option| option.id)
    });
    ServantPortraitOptions {
        options,
        selected_id,
    }
}

/// List all available full-art portraits for `servant_id` in ascending
/// numeric order, along with the effective portrait id, including the default.
#[tauri::command]
pub(crate) fn list_servant_portraits(
    app: crate::ProfileApp,
    settings_state: crate::ProfileState<Mutex<AppUiSettings>>,
    servant_id: u32,
    variant_key: String,
) -> Result<ServantPortraitOptions, String> {
    let servant = servant_for_variant(servant_id, &variant_key)?;
    let Some(root) = resolve_servant_assets_dir(&app) else {
        return Ok(ServantPortraitOptions {
            options: Vec::new(),
            selected_id: None,
        });
    };
    let servant_dir = root.join(servant_id.to_string());
    Ok(portrait_options_in(
        &servant_dir,
        saved_portrait_id(settings_state.inner(), Some(&variant_key)),
        servant.face_id,
        &servant.portrait_ids,
    ))
}

/// Persist a global portrait selection for `variant_key`. This overrides
/// the default first portrait for all teams using this variant.
#[tauri::command]
pub(crate) fn save_servant_portrait_selection(
    app: crate::ProfileApp,
    settings_state: crate::ProfileState<Mutex<AppUiSettings>>,
    variant_key: String,
    portrait_id: u32,
) -> Result<(), String> {
    let servant = servant_by_variant_key(&variant_key)?;
    if !portrait_id_is_allowed(&servant.portrait_ids, portrait_id) {
        return Err(format!(
            "立绘 {portrait_id} 不属于从者 {} 的当前集合",
            servant.name_cn
        ));
    }
    let root =
        resolve_servant_assets_dir(&app).ok_or_else(|| "未找到从者立绘资源目录".to_string())?;
    if pick_portrait_by_id_in(&root.join(servant.id.to_string()), portrait_id).is_none() {
        return Err(format!("从者 {} 缺少立绘 {portrait_id}", servant.name_cn));
    }
    update_app_ui_settings(&app, settings_state.inner(), |settings| {
        settings
            .servant_portrait_selections
            .insert(variant_key, portrait_id);
    })?;
    Ok(())
}

#[tauri::command]
pub(crate) fn get_servant_face_path(
    app: crate::ProfileApp,
    settings_state: crate::ProfileState<Mutex<AppUiSettings>>,
    servant_id: u32,
    face_id: Option<u32>,
    variant_key: Option<String>,
) -> Result<Option<String>, String> {
    let Some(root) = resolve_servant_assets_dir(&app) else {
        return Ok(None);
    };
    let servant_dir = root.join(servant_id.to_string());
    let allowed_ids = allowed_portrait_ids(servant_id, variant_key.as_deref())?;
    let global_id = saved_portrait_id(settings_state.inner(), variant_key.as_deref());
    let picked =
        pick_face_for_ids_with_preferences_in(&servant_dir, global_id, face_id, &allowed_ids);
    Ok(picked.map(|path| path.to_string_lossy().into_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_share_the_same_costumes_but_keep_their_own_preferences_and_names() {
        use super::super::servants::selectable_servants_for_server;
        use crate::Server;

        let dir = tempfile::tempdir().unwrap();
        let profile = |id| {
            fs::write(dir.path().join(format!("narrow_servant_{id}.png")), []).unwrap();
            let mut settings = AppUiSettings::default();
            settings
                .servant_portrait_selections
                .insert("1:3".into(), id);
            Mutex::new(settings)
        };
        let cn = profile(800190);
        let tw = profile(800210);
        let read = |settings, server| {
            let entries = selectable_servants_for_server(server).unwrap();
            let form = entries.iter().find(|s| s.variant_key == "1:3").unwrap();
            let saved = saved_portrait_id(settings, Some(&form.variant_key));
            let allowed = allowed_portrait_ids(form.id, Some(&form.variant_key)).unwrap();
            let options = portrait_options_in(dir.path(), saved, form.face_id, &allowed);
            (form.ui_name(server).to_owned(), options.selected_id)
        };
        assert_eq!(
            read(&tw, Server::Tw),
            ("瑪修．基利艾拉特".into(), Some(800210))
        );
        assert_eq!(
            read(&cn, Server::Cn),
            ("玛修·基列莱特".into(), Some(800190))
        );
        assert_eq!(
            read(&cn, Server::Tw),
            ("瑪修．基利艾拉特".into(), Some(800190))
        );
        assert_eq!(
            read(&tw, Server::Tw),
            ("瑪修．基利艾拉特".into(), Some(800210))
        );
    }

    #[test]
    fn collection_defaults_to_first_available_image_and_preserves_saved_choices() {
        let tmp = tempfile::tempdir().unwrap();
        for id in [1, 2, 4, 10, 800170] {
            for prefix in ["narrow_servant", "face_servant"] {
                fs::write(tmp.path().join(format!("{prefix}_{id}.png")), b"png").unwrap();
            }
        }
        // The first collection ID is absent; another collection's stage 1 exists.
        let allowed = [800171, 10, 2];
        for saved in [None, Some(1), Some(800171), Some(10)] {
            let expected = if saved == Some(10) { 10 } else { 2 };
            let options = portrait_options_in(tmp.path(), saved, Some(10), &allowed);
            assert_eq!(options.selected_id, Some(expected));
            assert_eq!(
                options
                    .options
                    .iter()
                    .map(|option| option.id)
                    .collect::<Vec<_>>(),
                vec![2, 10]
            );
            assert_eq!(
                pick_portrait_for_ids_with_preferences_in(tmp.path(), saved, Some(10), &allowed),
                Some(tmp.path().join(format!("narrow_servant_{expected}.png"))),
            );
            assert_eq!(
                pick_face_for_ids_with_preferences_in(tmp.path(), saved, Some(10), &allowed),
                Some(tmp.path().join(format!("face_servant_{expected}.png"))),
            );
        }
    }

    #[test]
    fn unscoped_defaults_use_first_numeric_image_and_keep_explicit_overrides() {
        let tmp = tempfile::tempdir().unwrap();
        for name in ["invalid", "10", "2"] {
            for prefix in ["narrow_servant", "face_servant"] {
                fs::write(tmp.path().join(format!("{prefix}_{name}.png")), b"png").unwrap();
            }
        }
        for (saved, face_id, expected) in [
            (None, None, 2),
            (None, Some(10), 10),
            (Some(2), Some(10), 2),
            (Some(99), Some(98), 2),
        ] {
            assert_eq!(
                portrait_options_in(tmp.path(), saved, face_id, &[]).selected_id,
                Some(expected)
            );
            assert_eq!(
                pick_face_for_ids_with_preferences_in(tmp.path(), saved, face_id, &[]),
                Some(tmp.path().join(format!("face_servant_{expected}.png"))),
            );
        }
    }

    #[test]
    fn missing_collection_images_do_not_fall_back_to_another_collection() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("narrow_servant_1.png"), b"png").unwrap();
        fs::write(tmp.path().join("face_servant_1.png"), b"png").unwrap();
        let options = portrait_options_in(tmp.path(), Some(1), Some(1), &[2]);
        assert!(options.options.is_empty());
        assert_eq!(options.selected_id, None);
        assert_eq!(
            pick_face_for_ids_with_preferences_in(tmp.path(), Some(1), Some(1), &[2]),
            None
        );
    }
}
