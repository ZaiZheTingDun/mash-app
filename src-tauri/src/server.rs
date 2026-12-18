//! Server selection and stream-size invariants shared across commands and runners.

use std::fmt;
use std::str::FromStr;

// ---------------------------------------------------------------------------
// Server selection (global app setting). Drives which template/config bundle
// the sidecar loads, which OCR model RapidOCR pins, and how
// `load_servant_metadata` localizes the servant + NP names it sends into
// `find_supports`. Default is JP because that's the only data the project
// originally shipped — flipping the default here would break every existing
// install whose templates assume Japanese UI text.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Server {
    Jp,
    Cn,
    Tw,
}

impl Default for Server {
    fn default() -> Self {
        Self::Jp
    }
}

impl Server {
    pub(crate) const ALL: [Self; 3] = [Self::Jp, Self::Cn, Self::Tw];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Jp => "日服",
            Self::Cn => "国服",
            Self::Tw => "繁体字服",
        }
    }

    /// Lowercase directory token used under `resources/servers/{token}/...`.
    /// Kept intentionally tiny so the resource resolvers stay one-liners.
    pub fn dir_token(&self) -> &'static str {
        match self {
            Self::Jp => "jp",
            Self::Cn => "cn",
            Self::Tw => "tw",
        }
    }
}

impl fmt::Display for Server {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Jp => write!(f, "JP"),
            Self::Cn => write!(f, "CN"),
            Self::Tw => write!(f, "TW"),
        }
    }
}

impl FromStr for Server {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_uppercase().as_str() {
            "JP" => Ok(Self::Jp),
            "CN" => Ok(Self::Cn),
            "TW" => Ok(Self::Tw),
            other => Err(format!("unknown server: {other}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taiwan_is_distinct_in_settings_and_resources() {
        assert_eq!("tw".parse::<Server>(), Ok(Server::Tw));
        assert_eq!(serde_json::from_str::<Server>("\"TW\"").unwrap(), Server::Tw);
        assert_eq!(serde_json::to_string(&Server::Tw).unwrap(), "\"TW\"");
        assert_eq!(Server::Tw.dir_token(), "tw");
        assert_eq!(Server::default(), Server::Jp);
    }
}

// ---------------------------------------------------------------------------
// Keep the capture cap independent of the minimum accepted resolution.
// Bit rate is the H.264 budget. The frame-rate cap keeps the emulator's
// encoder and the host-side decoder from processing frames far faster than
// the automation polling loop can consume them.
// ---------------------------------------------------------------------------
pub const STREAM_MAX_SIZE: u32 = 1920;
pub(crate) const STREAM_MIN_SIZE: (u32, u32) = (1280, 720);
// Only these decoded sizes are supported below the original 1080p minimum.
// The encoder can round a 1600×900 display to either 896 or 904 rows.
pub(crate) const STREAM_LOW_SIZES: [(u32, u32); 4] =
    [STREAM_MIN_SIZE, (1600, 896), (1600, 900), (1600, 904)];
pub(crate) const STREAM_UNRESTRICTED_SIZE: (u32, u32) = (1920, 1080);
pub const STREAM_BIT_RATE: u32 = 12_000_000;
pub const STREAM_MAX_FPS: u32 = 15;

pub fn is_supported_stream_resolution(width: u32, height: u32) -> bool {
    let long = width.max(height);
    let short = width.min(height);
    (long >= STREAM_UNRESTRICTED_SIZE.0 && short >= STREAM_UNRESTRICTED_SIZE.1)
        || STREAM_LOW_SIZES.contains(&(long, short))
}

pub fn stream_resolution_error(width: u32, height: u32) -> String {
    let size = |(w, h)| format!("{w}×{h}");
    let minimum = size(STREAM_MIN_SIZE);
    let cause = if width.max(height) < STREAM_MIN_SIZE.0 || width.min(height) < STREAM_MIN_SIZE.1 {
        format!("低于最低支持尺寸 {minimum}")
    } else {
        "暂不支持该尺寸".to_string()
    };
    let [_, rounded_down, recommended, rounded_up] = STREAM_LOW_SIZES;
    format!(
        "当前视频流分辨率为 {width}×{height}，{cause}。请将模拟器或设备调整为 {minimum}、{} 或至少 {} 后重试。{}p 编码后的 {} 和 {} 也受支持。",
        size(recommended),
        size(STREAM_UNRESTRICTED_SIZE),
        recommended.1,
        size(rounded_down),
        size(rounded_up),
    )
}
