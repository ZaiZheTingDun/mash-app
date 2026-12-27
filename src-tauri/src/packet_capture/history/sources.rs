use super::*;
use crate::{packet_capture::response::target_url, Server};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AutofillSource {
    pub id: String,
    pub captured_at: u64,
    pub server: Server,
}

pub(super) fn login_server(url: &str) -> Option<Server> {
    [Server::Cn, Server::Jp]
        .into_iter()
        .find(|server| target_url(*server, url).is_some())
}

pub(super) fn index_server(index: &mut HistoryIndex, record: &CaptureRecord) {
    if let Some(server) = record.server() {
        index.servers.insert(record.entry.id.clone(), server);
    }
}

// Older pretty-printed records put response.url before the potentially large body.
// Deserialize only that header. Compact/reordered legacy JSON uses a metadata projection.
pub(super) fn legacy_server(path: &Path) -> Option<Server> {
    let file = fs::File::open(path).ok()?;
    let mut reader = BufReader::new(file);
    let mut prefix = String::new();
    use std::io::Read;
    reader.by_ref().take(8192).read_to_string(&mut prefix).ok();
    for line in prefix.lines() {
        if let Some(raw) = line.strip_prefix("    \"url\": ") {
            if let Ok(url) = serde_json::from_str::<String>(raw.trim_end_matches(',')) {
                return login_server(&url);
            }
        }
    }
    #[derive(Deserialize)]
    struct Header {
        entry: Entry,
        response: Source,
    }
    #[derive(Deserialize)]
    struct Entry {
        imported: Option<ImportMetadata>,
    }
    #[derive(Deserialize)]
    struct Source {
        url: Option<String>,
    }
    let file = fs::File::open(path).ok()?;
    let header: Header = serde_json::from_reader(BufReader::new(file)).ok()?;
    header
        .entry
        .imported
        .map(|imported| imported.server)
        .or_else(|| login_server(header.response.url.as_deref()?))
}

impl HistoryStore {
    pub(crate) fn autofill_sources(&self, server: Server) -> Result<Vec<AutofillSource>, String> {
        let _location = self.reserve_location()?;
        let (records, known) = {
            let mut inner = self.inner.lock().unwrap();
            self.load(&mut inner)?;
            (inner.index.records.clone(), inner.index.servers.clone())
        };
        let mut discovered = Vec::new();
        for entry in &records {
            if !known.contains_key(&entry.id) {
                let root = self.root.read().unwrap();
                if let Some(region) = legacy_server(&record_path(&root.path, &entry.id)?) {
                    discovered.push((entry.id.clone(), region));
                }
            }
        }
        let mut inner = self.inner.lock().unwrap();
        for (id, region) in discovered {
            if inner.index.records.iter().any(|e| e.id == id) {
                inner.index.servers.insert(id, region);
            }
        }
        Ok(inner
            .index
            .records
            .iter()
            .filter(|e| inner.index.servers.get(&e.id) == Some(&server))
            .map(|e| AutofillSource {
                id: e.id.clone(),
                captured_at: e.captured_at,
                server,
            })
            .collect())
    }
}
