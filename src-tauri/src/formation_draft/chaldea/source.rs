//! Only numeric IDs reach the network. Links with embedded data are entirely local.
use super::Share;
use crate::formation_share::{MAX_JSON_BYTES, MAX_TEXT_BYTES};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use reqwest::{blocking::Client, header, StatusCode, Url};
use std::{
    io::Read,
    sync::Mutex,
    time::{Duration, Instant, SystemTime},
};

#[derive(Debug, PartialEq)]
pub(super) enum Source {
    Id(u64),
    Data(String),
}

fn id(value: &str) -> Result<Source, String> {
    value
        .parse::<u64>()
        .ok()
        .filter(|n| *n > 0)
        .map(Source::Id)
        .ok_or_else(|| "Chaldea 队伍 ID 应为正整数".into())
}

pub(super) fn parse(text: &str) -> Result<Option<Source>, String> {
    let text = text.trim();
    if !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()) {
        return id(text).map(Some);
    }
    if !text.contains("://") {
        return Ok(None);
    }
    if text.len() > MAX_TEXT_BYTES {
        return Err("分享链接过长，请改用 Chaldea 队伍 ID".into());
    }
    let url = Url::parse(text).map_err(|_| "分享链接格式不正确")?;
    if !matches!(
        url.host_str(),
        Some("link.chaldea.center" | "chaldea.center" | "cn.chaldea.center")
    ) || !matches!(url.scheme(), "https" | "http")
        || url.path().trim_end_matches('/') != "/laplace/share"
    {
        return Err("请粘贴 Chaldea 的队伍分享链接或队伍 ID".into());
    }
    let mut team_id = None;
    for (key, value) in url.query_pairs() {
        match key.as_ref() {
            "data" => return Ok(Some(Source::Data(value.replace(' ', "+")))),
            "id" => team_id = Some(value),
            _ => {}
        }
    }
    id(&team_id.ok_or("链接中没有队伍 ID 或分享数据")?).map(Some)
}

fn decode(data: &str) -> Result<Share, String> {
    let encoded = data
        .strip_prefix('G')
        .or_else(|| data.starts_with("H4s").then_some(data))
        .ok_or("无法识别 Chaldea 分享数据版本")?;
    let bytes = URL_SAFE_NO_PAD
        .decode(
            encoded
                .trim_end_matches('=')
                .replace('+', "-")
                .replace('/', "_"),
        )
        .map_err(|_| "Chaldea 分享数据编码不完整")?;
    let mut json = Vec::new();
    flate2::read::GzDecoder::new(&bytes[..])
        .take(MAX_JSON_BYTES as u64 + 1)
        .read_to_end(&mut json)
        .map_err(|_| "无法解压 Chaldea 分享数据")?;
    if json.len() > MAX_JSON_BYTES {
        return Err("Chaldea 分享内容超过 1 MiB".into());
    }
    serde_json::from_slice(&json).map_err(|e| format!("无法读取 Chaldea 队伍：{e}"))
}

#[derive(Default)]
pub(crate) struct Cache(Mutex<CacheState>);

#[derive(Default)]
struct CacheState {
    last: Option<(u64, Instant, String)>,
    retry_at: Option<SystemTime>,
}

impl Cache {
    pub(super) fn read(&self, source: Source) -> Result<(Share, Option<u64>), String> {
        match source {
            Source::Data(data) => Ok((decode(&data)?, None)),
            Source::Id(id) => Ok((self.fetch(id)?, Some(id))),
        }
    }

    fn fetch(&self, id: u64) -> Result<Share, String> {
        {
            let cache = self.0.lock().map_err(|e| e.to_string())?;
            if let Some((last, at, data)) = &cache.last {
                if *last == id && at.elapsed() < Duration::from_secs(60) {
                    return decode(data);
                }
            }
            if let Some(wait) = cache
                .retry_at
                .and_then(|t| t.duration_since(SystemTime::now()).ok())
            {
                return Err(format!(
                    "Chaldea 请求过于频繁，请在 {} 秒后重试",
                    wait.as_secs() + 1
                ));
            }
        }
        let client = Client::builder()
            .user_agent(concat!(
                "Mash/",
                env!("CARGO_PKG_VERSION"),
                " (+https://github.com/ZaiZheTingDun/mash-app)"
            ))
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|e| e.to_string())?;
        let response = client
            .get(format!("https://api.chaldea.center/api/v1/teams/{id}"))
            .header(header::ACCEPT, "application/json")
            .send()
            .map_err(|_| "无法连接 Chaldea，请重试或粘贴含完整数据的链接")?;
        self.read_response(id, response)
    }

    pub(super) fn read_response(
        &self,
        id: u64,
        response: reqwest::blocking::Response,
    ) -> Result<Share, String> {
        match response.status() {
            StatusCode::OK => {}
            StatusCode::NOT_FOUND => {
                return Err(format!("未找到公开队伍 #{id}，请核对 Chaldea 队伍 ID"))
            }
            StatusCode::TOO_MANY_REQUESTS => {
                let retry = response
                    .headers()
                    .get(header::RETRY_AFTER)
                    .and_then(|h| h.to_str().ok())
                    .and_then(|s| {
                        s.parse()
                            .ok()
                            .and_then(|v| SystemTime::now().checked_add(Duration::from_secs(v)))
                            .or_else(|| httpdate::parse_http_date(s).ok())
                    });
                self.0.lock().map_err(|e| e.to_string())?.retry_at = retry;
                return Err("Chaldea 请求过于频繁，请稍后重试或粘贴完整数据链接".into());
            }
            status => return Err(format!("读取 Chaldea 队伍失败（{status}），请稍后重试")),
        }
        #[derive(serde::Deserialize)]
        struct Response {
            id: u64,
            data: String,
        }
        let body: Response = serde_json::from_reader(response.take(MAX_JSON_BYTES as u64 + 1))
            .map_err(|_| "Chaldea 返回的队伍数据不完整")?;
        if body.id != id || body.data.len() > MAX_TEXT_BYTES {
            return Err("Chaldea 返回的队伍编号不符或内容过大".into());
        }
        let share = decode(&body.data)?;
        self.0.lock().map_err(|e| e.to_string())?.last = Some((id, Instant::now(), body.data));
        Ok(share)
    }
}
