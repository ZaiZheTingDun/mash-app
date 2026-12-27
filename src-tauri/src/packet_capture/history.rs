//! A small persistent index, independent response files and a bounded LRU cache.
use super::{
    import::ImportedBody,
    response::{LoginResponse, ResponseState},
};
use crate::storage::{write_bytes_atomic, write_json_atomic};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::{self, BufReader},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

mod cache;
mod sources;
use cache::RecordCache;
pub(crate) use sources::AutofillSource;

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CaptureHistoryEntry {
    id: String,
    captured_at: u64,
    serial: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    imported: Option<ImportMetadata>,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct ImportMetadata {
    server: crate::Server,
    imported_at: u64,
    login_at: Option<u64>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CaptureRecord {
    entry: CaptureHistoryEntry,
    response: LoginResponse,
    #[serde(skip)]
    inventory: std::sync::OnceLock<Result<Arc<super::AccountInventory>, String>>,
}

impl CaptureRecord {
    fn server(&self) -> Option<crate::Server> {
        self.entry
            .imported
            .as_ref()
            .map(|imported| imported.server)
            .or_else(|| sources::login_server(self.response.url.as_deref()?))
    }

    pub(crate) fn export_file_name(&self) -> String {
        format!("mash-capture-{}.txt", self.entry.captured_at)
    }

    pub(crate) fn export_to(&self, path: &Path) -> Result<(), String> {
        write_bytes_atomic(path, self.response.body.as_bytes(), "抓包结果")
    }

    fn retained_bytes(&self) -> usize {
        std::mem::size_of::<Self>()
            + 2 * std::mem::size_of::<usize>() // Arc counters
            + self.entry.id.capacity()
            + self.entry.serial.as_ref().map_or(0, String::capacity)
            + self.response.allocated_bytes()
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CaptureHistoryState {
    revision: u64,
    records: Vec<CaptureHistoryEntry>,
    default_record_id: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct HistoryIndex {
    version: u8,
    #[serde(default)]
    servers: std::collections::HashMap<String, crate::Server>,
    // Capture ID -> servant collection number -> manual rank. The capture's
    // region is recorded once in servers, including when editing legacy data.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    bond_overrides: BTreeMap<String, BTreeMap<u32, u64>>,
    records: Vec<CaptureHistoryEntry>,
    // Commit removals before unlinking payloads. Interrupted cleanup can be retried
    // without rediscovering deleted records during a future startup.
    pending_deletions: Vec<String>,
}

impl Default for HistoryIndex {
    fn default() -> Self {
        Self {
            version: 1,
            servers: Default::default(),
            bond_overrides: BTreeMap::new(),
            records: Vec::new(),
            pending_deletions: Vec::new(),
        }
    }
}

#[derive(Default)]
struct Inner {
    loaded: bool,
    index: HistoryIndex,
    revision: u64,
    // Includes records deleted during this session: polling must not resurrect them.
    seen: HashSet<String>,
    cache: RecordCache,
}

pub(crate) struct HistoryStore {
    root: std::sync::RwLock<HistoryLocation>,
    location: Option<crate::storage_management::CaptureLocation>,
    inner: Mutex<Inner>,
}

struct HistoryLocation {
    path: PathBuf,
    marker: Option<(PathBuf, String)>,
}

impl HistoryStore {
    #[cfg(test)]
    pub(crate) fn new(path: PathBuf) -> Self {
        Self {
            root: std::sync::RwLock::new(HistoryLocation { path, marker: None }),
            location: None,
            inner: Mutex::default(),
        }
    }

    pub(crate) fn for_profile(location: crate::storage_management::CaptureLocation) -> Self {
        Self {
            root: std::sync::RwLock::new(HistoryLocation { path: PathBuf::new(), marker: None }),
            location: Some(location),
            inner: Mutex::default(),
        }
    }

    // A shared lease spans one history operation. Migration takes an exclusive
    // lease and copies all histories before publishing the replacement root.
    fn reserve_location(&self) -> Result<Option<fs::File>, String> {
        let Some(location) = &self.location else { return Ok(None) };
        let lease = location.reserve()?;
        let (path, marker) = location.read()?;
        let current = self.root.read().unwrap();
        if current.path != path || current.marker != marker {
            drop(current);
            *self.root.write().unwrap() = HistoryLocation { path, marker };
        }
        Ok(Some(lease))
    }

    fn ensure_available(&self) -> Result<(), String> {
        let location = self.root.read().unwrap();
        if let Some((root, owner)) = &location.marker {
            crate::storage_management::ensure_managed_directory(root, owner)?;
        }
        Ok(())
    }

    fn root_path(&self) -> PathBuf {
        self.root.read().unwrap().path.clone()
    }

    fn path(&self, id: &str) -> Result<PathBuf, String> {
        record_path(&self.root_path(), id)
    }

    fn save_index(&self, index: &HistoryIndex) -> Result<(), String> {
        write_json_atomic(&self.root_path().join("index.json"), index, "抓包历史索引")
    }

    fn load(&self, inner: &mut Inner) -> Result<(), String> {
        self.ensure_available()?;
        if !inner.loaded {
            let (mut index, migrate) = match fs::File::open(self.root_path().join("index.json")) {
                Ok(file) => (
                    serde_json::from_reader(BufReader::new(file))
                        .map_err(|error| format!("抓包历史索引格式错误：{error}"))?,
                    false,
                ),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    (self.migrate_legacy()?, true)
                }
                Err(error) => return Err(format!("读取抓包历史索引失败：{error}")),
            };
            self.validate_index(&index)?;
            sort_entries(&mut index.records);
            if migrate {
                self.save_index(&index)?;
            }
            inner.seen = index.records.iter().map(|entry| entry.id.clone()).collect();
            inner.seen.extend(index.pending_deletions.iter().cloned());
            inner.index = index;
            inner.loaded = true;
        }
        self.cleanup_deleted(inner)
    }

    fn validate_index(&self, index: &HistoryIndex) -> Result<(), String> {
        if index.version != 1 {
            return Err("不支持的抓包历史索引版本".into());
        }
        let mut ids = HashSet::new();
        for id in index
            .records
            .iter()
            .map(|entry| &entry.id)
            .chain(&index.pending_deletions)
        {
            self.path(id)?;
            if !ids.insert(id) {
                return Err("抓包历史索引包含重复标识".into());
            }
        }
        Ok(())
    }

    /// Only older installations without an index need to parse every payload once.
    /// Do not overwrite or remove their files if any record cannot be read.
    fn migrate_legacy(&self) -> Result<HistoryIndex, String> {
        let entries = match fs::read_dir(self.root_path()) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(HistoryIndex::default())
            }
            Err(error) => return Err(format!("读取抓包历史失败：{error}")),
        };
        let mut index = HistoryIndex::default();
        for entry in entries {
            let path = entry.map_err(|error| error.to_string())?.path();
            let is_history_record = path.extension().and_then(|value| value.to_str())
                == Some("json")
                && path
                    .file_stem()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| uuid::Uuid::parse_str(name).is_ok());
            if !is_history_record {
                continue;
            }
            let record = read_record(&path)?;
            if self.path(&record.entry.id)? != path {
                return Err("抓包记录标识与文件不一致".into());
            }
            sources::index_server(&mut index, &record);
            index.records.push(record.entry);
        }
        sort_entries(&mut index.records);
        self.validate_index(&index)?;
        Ok(index)
    }

    fn cleanup_deleted(&self, inner: &mut Inner) -> Result<(), String> {
        if inner.index.pending_deletions.is_empty() {
            return Ok(());
        }
        for id in &inner.index.pending_deletions {
            match fs::remove_file(self.path(id)?) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(format!("删除抓包记录失败：{error}")),
            }
        }
        let mut index = inner.index.clone();
        index.pending_deletions.clear();
        self.save_index(&index)?;
        inner.index = index;
        Ok(())
    }

    pub(crate) fn record(&self, id: &str) -> Result<Arc<CaptureRecord>, String> {
        self.record_using(id, read_record)
    }

    fn record_using(
        &self,
        id: &str,
        read: impl FnOnce(&Path) -> Result<CaptureRecord, String>,
    ) -> Result<Arc<CaptureRecord>, String> {
        let _location = self.reserve_location()?;
        let entry = {
            let mut inner = self.inner.lock().unwrap();
            self.load(&mut inner)?;
            let entry = inner
                .index
                .records
                .iter()
                .find(|entry| entry.id == id)
                .cloned()
                .ok_or("抓包记录不存在")?;
            if let Some(record) = inner.cache.get(id) {
                return Ok(record);
            }
            entry
        };
        // Slow file I/O and parsing must not hold the index lock: users can
        // switch to another record or delete this one while it is being decoded.
        let record = {
            let root = self.root.read().unwrap();
            Arc::new(read(&record_path(&root.path, id)?)?)
        };
        if record.entry != entry {
            return Err("抓包记录与索引不一致".into());
        }
        let mut inner = self.inner.lock().unwrap();
        if !inner.index.records.contains(&entry) {
            return Err("抓包记录已删除".into());
        }
        if let Some(cached) = inner.cache.get(id) {
            return Ok(cached);
        }
        inner.cache.insert(record.clone());
        Ok(record)
    }

    /// Called from the preview command's blocking worker. The projection lives
    /// with the bounded raw record and is discarded on eviction or deletion.
    pub(crate) fn account_inventory(
        &self,
        id: &str,
        server: crate::Server,
    ) -> Result<Arc<super::AccountInventory>, String> {
        let record = self.record(id)?;
        if record.server() != Some(server) {
            return Err("请选择当前服区的登录抓包".into());
        }
        let inventory = record
            .inventory
            .get_or_init(|| {
                super::AccountInventory::parse(&record.response.body, server).map(Arc::new)
            })
            .clone()?;
        if !self
            .inner
            .lock()
            .unwrap()
            .index
            .records
            .iter()
            .any(|e| e.id == id)
        {
            return Err("抓包记录已删除".into());
        }
        Ok(inventory)
    }

    fn with_autofill_index<T>(
        &self,
        id: &str,
        server: crate::Server,
        action: impl FnOnce(&mut HistoryIndex) -> Result<T, String>,
    ) -> Result<T, String> {
        let _location = self.reserve_location()?;
        let mut inner = self.inner.lock().map_err(|e| e.to_string())?;
        self.load(&mut inner)?;
        let region = if let Some(region) = inner.index.servers.get(id) {
            Some(*region)
        } else {
            // Old indexes may lack the region even when accessed directly
            // without listing the autofill sources first.
            drop(inner);
            let region = sources::legacy_server(&self.path(id)?);
            inner = self.inner.lock().map_err(|e| e.to_string())?;
            region
        };
        if region != Some(server) || !inner.index.records.iter().any(|e| e.id == id) {
            return Err("预览依据已变化，请重新计算".into());
        }
        inner.index.servers.entry(id.into()).or_insert(server);
        action(&mut inner.index)
    }

    pub(crate) fn bond_overrides(
        &self,
        id: &str,
        server: crate::Server,
    ) -> Result<BTreeMap<u32, u64>, String> {
        self.with_autofill_index(id, server, |index| {
            Ok(index.bond_overrides.get(id).cloned().unwrap_or_default())
        })
    }

    pub(crate) fn set_bond_override(
        &self,
        id: &str,
        server: crate::Server,
        servant_id: u32,
        rank: Option<u64>,
    ) -> Result<(), String> {
        self.with_autofill_index(id, server, |index| {
            let mut next = index.clone();
            if let Some(rank) = rank {
                next.bond_overrides
                    .entry(id.into())
                    .or_default()
                    .insert(servant_id, rank);
            } else if let Some(ranks) = next.bond_overrides.get_mut(id) {
                ranks.remove(&servant_id);
                if ranks.is_empty() {
                    next.bond_overrides.remove(id);
                }
            }
            self.save_index(&next)?;
            *index = next;
            Ok(())
        })
    }

    /// Keep deletions and rank changes from interleaving with the project write.
    pub(crate) fn with_autofill_record<T>(
        &self,
        id: &str,
        server: crate::Server,
        expected: &BTreeMap<u32, u64>,
        write: impl FnOnce() -> Result<T, String>,
    ) -> Result<T, String> {
        self.with_autofill_index(id, server, |index| {
            if index.bond_overrides.get(id).unwrap_or(&BTreeMap::new()) != expected {
                return Err("预览依据已变化，请重新计算".into());
            }
            write()
        })
    }

    fn view(&self, inner: &Inner) -> CaptureHistoryState {
        CaptureHistoryState {
            revision: inner.revision,
            records: inner.index.records.clone(),
            default_record_id: inner.index.records.first().map(|entry| entry.id.clone()),
        }
    }

    pub(crate) fn sync(&self, capture: &ResponseState) -> Result<CaptureHistoryState, String> {
        let _location = self.reserve_location()?;
        let mut inner = self.inner.lock().unwrap();
        self.load(&mut inner)?;
        if let Some(response) = &capture.response {
            if !inner.seen.contains(&response.capture_id) {
                let record = CaptureRecord {
                    entry: CaptureHistoryEntry {
                        id: response.capture_id.clone(),
                        captured_at: response.captured_at,
                        serial: capture.serial.clone(),
                        imported: None,
                    },
                    response: response.clone(),
                    inventory: Default::default(),
                };
                self.save_record(&mut inner, record)?;
            }
        }
        Ok(self.view(&inner))
    }

    pub(super) fn save_import(
        &self,
        id: uuid::Uuid,
        body: &ImportedBody,
        server: crate::Server,
        imported_at: u64,
    ) -> Result<CaptureHistoryState, String> {
        let _location = self.reserve_location()?;
        let mut inner = self.inner.lock().unwrap();
        self.load(&mut inner)?;
        let id = id.to_string();
        let captured_at = body.login_at.unwrap_or(imported_at);
        let record = CaptureRecord {
            entry: CaptureHistoryEntry {
                id: id.clone(),
                captured_at,
                serial: None,
                imported: Some(ImportMetadata {
                    server,
                    imported_at,
                    login_at: body.login_at,
                }),
            },
            response: LoginResponse {
                capture_id: id,
                captured_at,
                record_id: None,
                url: None,
                status_code: None,
                byte_length: body.body.len(),
                format: "原始响应".into(),
                body: body.body.clone(),
                items: body.items.clone(),
            },
            inventory: Default::default(),
        };
        self.save_record(&mut inner, record)?;
        Ok(self.view(&inner))
    }

    fn save_record(&self, inner: &mut Inner, record: CaptureRecord) -> Result<(), String> {
        // The index only exposes a record after its entire response was saved.
        let path = self.path(&record.entry.id)?;
        write_json_atomic(&path, &record, "抓包记录")?;
        let mut index = inner.index.clone();
        sources::index_server(&mut index, &record);
        // Expire corrections in the same commit that publishes a new live
        // login, independently of the timestamps of any imported records.
        if record.entry.imported.is_none() {
            if let Some(server) = record.server() {
                index
                    .bond_overrides
                    .retain(|id, _| index.servers.get(id) != Some(&server));
            }
        }
        index.records.push(record.entry.clone());
        sort_entries(&mut index.records);
        if let Err(error) = self.save_index(&index) {
            if record.entry.imported.is_some() {
                let _ = fs::remove_file(path);
            }
            return Err(error);
        }
        inner.index = index;
        inner.revision += 1;
        inner.seen.insert(record.entry.id.clone());
        inner.cache.insert(Arc::new(record));
        Ok(())
    }

    pub(crate) fn delete(&self, id: Option<&str>) -> Result<CaptureHistoryState, String> {
        let _location = self.reserve_location()?;
        let mut inner = self.inner.lock().unwrap();
        self.load(&mut inner)?;
        let ids: Vec<_> = inner
            .index
            .records
            .iter()
            .filter(|entry| id.is_none_or(|id| entry.id == id))
            .map(|entry| entry.id.clone())
            .collect();
        if id.is_some() && ids.is_empty() {
            return Err("抓包记录不存在".into());
        }
        if !ids.is_empty() {
            let removed: HashSet<_> = ids.iter().collect();
            let mut index = inner.index.clone();
            index.records.retain(|entry| !removed.contains(&entry.id));
            index.servers.retain(|id, _| !removed.contains(id));
            index.bond_overrides.retain(|id, _| !removed.contains(id));
            index.pending_deletions = ids.clone();
            self.save_index(&index)?;
            inner.index = index;
            inner.revision += 1;
            for id in &ids {
                inner.cache.remove(id);
            }
            self.cleanup_deleted(&mut inner)?;
        }
        Ok(self.view(&inner))
    }

    pub(crate) fn body(&self, id: &str) -> Result<String, String> {
        Ok(self.record(id)?.response.body.clone())
    }
}

fn sort_entries(records: &mut [CaptureHistoryEntry]) {
    records.sort_by(|a, b| {
        b.captured_at
            .cmp(&a.captured_at)
            .then_with(|| b.id.cmp(&a.id))
    });
}

fn record_path(root: &Path, id: &str) -> Result<PathBuf, String> {
    let id = uuid::Uuid::parse_str(id).map_err(|_| "抓包记录标识无效")?;
    Ok(root.join(format!("{id}.json")))
}

fn read_record(path: &Path) -> Result<CaptureRecord, String> {
    let file = fs::File::open(path).map_err(|error| format!("读取抓包记录失败：{error}"))?;
    let record: CaptureRecord = serde_json::from_reader(BufReader::new(file))
        .map_err(|error| format!("抓包记录格式错误：{error}"))?;
    if record.entry.id != record.response.capture_id
        || record.entry.captured_at != record.response.captured_at
    {
        return Err("抓包记录与响应标识不一致".into());
    }
    Ok(record)
}

#[cfg(test)]
mod tests;
