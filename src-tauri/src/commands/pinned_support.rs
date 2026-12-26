//! Window-scoped, cancellable support picker. Only opaque row IDs can be
//! submitted by the webview. No device action takes place when committing.
use super::catalog::{servants_data_for_server, ServantInfo};
use super::projects::{read_projects, ProjectStoreLock};
use crate::device_operation::{DeviceOperation, DeviceOperationCoordinator};
use crate::pinned_support::{for_battle, PinnedSupport, PinnedSupports};
use crate::profiles::shared_resources::ProfileWork;
use crate::screen::SupportCaptureRow;
use crate::{ProfileApp, Project, Server};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tauri::Manager;
use uuid::Uuid;

mod identity;
#[cfg(test)]
mod tests;

const EXPIRED: &str = "助战截图已失效，请重新截图";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Display {
    master_name: String,
    servant_name: String,
    avatar_png: String,
    servant_id: Option<u32>,
    variant_key: Option<String>,
    warning: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Preview {
    capture_id: String,
    rows: Vec<PreviewRow>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PreviewRow {
    candidate_id: String,
    preview_png: String,
    master_name: String,
    servant_name: String,
    selectable: bool,
}

struct Batch {
    project: String,
    request: String,
    id: String,
    targets: HashMap<String, Arc<PinnedSupport>>,
}

#[derive(Default)]
pub(crate) struct PendingCapture(Mutex<Option<Batch>>);

impl PendingCapture {
    pub(super) fn clear(&self) {
        self.0.lock().unwrap().take();
    }

    fn begin(&self, project: &str, request: String) -> String {
        let id = Uuid::new_v4().to_string();
        *self.0.lock().unwrap() = Some(Batch {
            project: project.to_owned(),
            request,
            id: id.clone(),
            targets: HashMap::new(),
        });
        id
    }

    fn discard(&self, project: &str, request: Option<&str>) {
        let mut pending = self.0.lock().unwrap();
        if pending.as_ref().is_some_and(|batch| {
            batch.project == project && request.is_none_or(|id| id == batch.request)
        }) {
            pending.take();
        }
    }

    fn finish(&self, id: &str, result: Result<Candidates, String>) -> Result<Preview, String> {
        let mut pending = self.0.lock().unwrap();
        let batch = pending
            .as_mut()
            .filter(|batch| batch.id == id)
            .ok_or(EXPIRED)?;
        match result {
            Ok(candidates) => {
                batch.targets = candidates.targets;
                Ok(Preview {
                    capture_id: id.to_owned(),
                    rows: candidates.rows,
                })
            }
            Err(error) => {
                pending.take();
                Err(error)
            }
        }
    }

    fn select(
        &self,
        project: &str,
        capture: &str,
        candidate: &str,
    ) -> Result<Arc<PinnedSupport>, String> {
        let mut pending = self.0.lock().unwrap();
        let target = pending
            .as_ref()
            .filter(|batch| batch.project == project && batch.id == capture)
            .and_then(|batch| batch.targets.get(candidate))
            .ok_or(EXPIRED)?
            .clone();
        pending.take();
        Ok(target)
    }
}

#[derive(Default)]
struct Candidates {
    rows: Vec<PreviewRow>,
    targets: HashMap<String, Arc<PinnedSupport>>,
}

impl Candidates {
    fn push(&mut self, row: SupportCaptureRow, identity: Option<&ServantInfo>) {
        let id = Uuid::new_v4().to_string();
        let servant_name = identity
            .map(identity::name)
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| identity::label(&row.servant_name));
        let master_name = row.master_name.trim().to_owned();
        if let Some(reference) = row.reference.filter(|image| {
            ["master", "portrait", "name", "np"]
                .iter()
                .all(|key| image[*key].as_str().is_some_and(|v| !v.is_empty()))
        }) {
            self.targets.insert(
                id.clone(),
                Arc::new(PinnedSupport {
                    preview_png: row.preview_png.clone(),
                    reference,
                    master_name: master_name.clone(),
                    servant_name: servant_name.clone(),
                    avatar_png: row.avatar_png.unwrap_or_default(),
                    servant_id: identity.map(|s| s.id),
                    variant_key: identity.map(|s| s.variant_key.clone()),
                }),
            );
        }
        self.rows.push(PreviewRow {
            selectable: self.targets.contains_key(&id),
            candidate_id: id,
            preview_png: row.preview_png,
            master_name,
            servant_name,
        });
    }
}

fn require_cn(server: Server) -> Result<(), String> {
    if server != Server::Cn {
        return Err("仅国服支持固定助战".into());
    }
    Ok(())
}

fn project(app: &ProfileApp, id: &str) -> Result<Project, String> {
    let _guard = app.state::<ProjectStoreLock>().inner().lock()?;
    read_projects(app)?
        .into_iter()
        .find(|p| p.id == id)
        .ok_or_else(|| "队伍不存在，请重新选择队伍".into())
}

fn display(target: &PinnedSupport, project: &Project) -> Display {
    let catalog = servants_data_for_server(Server::Cn).unwrap_or_default();
    Display {
        master_name: target.master_name.clone(),
        servant_name: target.servant_name.clone(),
        avatar_png: target.avatar_png.clone(),
        servant_id: target.servant_id,
        variant_key: target.variant_key.clone(),
        warning: identity::warning(target, project, &catalog),
    }
}

#[tauri::command]
pub(crate) async fn get_pinned_support(
    app: ProfileApp,
    project_id: String,
) -> Result<Option<Display>, String> {
    let server = *app.state::<Mutex<Server>>().lock().unwrap();
    let Some(target) = for_battle(&app, &project_id, server) else {
        return Ok(None);
    };
    tauri::async_runtime::spawn_blocking(move || {
        Ok(Some(display(&target, &project(&app, &project_id)?)))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) fn get_pinned_support_preview(
    app: ProfileApp,
    project_id: String,
) -> Result<String, String> {
    let server = *app.state::<Mutex<Server>>().lock().unwrap();
    require_cn(server)?;
    for_battle(&app, &project_id, server)
        .map(|target| target.preview_png.clone())
        .ok_or_else(|| "当前队伍没有固定助战".into())
}

fn capture(app: &ProfileApp, project_id: &str) -> Result<Candidates, String> {
    let _work = app.state::<ProfileWork>().reserve_io()?;
    let project = project(app, project_id)?;
    let catalog = servants_data_for_server(Server::Cn).unwrap_or_default();
    let lease = app
        .state::<DeviceOperationCoordinator>()
        .reserve(DeviceOperation::CaptureSupport)?;
    require_cn(*app.state::<Mutex<Server>>().lock().unwrap())?;
    super::debug::with_capture_stream(app, &lease, |client| {
        let mut candidates = Candidates::default();
        for row in client.capture_support_candidates(None)? {
            let identity = identity::identify(app, client, &row, &catalog, &project);
            candidates.push(row, identity);
        }
        Ok(candidates)
    })
}

#[tauri::command]
pub(crate) async fn capture_support_candidates(
    app: ProfileApp,
    project_id: String,
    request_id: String,
) -> Result<Preview, String> {
    let pending = app.state::<PendingCapture>().inner();
    let id = {
        let server = app.state::<Mutex<Server>>().inner().lock().unwrap();
        require_cn(*server)?;
        pending.begin(&project_id, request_id)
    };
    let worker = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || capture(&worker, &project_id))
        .await
        .unwrap_or_else(|_| Err("助战截图失败，请重新截图".into()));
    // A server change clears the batch, including if we already switched back.
    pending.finish(&id, result)
}

#[tauri::command]
pub(crate) fn discard_support_capture(app: ProfileApp, project_id: String, request_id: String) {
    app.state::<PendingCapture>()
        .discard(&project_id, Some(&request_id));
}

#[tauri::command]
pub(crate) async fn pin_support_candidate(
    app: ProfileApp,
    project_id: String,
    capture_id: String,
    candidate_id: String,
) -> Result<Display, String> {
    tauri::async_runtime::spawn_blocking(move || {
        commit(&app, project_id, &capture_id, &candidate_id)
    })
    .await
    .map_err(|error| error.to_string())?
}

fn commit(
    app: &ProfileApp,
    project_id: String,
    capture_id: &str,
    candidate_id: &str,
) -> Result<Display, String> {
    let project = project(app, &project_id)?;
    let target = {
        let server = app.state::<Mutex<Server>>().inner().lock().unwrap();
        require_cn(*server)?;
        let target = app
            .state::<PendingCapture>()
            .select(&project_id, capture_id, candidate_id)?;
        app.global()
            .state::<PinnedSupports>()
            .replace(app.id(), project_id, target.clone());
        target
    };
    Ok(display(&target, &project))
}

#[tauri::command]
pub(crate) fn unpin_support(app: ProfileApp, project_id: String) -> Result<(), String> {
    let server = app.state::<Mutex<Server>>().inner().lock().unwrap();
    require_cn(*server)?;
    app.state::<PendingCapture>().discard(&project_id, None);
    app.global()
        .state::<PinnedSupports>()
        .remove(app.id(), project_id);
    Ok(())
}
