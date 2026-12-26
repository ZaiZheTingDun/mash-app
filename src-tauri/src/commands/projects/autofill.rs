//! Only application writes the formation. Preferences are saved independently.
use super::*;
use crate::bond_team_autofill::{
    rules::{member_score, BondState, BonusSource, Effect, Seat},
    solve, SolveResult,
};
use crate::commands::catalog::{
    autofill::{planner_catalog, regional_forms},
    catalog_generation, trait_label,
};
use crate::packet_capture::HistoryStore;
use crate::profiles::shared_resources::{asset_change_revision, Resource};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

mod exclusions;
mod input;
use input::{Materials, Prepared};
#[cfg(test)]
mod tests;

const GRAND_AUTOFILL_CE_SLOTS: [usize; 2] = [0, 2];

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct Confirmations {
    forms: BTreeMap<u32, String>,
    tiers: BTreeMap<String, bool>,
    reward_tiers: BTreeMap<String, bool>,
    priority_members: Vec<PriorityMember>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PriorityMember {
    slot_id: String,
    servant_id: u32,
}

#[derive(Default)]
struct Preferences {
    excluded: BTreeSet<u32>,
    overrides: BTreeMap<u32, u64>,
}

impl Preferences {
    fn read(
        root: &Path,
        history: &HistoryStore,
        capture: &str,
        server: Server,
    ) -> Result<Self, String> {
        Ok(Self {
            excluded: exclusions::read(root, server)?,
            overrides: history.bond_overrides(capture, server)?,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExcludedServant {
    servant_id: u32,
    cost: Option<u32>,
}

#[derive(Clone, Copy, Serialize)]
struct PreviewBond {
    captured: Option<u64>,
    rank: Option<u64>,
    cap: Option<u64>,
    manual: bool,
    state: BondState,
}

#[derive(Serialize)]
pub(super) struct FormControl {
    member: u32,
    options: Vec<FormOption>,
}
#[derive(Serialize)]
pub(super) struct FormOption {
    variant: String,
    cost: u32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Preview {
    preview_id: Option<String>,
    before_cost: Option<u32>,
    after_cost: Option<u32>,
    cap: Option<u32>,
    before: u64,
    after: u64,
    priority_count: usize,
    priority_before: u64,
    priority_after: u64,
    slots: Vec<PreviewSlot>,
    warnings: Vec<String>,
    blockers: Vec<String>,
    forms: Vec<FormControl>,
    tiers: Vec<String>,
    reward_tiers: Vec<String>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PreviewSlot {
    id: String,
    support: bool,
    priority: bool,
    bond: Option<PreviewBond>,
    servant_id: Option<u32>,
    variant: Option<String>,
    ce_id: Option<u32>,
    mlb: Option<bool>,
    added_member: bool,
    added_grand: bool,
    grand_notice: Option<&'static str>,
    added_ce: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    reward: Option<PreviewEquipment>,
    before: u64,
    after: u64,
    note: Option<String>,
    bonuses: Vec<BonusLine>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PreviewEquipment {
    ce_id: Option<u32>,
    mlb: Option<bool>,
    added: bool,
}

#[derive(Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum PreviewSource {
    Equipment { slot: usize },
    RewardEquipment { slot: usize, id: u32 },
    Borrowed { ids: Vec<u32> },
    Guidance { slot: usize },
    Frontline,
    StartingSupport,
}

#[derive(Serialize)]
struct BonusLine {
    #[serde(flatten)]
    source: PreviewSource,
    rate: u32,
    #[serde(rename = "traitLabels", skip_serializing_if = "Vec::is_empty")]
    trait_labels: Vec<String>,
}

/// Called for effects that the scorer already accepted. Only a fully satisfied
/// alternative contributes its traits, even when another group partially matches.
fn effect_labels(effect: &Effect, target: &[u32], wearer: &[u32]) -> Vec<String> {
    let matched_groups = effect
        .target_groups
        .iter()
        .filter(|group| group.iter().all(|id| target.contains(id)))
        .flatten();
    let mut labels = Vec::new();
    for id in effect
        .target_any
        .iter()
        .filter(|id| target.contains(id))
        .chain(matched_groups)
        .chain(effect.target_individuality.iter())
    {
        let label = trait_label(u64::from(*id));
        if !labels.contains(&label) {
            labels.push(label);
        }
    }
    for id in effect.wearer_any.iter().filter(|id| wearer.contains(id)) {
        let label = format!("装备者·{}", trait_label(u64::from(*id)));
        if !labels.contains(&label) {
            labels.push(label);
        }
    }
    labels
}

fn present(project: &Project, prepared: Prepared) -> (Preview, SolveResult) {
    let result = solve(&prepared.input);
    let mut warnings = prepared.warnings;
    let mut blockers = prepared.blockers;
    if prepared
        .cap
        .is_some_and(|cap| prepared.cost_known && result.before_cost > cap)
    {
        blockers.insert("现有队伍已超过抓包的 Cost 上限，请检查编队或切换记录".into());
    }
    for id in &result.conflicts {
        let pos = project
            .slots
            .iter()
            .position(|s| &s.id == id)
            .unwrap_or_default()
            + 1;
        warnings.insert(format!("第 {pos} 位已有从者与戴冠战职阶不符，保留原配置"));
    }
    let seats: Vec<_> = prepared
        .input
        .slots
        .iter()
        .zip(&result.changes)
        .map(|(slot, change)| Seat {
            member: slot.member.as_ref().or(change.member.as_ref()),
            equipment: slot
                .equipment
                .as_ref()
                .or(change.equipment.as_ref())
                .map(|c| &c.equipment),
            reward: slot
                .reward
                .as_ref()
                .or(change.reward.as_ref())
                .map(|c| &c.equipment),
        })
        .collect();
    let slots: Vec<_> = project
        .slots
        .iter()
        .enumerate()
        .zip(&result.changes)
        .map(|((i, s), c)| {
            let support = i == prepared.input.support;
            let member = seats[i].member;
            let eq = prepared.input.slots[i]
                .equipment
                .as_ref()
                .or(c.equipment.as_ref());
            let mut bonuses: Vec<BonusLine> = Vec::new();
            let after = member_score(
                &seats,
                i,
                prepared.input.support,
                &prepared.input.borrowed,
                |source, rate| {
                    let labels_for = |effect: &Effect, slot: usize| {
                        effect_labels(
                            effect,
                            member.map_or(&[][..], |m| m.traits.as_slice()),
                            seats[slot].member.map_or(&[][..], |m| m.traits.as_slice()),
                        )
                    };
                    let (source, trait_labels) = match source {
                        BonusSource::Equipment(slot, effect) => {
                            (PreviewSource::Equipment { slot }, labels_for(effect, slot))
                        }
                        BonusSource::Reward(slot, id, effect) => (
                            PreviewSource::RewardEquipment { slot, id },
                            labels_for(effect, slot),
                        ),
                        BonusSource::BorrowedEffect(n) => (
                            PreviewSource::Borrowed {
                                ids: prepared.borrowed_ce_ids[n].clone(),
                            },
                            labels_for(&prepared.input.borrowed[n], prepared.input.support),
                        ),
                        BonusSource::Guidance(slot) => (PreviewSource::Guidance { slot }, vec![]),
                        BonusSource::Frontline => (PreviewSource::Frontline, vec![]),
                        BonusSource::StartingSupport => (PreviewSource::StartingSupport, vec![]),
                    };
                    if let Some(line) = bonuses
                        .iter_mut()
                        .find(|line| line.source == source && line.trait_labels == trait_labels)
                    {
                        line.rate += rate;
                    } else {
                        bonuses.push(BonusLine {
                            source,
                            rate,
                            trait_labels,
                        });
                    }
                },
            );
            debug_assert_eq!(after, c.after);
            let id = member.map(|m| m.id);
            let mut notes = vec![];
            if !support {
                if let Some(m) = member {
                    match m.earning {
                        BondState::Unknown => notes.push(if m.id == 1 {
                            "玛修的剧情牵绊上限待定，自身收益暂计零"
                        } else {
                            "牵绊上限待定，自身收益暂计零"
                        }),
                        BondState::Capped => notes.push("已达当前牵绊上限"),
                        _ => {}
                    }
                    if prepared.uncertain.contains(&m.id) {
                        notes.push("形态特性待定，仅计共通特性")
                    }
                    if m.guidance {
                        notes.push("梦火的引导生效")
                    }
                }
            }
            let mlb = if support {
                None
            } else if c.equipment.is_some() {
                eq.map(|c| c.equipment.mlb)
            } else {
                s.owned_craft_essence_mlb
                    .or_else(|| eq.filter(|c| c.instance != 0).map(|c| c.equipment.mlb))
            };
            PreviewSlot {
                id: s.id.clone(),
                support,
                priority: prepared.input.priority.contains(&i),
                bond: id
                    .filter(|_| !support)
                    .and_then(|id| prepared.bonds.get(&id).copied()),
                servant_id: id,
                variant: member.and_then(|m| m.variant.clone()).or_else(|| {
                    if support {
                        project.support_servant_variant_key.clone()
                    } else {
                        s.servant_variant_key.clone()
                    }
                }),
                ce_id: eq.map(|c| c.equipment.id).or(s.craft_essence_id),
                mlb,
                added_member: c.member.is_some(),
                added_grand: c.added_grand,
                grand_notice: (!support
                    && s.servant_id.is_none()
                    && s.empty_grand_mode != EmptyGrandMode::Normal
                    && !prepared.grand_complete
                    && !c.added_grand)
                    .then_some("抓包中的戴冠资料不完整"),
                added_ce: c.equipment.is_some(),
                reward: (prepared.input.slots[i].reward_open || c.added_grand).then(|| {
                    let copy = prepared.input.slots[i]
                        .reward
                        .as_ref()
                        .or(c.reward.as_ref());
                    PreviewEquipment {
                        ce_id: copy.map(|c| c.equipment.id),
                        mlb: s
                            .owned_grand_craft_essence_mlb
                            .or_else(|| copy.filter(|c| c.instance != 0).map(|c| c.equipment.mlb)),
                        added: c.reward.is_some(),
                    }
                }),
                before: c.before,
                after,
                bonuses,
                note: (!notes.is_empty()).then(|| notes.join("。")),
            }
        })
        .collect();
    if prepared.input.slots.iter().enumerate().any(|(i, s)| {
        i != prepared.input.support && s.member.is_none() && result.changes[i].member.is_none()
    }) {
        warnings.insert("部分位置留空，当前预算和已核实库存下没有更优的补位方案".into());
    }
    let view = Preview {
        preview_id: None,
        before_cost: prepared.cost_known.then_some(result.before_cost),
        after_cost: prepared.cost_known.then_some(result.after_cost),
        cap: prepared.cap,
        before: slots.iter().map(|s| s.before).sum(),
        after: slots.iter().map(|s| s.after).sum(),
        priority_count: prepared.input.priority.len(),
        priority_before: slots.iter().filter(|s| s.priority).map(|s| s.before).sum(),
        priority_after: slots.iter().filter(|s| s.priority).map(|s| s.after).sum(),
        slots,
        warnings: warnings.into_iter().collect(),
        blockers: blockers.into_iter().collect(),
        forms: prepared.forms,
        tiers: prepared.tiers,
        reward_tiers: prepared.reward_tiers,
    };
    (view, result)
}

pub(super) struct Request {
    token: String,
    pending: Option<Pending>,
}

impl Request {
    fn publish(&mut self, token: String, pending: Pending) -> Result<String, String> {
        if self.token != token {
            return Err(STALE.into());
        }
        self.pending = Some(pending);
        Ok(token)
    }
}

struct Pending {
    capture: String,
    server: Server,
    generation: u64,
    asset_revision: Option<String>,
    formation: serde_json::Value,
    preferences: Preferences,
    plan: SolveResult,
}

fn formation(p: &Project) -> serde_json::Value {
    let slots: Vec<_> = p
        .slots
        .iter()
        .cloned()
        .map(|mut slot| {
            slot.owned_grand_bond_craft_essence_id = None;
            slot
        })
        .collect();
    serde_json::json!([
        slots,
        p.advanced_mode,
        p.grand_class,
        p.support_servant_id,
        p.support_servant_variant_key,
        p.support_grand_mode,
        GRAND_AUTOFILL_CE_SLOTS.map(|index| &p.support_grand_craft_essence_id_lists[index]),
        GRAND_AUTOFILL_CE_SLOTS.map(|index| p.support_grand_craft_essence_mlb_required[index]),
    ])
}
const STALE: &str = "预览依据已变化，请重新计算";

fn with_preferences<T>(
    app: &crate::ProfileApp,
    server: Server,
    action: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    let store = app.state::<ProjectStoreLock>();
    let _guard = store.lock()?;
    let current = app.state::<Mutex<Server>>();
    let active = current.lock().unwrap();
    if *active != server {
        return Err(STALE.into());
    }
    action()
}

async fn team_autofill_exclusions(
    app: crate::ProfileApp,
    server: Server,
    change: Option<(u32, bool)>,
) -> Result<Vec<ExcludedServant>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let root = profile_data_dir(&app);
        let ids = with_preferences(&app, server, || match change {
            Some((id, excluded)) => exclusions::set(&root, server, id, excluded),
            None => exclusions::read(&root, server),
        })?;
        // Catalog data only enriches the confirmed list. Missing assets must
        // never hide a saved entry or turn a successful edit into a failure.
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let catalog = planner_catalog().ok();
        Ok(exclusions::present(ids, server, catalog.as_deref()))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn list_team_autofill_exclusions(
    app: crate::ProfileApp,
    server: Server,
) -> Result<Vec<ExcludedServant>, String> {
    team_autofill_exclusions(app, server, None).await
}

#[tauri::command]
pub(crate) async fn set_team_autofill_excluded(
    app: crate::ProfileApp,
    server: Server,
    servant_id: u32,
    excluded: bool,
) -> Result<Vec<ExcludedServant>, String> {
    team_autofill_exclusions(app, server, Some((servant_id, excluded))).await
}

#[tauri::command]
pub(crate) async fn set_team_autofill_bond_rank(
    app: crate::ProfileApp,
    server: Server,
    capture_id: String,
    servant_id: u32,
    rank: Option<u64>,
) -> Result<(), String> {
    let lease = app.state::<ProfileWork>().reserve_io()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _lease = lease;
        let history = app.state::<Arc<HistoryStore>>();
        let correction = if let Some(value) = rank {
            let inventory = history.account_inventory(&capture_id, server)?;
            let catalog = planner_catalog()?;
            let captured = catalog
                .servants
                .values()
                .find(|s| s.collection_no == servant_id)
                .and_then(|s| inventory.bonds.get(&s.id))
                .and_then(|b| b.rank);
            (Some(value) != captured).then_some(value)
        } else {
            None
        };
        with_preferences(&app, server, || {
            history.set_bond_override(&capture_id, server, servant_id, correction)
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

fn publish_preview(
    mut preview: Preview,
    plan: SolveResult,
    store_plan: impl FnOnce(SolveResult) -> Result<String, String>,
) -> Result<Preview, String> {
    if preview.blockers.is_empty()
        && plan.changes.iter().any(|change| {
            change.member.is_some() || change.equipment.is_some() || change.reward.is_some()
        })
    {
        preview.preview_id = Some(store_plan(plan)?);
    }
    Ok(preview)
}

#[tauri::command]
pub(crate) async fn preview_team_autofill(
    app: crate::ProfileApp,
    project_id: String,
    capture_id: String,
    confirmations: Confirmations,
) -> Result<Preview, String> {
    let lease = app.state::<ProfileWork>().reserve_io()?;
    // Reserve the newest request before scheduling work. A slow worker must
    // never replace the result of a later priority selection for this team.
    let token = uuid::Uuid::new_v4().to_string();
    app.state::<ProjectStoreLock>()
        .autofill
        .lock()
        .unwrap()
        .insert(
            project_id.clone(),
            Request {
                token: token.clone(),
                pending: None,
            },
        );
    tauri::async_runtime::spawn_blocking(move || {
        let _lease = lease;
        let store = app.state::<ProjectStoreLock>();
        let server = *app.state::<Mutex<Server>>().lock().unwrap();
        let generation = catalog_generation();
        let asset_revision = asset_change_revision(&app_data_dir(&app));
        let history = app.state::<Arc<HistoryStore>>();
        let (project, preferences) = {
            let _guard = store.lock()?;
            let project = read_projects(&app)?
                .into_iter()
                .find(|p| p.id == project_id)
                .ok_or("队伍已删除")?;
            let preferences =
                Preferences::read(&profile_data_dir(&app), &history, &capture_id, server)?;
            (project, preferences)
        };
        let inventory = history.account_inventory(&capture_id, server)?;
        let catalog = planner_catalog()?;
        let forms = regional_forms(server);
        let empty = BTreeMap::new();
        let ce_root = resolve_ce_assets_dir(&app);
        let adapter = Materials {
            inventory: &inventory,
            catalog: &catalog,
            forms: forms.as_deref().unwrap_or(&empty),
            ce_root: ce_root.as_deref(),
            server,
            now: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
        };
        let mut prepared = adapter.prepare_with(&project, &confirmations, &preferences);
        if forms.is_err() {
            prepared
                .warnings
                .insert("缺少服区形态目录，可更新素材后重算".into());
        }
        let (preview, plan) = present(&project, prepared);
        publish_preview(preview, plan, |plan| {
            if catalog_generation() != generation
                || asset_change_revision(&app_data_dir(&app)) != asset_revision
            {
                return Err(STALE.into());
            }
            let mut previews = store.autofill.lock().unwrap();
            previews.get_mut(&project_id).ok_or(STALE)?.publish(
                token,
                Pending {
                    capture: capture_id,
                    server,
                    generation,
                    asset_revision,
                    formation: formation(&project),
                    preferences,
                    plan,
                },
            )
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

impl Pending {
    fn apply(
        &self,
        project: &mut Project,
        server: Server,
        generation: u64,
        excluded: &BTreeSet<u32>,
    ) -> Result<(), String> {
        if self.server != server
            || self.generation != generation
            || &self.preferences.excluded != excluded
            || self.formation != formation(project)
        {
            return Err(STALE.into());
        }
        for change in &self.plan.changes {
            let s = project
                .slots
                .iter_mut()
                .find(|s| s.id == change.slot)
                .ok_or(STALE)?;
            if let Some(m) = &change.member {
                s.servant_id = Some(m.id);
                s.servant_variant_key = m.variant.clone();
                s.owned_grand_mode = change.added_grand;
                s.empty_grand_mode = EmptyGrandMode::Normal;
            }
            if let Some(c) = &change.equipment {
                s.craft_essence_id = Some(c.equipment.id);
                s.craft_essence_ids = vec![c.equipment.id];
                s.owned_craft_essence_mlb = Some(c.equipment.mlb);
            }
            if let Some(c) = &change.reward {
                s.owned_grand_craft_essence_id = Some(c.equipment.id);
                s.owned_grand_craft_essence_mlb = Some(c.equipment.mlb);
            }
        }
        Ok(())
    }
}

#[tauri::command]
pub(crate) async fn apply_team_autofill(
    app: crate::ProfileApp,
    preview_id: String,
) -> Result<Project, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let store = app.state::<ProjectStoreLock>();
        let _guard = store.lock()?;
        let _assets = ProfileWork::reserve(&app, Resource::Assets)?;
        let server_state = app.state::<Mutex<Server>>();
        let server = server_state.lock().unwrap();
        let mut previews = store.autofill.lock().unwrap();
        let (id, request) = previews
            .iter()
            .find(|(_, p)| p.token == preview_id)
            .ok_or(STALE)?;
        let pending = request.pending.as_ref().ok_or(STALE)?;
        let mut projects = read_projects(&app)?;
        let project = projects.iter_mut().find(|p| &p.id == id).ok_or(STALE)?;
        if pending.asset_revision != asset_change_revision(&app_data_dir(&app)) {
            return Err(STALE.into());
        }
        let excluded = exclusions::read(&profile_data_dir(&app), *server)?;
        pending.apply(project, *server, catalog_generation(), &excluded)?;
        let saved = project.clone();
        app.state::<Arc<HistoryStore>>().with_autofill_record(
            &pending.capture,
            *server,
            &pending.preferences.overrides,
            || write_projects(&app, &projects),
        )?;
        previews.remove(&saved.id);
        Ok(saved)
    })
    .await
    .map_err(|e| e.to_string())?
}
