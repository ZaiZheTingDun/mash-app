use super::{
    history::{CaptureHistoryState, HistoryStore},
    inventory,
    response::{decoded_json, MAX_BODY},
};
use crate::Server;
use serde::Serialize;
use serde_json::Value;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

const INVALID_BODY: &str = "无法读取登录响应，请复制或保存响应体的 JSON 或 Base64 文本后重试";
const EXPIRED: &str = "导入预览已失效，请重新选择来源";
const COMPRESSED_BODY: &str = "请选择解压后的登录响应文本";
const FILE_TOO_LARGE: &str = "响应文件过大，请选择单条登录请求的响应体";
// Every three response bytes can become four Base64 bytes, and each of those
// can occupy three bytes after percent encoding. Leave space for a BOM and line ending.
const MAX_FILE_BYTES: usize = 12 * MAX_BODY.div_ceil(3) + 8;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CaptureImportPreview {
    id: Uuid,
    profile_name: String,
    server: Option<Server>,
    login_at: Option<u64>,
    items: Vec<inventory::CapturedItem>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CaptureImportResult {
    record_id: Uuid,
    history: CaptureHistoryState,
}

struct PendingImport {
    id: Uuid,
    body: Option<ImportedBody>,
}

/// Each account window owns its own import store. The reservation spans the
/// native input dialog without retaining the window's I/O lease or history lock.
#[derive(Default)]
pub(crate) struct CaptureImports(Mutex<Option<PendingImport>>);

impl CaptureImports {
    pub(crate) fn begin(&self) -> Uuid {
        let id = Uuid::new_v4();
        *self.0.lock().unwrap() = Some(PendingImport { id, body: None });
        id
    }

    pub(crate) fn ensure_pending(&self, id: Uuid) -> Result<(), String> {
        if self
            .0
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|request| request.id == id)
        {
            Ok(())
        } else {
            Err(EXPIRED.into())
        }
    }

    pub(crate) fn read_file(&self, id: Uuid, path: &Path) -> Result<Vec<u8>, String> {
        self.ensure_pending(id)?;
        let file = File::open(path).map_err(|error| format!("读取响应文件失败：{error}"))?;
        if file
            .metadata()
            .is_ok_and(|metadata| metadata.len() > MAX_FILE_BYTES as u64)
        {
            return Err(FILE_TOO_LARGE.into());
        }
        read_body(file, MAX_FILE_BYTES, || self.ensure_pending(id))
    }

    pub(crate) fn preview(
        &self,
        id: Uuid,
        profile_name: String,
        bytes: Vec<u8>,
    ) -> Result<CaptureImportPreview, String> {
        self.ensure_pending(id)?;
        let body = ImportedBody::parse(bytes)?;
        let preview = CaptureImportPreview {
            id,
            profile_name,
            server: body.server,
            login_at: body.login_at,
            items: body.items.clone(),
        };
        self.0
            .lock()
            .unwrap()
            .as_mut()
            .filter(|request| request.id == id)
            .ok_or(EXPIRED)?
            .body = Some(body);
        Ok(preview)
    }

    pub(crate) fn cancel(&self, id: Uuid) {
        let mut pending = self.0.lock().unwrap();
        if pending.as_ref().is_some_and(|request| request.id == id) {
            *pending = None;
        }
    }

    pub(crate) fn confirm(
        &self,
        id: Uuid,
        server: Option<Server>,
        history: &HistoryStore,
    ) -> Result<CaptureImportResult, String> {
        let mut pending = self.0.lock().unwrap();
        let body = pending
            .as_ref()
            .filter(|request| request.id == id)
            .and_then(|request| request.body.as_ref())
            .ok_or(EXPIRED)?;
        let server = match (body.server, server) {
            (Some(detected), None) => detected,
            (Some(detected), Some(selected)) if detected == selected => detected,
            (None, Some(selected @ (Server::Cn | Server::Jp))) => selected,
            _ => return Err("请确认这份登录响应的服区".into()),
        };
        let imported_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| "系统时间无效")?
            .as_millis() as u64;
        let history = history.save_import(id, body, server, imported_at)?;
        *pending = None;
        Ok(CaptureImportResult {
            record_id: id,
            history,
        })
    }
}

fn read_body(
    reader: impl Read,
    limit: usize,
    check_pending: impl Fn() -> Result<(), String>,
) -> Result<Vec<u8>, String> {
    let mut reader = reader.take(limit as u64 + 1);
    let mut bytes = Vec::new();
    let mut chunk = [0; 64 * 1024];
    loop {
        check_pending()?;
        let count = match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(count) => count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(format!("读取响应文件失败：{error}")),
        };
        let size = bytes.len() + count;
        if size > limit {
            return Err(FILE_TOO_LARGE.into());
        }
        if size > bytes.capacity() {
            let capacity = bytes.capacity().saturating_mul(2).max(size).min(limit);
            bytes
                .try_reserve_exact(capacity - bytes.len())
                .map_err(|_| "读取响应文件所需内存不足")?;
        }
        bytes.extend_from_slice(&chunk[..count]);
        if bytes.starts_with(&[0x1f, 0x8b]) {
            return Err(COMPRESSED_BODY.into());
        }
        if chunk[..count].contains(&0) {
            return Err(INVALID_BODY.into());
        }
    }
    check_pending()?;
    Ok(bytes)
}

#[derive(Debug)]
pub(super) struct ImportedBody {
    pub body: String,
    pub server: Option<Server>,
    pub login_at: Option<u64>,
    pub items: Vec<inventory::CapturedItem>,
}

impl ImportedBody {
    pub fn parse(bytes: Vec<u8>) -> Result<Self, String> {
        if bytes.starts_with(&[0x1f, 0x8b]) {
            return Err(COMPRESSED_BODY.into());
        }
        let body = String::from_utf8(bytes).map_err(|_| INVALID_BODY)?;
        if body.trim_start_matches('\u{feff}').trim().is_empty() {
            return Err("登录响应为空，请复制响应体或重新选择文件".into());
        }
        let json = decoded_json(&body).ok_or(INVALID_BODY)?;
        let login = json["response"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|response| {
                response["nid"].as_str() == Some("login")
                    && (matches!(response["resCode"].as_str(), Some("0" | "00"))
                        || response["resCode"].as_u64() == Some(0))
            })
            .ok_or("未找到成功的 FGO 登录响应，请重新选择登录请求的响应体")?;
        let cache = [json.get("cache"), login.pointer("/success/cache")]
            .into_iter()
            .flatten()
            .filter(|value| value.is_object())
            .collect::<Vec<_>>();
        let server = detect_server(&cache)?;
        let login_at = cache.iter().find_map(|value| {
            number(&value["serverTime"])
                .filter(|seconds| *seconds > 0)
                .and_then(|seconds| seconds.checked_mul(1000))
                .filter(|millis| *millis <= 8_640_000_000_000_000) // JavaScript Date range
        });
        Ok(Self {
            body,
            server,
            login_at,
            items: inventory::preview_json(&json),
        })
    }
}

fn number(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}

// The region hints match the fields used by Chaldea. Require positive evidence
// for CN or JP instead of defaulting a partial response to JP.
fn detect_server(cache: &[&Value]) -> Result<Option<Server>, String> {
    let mut detected = None;
    for value in cache {
        if value["replaced"].get("globalUser").is_some() {
            return Err("目前支持导入国服和日服的登录响应".into());
        }
        let Some(game) = value.pointer("/replaced/userGame/0") else {
            continue;
        };
        if number(&game["rkchannel"]) == Some(1000) {
            return Err("目前支持导入国服和日服的登录响应".into());
        }
        let size = match &game["friendCode"] {
            Value::String(code) if code.bytes().all(|byte| byte.is_ascii_digit()) => code.len(),
            Value::Number(code) if code.is_u64() => code.to_string().len(),
            _ => continue,
        };
        let server = match size {
            12 => Server::Cn,
            9 => Server::Jp,
            _ => continue,
        };
        if detected.is_some_and(|previous| previous != server) {
            return Ok(None);
        }
        detected = Some(server);
    }
    Ok(detected)
}

#[cfg(test)]
mod tests;
