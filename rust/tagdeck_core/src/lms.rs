use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::json;
use ureq::Agent;
use uuid::Uuid;

use crate::error::{Result, TagDeckError};
use crate::model::TrackRecord;
use crate::path_engine::{to_server_m3u8_path, LibraryConfig};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LmsConfig {
    pub base_url: String,
    pub username: Option<String>,
    pub password: Option<String>,
    pub timeout_secs: u64,
}

impl Default for LmsConfig {
    fn default() -> Self {
        Self {
            base_url: String::new(),
            username: None,
            password: None,
            timeout_secs: 5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LmsRescanMode {
    Incremental,
    WipeCache,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LmsServerStatus {
    pub version: Option<String>,
    pub total_songs: Option<u64>,
    pub total_albums: Option<u64>,
    pub total_artists: Option<u64>,
    pub rescanning: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct M3u8ExportReport {
    pub output_path: String,
    pub track_count: usize,
    pub used_server_paths: bool,
}

pub fn normalize_jsonrpc_url(base_url: &str) -> Result<String> {
    let trimmed = base_url.trim();
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return Err(TagDeckError::InvalidConfig(
            "LMS URL must start with http:// or https://".to_string(),
        ));
    }
    let clean = trimmed.trim_end_matches('/');
    if clean.ends_with("/jsonrpc.js") {
        Ok(clean.to_string())
    } else {
        Ok(format!("{clean}/jsonrpc.js"))
    }
}

pub fn lms_ping(cfg: &LmsConfig) -> Result<LmsServerStatus> {
    let val = lms_rpc(cfg, json!(["", ["serverstatus", 0, 0]]))?;
    let result = val.get("result").unwrap_or(&serde_json::Value::Null);

    let parse_u64 = |key: &str| -> Option<u64> {
        result.get(key).and_then(|v| {
            v.as_u64()
                .or_else(|| v.as_str().and_then(|s| s.parse::<u64>().ok()))
        })
    };

    Ok(LmsServerStatus {
        version: result
            .get("version")
            .and_then(|v| v.as_str())
            .map(ToOwned::to_owned),
        total_songs: parse_u64("info total songs"),
        total_albums: parse_u64("info total albums"),
        total_artists: parse_u64("info total artists"),
        rescanning: parse_u64("rescan").unwrap_or(0) != 0,
    })
}

pub fn lms_trigger_rescan(cfg: &LmsConfig, mode: LmsRescanMode) -> Result<String> {
    let cmd = match mode {
        LmsRescanMode::Incremental => "rescan",
        LmsRescanMode::WipeCache => "wipecache",
    };
    lms_rpc(cfg, json!(["", [cmd]]))?;
    Ok(format!("Triggered LMS {cmd}"))
}

fn lms_rpc(cfg: &LmsConfig, params: serde_json::Value) -> Result<serde_json::Value> {
    let url = normalize_jsonrpc_url(&cfg.base_url)?;
    let agent_cfg = Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(cfg.timeout_secs.max(1))))
        .http_status_as_error(false)
        .build();
    let agent = Agent::new_with_config(agent_cfg);

    let payload = json!({
        "id": 1,
        "method": "slim.request",
        "params": params,
    });

    let mut req = agent
        .post(&url)
        .header("Content-Type", "application/json")
        .header("User-Agent", "TagDeck/1.0.0");

    if let Some(auth) = basic_auth_header(cfg.username.as_deref(), cfg.password.as_deref()) {
        req = req.header("Authorization", &auth);
    }

    let resp = req
        .send_json(&payload)
        .map_err(|e| TagDeckError::Network(format!("LMS request to {url} failed: {e}")))?;

    let status = resp.status().as_u16();
    if status >= 400 {
        return Err(TagDeckError::Network(format!(
            "LMS returned HTTP {status} from {url}"
        )));
    }

    let bytes = resp
        .into_body()
        .with_config()
        .limit(1024 * 1024)
        .read_to_vec()
        .map_err(|e| TagDeckError::Network(format!("Failed reading LMS response: {e}")))?;
    let val: serde_json::Value = serde_json::from_slice(&bytes)?;
    if let Some(err) = val.get("error").filter(|v| !v.is_null()) {
        return Err(TagDeckError::Network(format!("LMS JSON-RPC error: {err}")));
    }
    Ok(val)
}

pub fn export_tracks_to_m3u8(
    config: &LibraryConfig,
    tracks: &[TrackRecord],
    dest_path: &Path,
    use_server_paths: bool,
) -> Result<M3u8ExportReport> {
    let mut buf = String::from("#EXTM3U\n");
    for track in tracks {
        let secs = (track.properties.duration_ms / 1000) as i64;
        let artist = track
            .metadata
            .artist
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Unknown Artist");
        let title = track
            .metadata
            .title
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Untitled");
        let clean_label = format!("{artist} - {title}").replace(['\r', '\n'], " ");
        buf.push_str(&format!("#EXTINF:{secs},{clean_label}\n"));

        let line_path = if use_server_paths {
            to_server_m3u8_path(config, &track.rel_path)?
        } else {
            config
                .resolve_rel_path(&track.rel_path)?
                .to_string_lossy()
                .into_owned()
        };
        buf.push_str(&line_path);
        buf.push('\n');
    }

    if let Some(parent) = dest_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let parent = dest_path.parent().unwrap_or_else(|| Path::new("."));
    let tmp = parent.join(format!(".tagdeck_m3u8_tmp_{}", Uuid::new_v4()));
    let write_res: Result<()> = (|| {
        let mut f = OpenOptions::new().create_new(true).write(true).open(&tmp)?;
        f.write_all(buf.as_bytes())?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    if let Err(err) = fs::rename(&tmp, dest_path) {
        let _ = fs::remove_file(&tmp);
        return Err(err.into());
    }

    Ok(M3u8ExportReport {
        output_path: dest_path.to_string_lossy().into_owned(),
        track_count: tracks.len(),
        used_server_paths: use_server_paths,
    })
}

fn basic_auth_header(username: Option<&str>, password: Option<&str>) -> Option<String> {
    let user = username.map(str::trim).filter(|s| !s.is_empty())?;
    let pass = password.unwrap_or("");
    let raw = format!("{user}:{pass}");
    Some(format!("Basic {}", base64_encode(raw.as_bytes())))
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}
