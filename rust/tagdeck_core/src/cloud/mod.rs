pub mod acoustid;
pub mod artwork;
pub mod discogs;
pub mod lyrics;
pub mod musicbrainz;

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use ureq::Agent;

use crate::error::{Result, TagDeckError};

pub const DEFAULT_MUSICBRAINZ_BASE_URL: &str = "https://musicbrainz.org";
pub const DEFAULT_COVER_ART_BASE_URL: &str = "https://coverartarchive.org";
pub const DEFAULT_DISCOGS_BASE_URL: &str = "https://api.discogs.com";
pub const DEFAULT_ACOUSTID_BASE_URL: &str = "https://api.acoustid.org";
pub const DEFAULT_LRCLIB_BASE_URL: &str = "https://lrclib.net";
pub const DEFAULT_USER_AGENT: &str = "TagDeck/1.0.0 (https://github.com/CountZero-ono/tagdeck)";
pub const MAX_COVER_ART_BYTES: usize = 25 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CloudProvider {
    MusicBrainz,
    Discogs,
    AcoustId,
}

impl CloudProvider {
    pub fn rate_key(&self) -> &'static str {
        match self {
            Self::MusicBrainz => "musicbrainz",
            Self::Discogs => "discogs",
            Self::AcoustId => "acoustid",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloudConfig {
    pub musicbrainz_base_url: String,
    pub cover_art_base_url: String,
    pub discogs_base_url: String,
    pub acoustid_base_url: String,
    pub lrclib_base_url: String,
    pub user_agent: String,
    pub min_request_spacing_ms: u64,
    pub discogs_token: Option<String>,
    pub acoustid_api_key: Option<String>,
    pub fpcalc_path: Option<String>,
    pub timeout_secs: u64,
}

impl Default for CloudConfig {
    fn default() -> Self {
        Self {
            musicbrainz_base_url: DEFAULT_MUSICBRAINZ_BASE_URL.to_string(),
            cover_art_base_url: DEFAULT_COVER_ART_BASE_URL.to_string(),
            discogs_base_url: DEFAULT_DISCOGS_BASE_URL.to_string(),
            acoustid_base_url: DEFAULT_ACOUSTID_BASE_URL.to_string(),
            lrclib_base_url: DEFAULT_LRCLIB_BASE_URL.to_string(),
            user_agent: DEFAULT_USER_AGENT.to_string(),
            min_request_spacing_ms: 1100,
            discogs_token: None,
            acoustid_api_key: None,
            fpcalc_path: None,
            timeout_secs: 15,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CloudSearchQuery {
    pub artist: Option<String>,
    pub album: Option<String>,
    pub catalog_number: Option<String>,
    pub query: Option<String>,
    pub limit: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudReleaseSummary {
    pub provider: CloudProvider,
    pub release_id: String,
    pub title: String,
    pub artist: String,
    pub date: Option<String>,
    pub country: Option<String>,
    pub label: Option<String>,
    pub catalog_number: Option<String>,
    pub disc_count: u32,
    pub track_count: u32,
    pub score: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudTrackCandidate {
    pub disc_number: u32,
    pub track_number: u32,
    pub total_tracks_on_disc: Option<u32>,
    pub disc_subtitle: Option<String>,
    pub title: String,
    pub artist: Option<String>,
    pub duration_ms: Option<u64>,
    pub composer: Option<String>,
    pub conductor: Option<String>,
    pub orchestra: Option<String>,
    pub performer: Option<String>,
    pub work: Option<String>,
    pub recording_mbid: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudReleaseDetail {
    pub provider: CloudProvider,
    pub release_id: String,
    pub title: String,
    pub album_artist: String,
    pub date: Option<String>,
    pub year: Option<i32>,
    pub genre: Option<String>,
    pub label: Option<String>,
    pub catalog_number: Option<String>,
    pub total_discs: u32,
    pub country: Option<String>,
    pub release_mbid: Option<String>,
    pub artist_mbid: Option<String>,
    pub tracks: Vec<CloudTrackCandidate>,
    pub cover_art_urls: Vec<CoverArtCandidate>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FpcalcStatus {
    pub available: bool,
    pub resolved_path: Option<String>,
    pub version: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverArtCandidate {
    pub provider: CloudProvider,
    pub image_url: String,
    pub thumbnail_url: Option<String>,
    pub is_front: bool,
    pub types: Vec<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CoverArtMode {
    SidecarFrontFile,
    EmbedInAudio,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverArtApplyReport {
    pub mode: CoverArtMode,
    pub files_written: usize,
    pub tracks_updated: usize,
    pub in_place_flac_writes: usize,
    pub output_paths: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackCoverArt {
    pub mime: String,
    pub bytes: Vec<u8>,
    pub source: String,
}

static RATE_LIMITER: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();

pub(crate) fn enforce_rate_limit(key: &str, spacing_ms: u64) {
    if spacing_ms == 0 {
        return;
    }
    let spacing = Duration::from_millis(spacing_ms);
    let map = RATE_LIMITER.get_or_init(|| Mutex::new(HashMap::new()));
    let now = Instant::now();
    let target = {
        let mut guard = match map.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        let next = guard
            .get(key)
            .copied()
            .map(|last| (last + spacing).max(now))
            .unwrap_or(now);
        guard.insert(key.to_string(), next);
        next
    };
    if let Some(wait) = target.checked_duration_since(now) {
        if !wait.is_zero() {
            std::thread::sleep(wait);
        }
    }
}

pub(crate) fn build_agent(timeout_secs: u64) -> Agent {
    let config = Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(timeout_secs.max(1))))
        .http_status_as_error(false)
        .build();
    Agent::new_with_config(config)
}

pub(crate) fn http_get_bytes(
    cfg: &CloudConfig,
    rate_key: &str,
    url: &str,
    extra_header: Option<(&str, &str)>,
    max_bytes: usize,
    allow_404: bool,
) -> Result<(u16, Vec<u8>)> {
    let agent = build_agent(cfg.timeout_secs);

    for attempt in 0..2 {
        enforce_rate_limit(rate_key, cfg.min_request_spacing_ms);

        let mut req = agent
            .get(url)
            .header("User-Agent", &cfg.user_agent)
            .header("Accept", "application/json, image/*;q=0.9, */*;q=0.8");
        if let Some((name, val)) = extra_header {
            req = req.header(name, val);
        }

        let resp = req
            .call()
            .map_err(|e| TagDeckError::Network(format!("GET {url} failed: {e}")))?;
        let status = resp.status().as_u16();

        if (status == 429 || status == 503) && attempt == 0 {
            let wait_secs = resp
                .headers()
                .get("retry-after")
                .and_then(|h| h.to_str().ok())
                .and_then(|s| s.trim().parse::<u64>().ok())
                .unwrap_or(2)
                .clamp(1, 5);
            std::thread::sleep(Duration::from_secs(wait_secs));
            continue;
        }

        if allow_404 && status == 404 {
            return Ok((404, Vec::new()));
        }

        if status >= 400 {
            let body_preview = resp
                .into_body()
                .with_config()
                .limit(4096)
                .read_to_string()
                .unwrap_or_default();
            return Err(TagDeckError::Network(format!(
                "HTTP {status} from {url}: {}",
                body_preview.trim()
            )));
        }

        let bytes = resp
            .into_body()
            .with_config()
            .limit(max_bytes as u64)
            .read_to_vec()
            .map_err(|e| TagDeckError::Network(format!("Failed reading body from {url}: {e}")))?;

        return Ok((status, bytes));
    }

    Err(TagDeckError::Network(format!(
        "Rate limit retries exhausted for {url}"
    )))
}

pub(crate) fn http_get_json(
    cfg: &CloudConfig,
    rate_key: &str,
    url: &str,
    extra_header: Option<(&str, &str)>,
    allow_404: bool,
) -> Result<(u16, serde_json::Value)> {
    let (status, bytes) =
        http_get_bytes(cfg, rate_key, url, extra_header, 8 * 1024 * 1024, allow_404)?;
    if status == 404 {
        return Ok((404, serde_json::Value::Null));
    }
    let val: serde_json::Value = serde_json::from_slice(&bytes)?;
    Ok((status, val))
}

pub(crate) fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

pub(crate) fn push_unique_csv(target: &mut Vec<String>, candidate: &str) {
    let trimmed = candidate.trim();
    if trimmed.is_empty() {
        return;
    }
    if !target.iter().any(|s| s.eq_ignore_ascii_case(trimmed)) {
        target.push(trimmed.to_string());
    }
}

pub(crate) fn join_opt_csv(items: Vec<String>) -> Option<String> {
    if items.is_empty() {
        None
    } else {
        Some(items.join("; "))
    }
}
