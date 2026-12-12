use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use ureq::Agent;
use uuid::Uuid;

use crate::error::{Result, TagDeckError};
use crate::model::TrackRecord;
use crate::path_engine::normalize_rel_path_str;

const USER_AGENT: &str = "TagDeck/1.0.0";
const MAX_HTTP_BODY_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VolumioConfig {
    pub base_url: String,
    pub uri_prefix: Option<String>,
    pub timeout_secs: u64,
}

impl Default for VolumioConfig {
    fn default() -> Self {
        Self {
            base_url: String::new(),
            uri_prefix: None,
            timeout_secs: 5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VolumioRescanMode {
    UpdateDb,
    RescanDb,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VolumioSystemInfo {
    pub name: Option<String>,
    pub system_version: Option<String>,
    pub artists: Option<u64>,
    pub albums: Option<u64>,
    pub songs: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VolumioPlaylistExportReport {
    pub output_path: String,
    pub track_count: usize,
    pub pushed_to_server: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EngineIoVersion {
    V3,
    V4,
}

#[derive(Serialize)]
struct VolumioPlaylistEntry {
    service: &'static str,
    uri: String,
    title: String,
    artist: String,
    album: String,
}

/// Validates and normalizes a Volumio server base URL (`http://` or `https://`).
pub fn normalize_volumio_base_url(base_url: &str) -> Result<String> {
    let trimmed = base_url.trim();
    let rest = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("https://"))
        .ok_or_else(|| {
            TagDeckError::InvalidConfig(
                "Volumio URL must start with http:// or https://".to_string(),
            )
        })?;
    let clean = trimmed.trim_end_matches('/');
    let host_part = rest.trim_end_matches('/');
    if host_part.is_empty() || host_part.starts_with('/') {
        return Err(TagDeckError::InvalidConfig(
            "Volumio URL must include a host name or IP address".to_string(),
        ));
    }
    Ok(clean.to_string())
}

/// Maps a library-relative path onto Volumio's MPD URI prefix without a leading slash.
pub fn format_volumio_uri(uri_prefix: Option<&str>, rel_path: &str) -> Result<String> {
    let norm_rel = normalize_rel_path_str(rel_path)?;
    if let Some(raw_prefix) = uri_prefix {
        let forward = raw_prefix.replace('\\', "/");
        let clean_prefix = forward.trim().trim_matches('/').trim();
        if !clean_prefix.is_empty() {
            return Ok(format!("{clean_prefix}/{norm_rel}"));
        }
    }
    Ok(norm_rel)
}

/// Checks connectivity to Volumio and fetches system info plus best-effort collection stats.
pub fn volumio_ping(cfg: &VolumioConfig) -> Result<VolumioSystemInfo> {
    let base = normalize_volumio_base_url(&cfg.base_url)?;
    let agent = build_volumio_agent(cfg.timeout_secs);

    let sys_url = format!("{base}/api/v1/getSystemInfo");
    let sys_val = get_json(&agent, &sys_url, "Volumio system info")?;

    let name = non_empty_str(&sys_val, "name");
    let system_version = non_empty_str(&sys_val, "systemversion")
        .or_else(|| non_empty_str(&sys_val, "system_version"))
        .or_else(|| non_empty_str(&sys_val, "version"));

    let stats_url = format!("{base}/api/v1/collectionstats");
    let (artists, albums, songs) = match get_json(&agent, &stats_url, "Volumio collection stats") {
        Ok(stats_val) => (
            parse_u64_field(&stats_val, "artists"),
            parse_u64_field(&stats_val, "albums"),
            parse_u64_field(&stats_val, "songs"),
        ),
        Err(_) => (None, None, None),
    };

    Ok(VolumioSystemInfo {
        name,
        system_version,
        artists,
        albums,
        songs,
    })
}

/// Triggers an incremental (`updateDb`) or full (`rescanDb`) Volumio library refresh via Socket.IO HTTP polling.
pub fn volumio_trigger_rescan(cfg: &VolumioConfig, mode: VolumioRescanMode) -> Result<String> {
    let event = match mode {
        VolumioRescanMode::UpdateDb => "updateDb",
        VolumioRescanMode::RescanDb => "rescanDb",
    };
    emit_socketio_events(cfg, &[format!("42[\"{event}\"]")])?;
    Ok(format!("Triggered Volumio {event}"))
}

/// Atomically exports tracks as a Volumio `/data/playlist/<name>` JSON array.
pub fn export_tracks_to_volumio_playlist(
    tracks: &[TrackRecord],
    dest_path: &Path,
    uri_prefix: Option<&str>,
) -> Result<VolumioPlaylistExportReport> {
    if dest_path.as_os_str().is_empty() {
        return Err(TagDeckError::InvalidConfig(
            "Destination path cannot be empty".to_string(),
        ));
    }

    let mut entries = Vec::with_capacity(tracks.len());
    for track in tracks {
        let uri = format_volumio_uri(uri_prefix, &track.rel_path)?;
        let title = track
            .metadata
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .or_else(|| {
                Path::new(&track.rel_path)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
            })
            .unwrap_or_else(|| "Untitled".to_string());
        let artist = track
            .metadata
            .artist
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                track
                    .metadata
                    .album_artist
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or("")
            .to_string();
        let album = track
            .metadata
            .album
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("")
            .to_string();

        entries.push(VolumioPlaylistEntry {
            service: "mpd",
            uri,
            title,
            artist,
            album,
        });
    }

    let mut json_buf = serde_json::to_string_pretty(&entries)?;
    json_buf.push('\n');

    if let Some(parent) = dest_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let parent = dest_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let tmp = parent.join(format!(".tagdeck_volumio_tmp_{}", Uuid::new_v4()));
    let write_res: Result<()> = (|| {
        let mut f = OpenOptions::new().create_new(true).write(true).open(&tmp)?;
        f.write_all(json_buf.as_bytes())?;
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

    Ok(VolumioPlaylistExportReport {
        output_path: dest_path.to_string_lossy().into_owned(),
        track_count: tracks.len(),
        pushed_to_server: false,
    })
}

/// Pushes a playlist directly to Volumio via Socket.IO `createPlaylist` + `addToPlaylist` events.
pub fn volumio_push_playlist(
    cfg: &VolumioConfig,
    playlist_name: &str,
    tracks: &[TrackRecord],
) -> Result<VolumioPlaylistExportReport> {
    let clean_name = playlist_name.trim();
    if clean_name.is_empty() {
        return Err(TagDeckError::InvalidConfig(
            "Playlist name cannot be empty".to_string(),
        ));
    }

    let mut packets = Vec::with_capacity(tracks.len() + 1);
    let create_payload = serde_json::json!({ "name": clean_name });
    packets.push(format!("42[\"createPlaylist\",{create_payload}]"));

    for track in tracks {
        let uri = format_volumio_uri(cfg.uri_prefix.as_deref(), &track.rel_path)?;
        let add_payload = serde_json::json!({
            "name": clean_name,
            "service": "mpd",
            "uri": uri,
        });
        packets.push(format!("42[\"addToPlaylist\",{add_payload}]"));
    }

    emit_socketio_events(cfg, &packets)?;

    Ok(VolumioPlaylistExportReport {
        output_path: clean_name.to_string(),
        track_count: tracks.len(),
        pushed_to_server: true,
    })
}

fn build_volumio_agent(timeout_secs: u64) -> Agent {
    let agent_cfg = Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(timeout_secs.max(1))))
        .http_status_as_error(false)
        .build();
    Agent::new_with_config(agent_cfg)
}

fn get_json(agent: &Agent, url: &str, label: &str) -> Result<serde_json::Value> {
    let resp = agent
        .get(url)
        .header("User-Agent", USER_AGENT)
        .call()
        .map_err(|e| TagDeckError::Network(format!("{label} request to {url} failed: {e}")))?;

    let status = resp.status().as_u16();
    if status >= 400 {
        return Err(TagDeckError::Network(format!(
            "{label} returned HTTP {status} from {url}"
        )));
    }

    let bytes = resp
        .into_body()
        .with_config()
        .limit(MAX_HTTP_BODY_BYTES)
        .read_to_vec()
        .map_err(|e| TagDeckError::Network(format!("Failed reading {label} response: {e}")))?;
    Ok(serde_json::from_slice(&bytes)?)
}

fn non_empty_str(val: &serde_json::Value, key: &str) -> Option<String> {
    val.get(key)
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

fn parse_u64_field(val: &serde_json::Value, key: &str) -> Option<u64> {
    val.get(key).and_then(|v| {
        v.as_u64()
            .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
    })
}

fn emit_socketio_events(cfg: &VolumioConfig, packets: &[String]) -> Result<()> {
    let base = normalize_volumio_base_url(&cfg.base_url)?;
    let agent = build_volumio_agent(cfg.timeout_secs);

    let eio3_url = format!("{base}/socket.io/?EIO=3&transport=polling&b64=1");
    let resp3 = agent
        .get(&eio3_url)
        .header("User-Agent", USER_AGENT)
        .call()
        .map_err(|e| {
            TagDeckError::Network(format!(
                "Volumio Socket.IO handshake to {eio3_url} failed: {e}"
            ))
        })?;
    let status3 = resp3.status().as_u16();

    let (version, handshake_body) = if status3 == 400 {
        // Volumio 4 uses Engine.IO v4 / Socket.IO v4 and rejects EIO=3 with HTTP 400.
        let eio4_url = format!("{base}/socket.io/?EIO=4&transport=polling");
        let resp4 = agent
            .get(&eio4_url)
            .header("User-Agent", USER_AGENT)
            .call()
            .map_err(|e| {
                TagDeckError::Network(format!(
                    "Volumio Socket.IO v4 handshake to {eio4_url} failed: {e}"
                ))
            })?;
        let status4 = resp4.status().as_u16();
        if status4 >= 400 {
            return Err(TagDeckError::Network(format!(
                "Volumio Socket.IO handshake returned HTTP {status4} from {eio4_url}"
            )));
        }
        let body4 = read_text_body(resp4, "Volumio Socket.IO v4 handshake")?;
        (EngineIoVersion::V4, body4)
    } else if status3 >= 400 {
        return Err(TagDeckError::Network(format!(
            "Volumio Socket.IO handshake returned HTTP {status3} from {eio3_url}"
        )));
    } else {
        let body3 = read_text_body(resp3, "Volumio Socket.IO handshake")?;
        (EngineIoVersion::V3, body3)
    };

    let sid = extract_eio_sid(&handshake_body)?;

    match version {
        EngineIoVersion::V3 => {
            let post_url = format!("{base}/socket.io/?EIO=3&transport=polling&b64=1&sid={sid}");
            for packet in packets {
                let framed = format!("{}:{packet}", packet.encode_utf16().count());
                post_eio_packet(&agent, &post_url, &framed)?;
            }
        }
        EngineIoVersion::V4 => {
            let post_url = format!("{base}/socket.io/?EIO=4&transport=polling&sid={sid}");
            post_eio_packet(&agent, &post_url, "40")?;
            for packet in packets {
                post_eio_packet(&agent, &post_url, packet)?;
            }
        }
    }

    Ok(())
}

fn read_text_body(resp: ureq::http::Response<ureq::Body>, label: &str) -> Result<String> {
    let bytes = resp
        .into_body()
        .with_config()
        .limit(MAX_HTTP_BODY_BYTES)
        .read_to_vec()
        .map_err(|e| TagDeckError::Network(format!("Failed reading {label} response: {e}")))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn post_eio_packet(agent: &Agent, url: &str, body: &str) -> Result<()> {
    let resp = agent
        .post(url)
        .header("User-Agent", USER_AGENT)
        .header("Content-Type", "text/plain;charset=UTF-8")
        .send(body)
        .map_err(|e| TagDeckError::Network(format!("Volumio Socket.IO POST to {url} failed: {e}")))?;
    let status = resp.status().as_u16();
    if status >= 400 {
        return Err(TagDeckError::Network(format!(
            "Volumio Socket.IO POST returned HTTP {status} from {url}"
        )));
    }
    Ok(())
}

fn extract_eio_sid(body: &str) -> Result<String> {
    let json_start = body.find('{').ok_or_else(|| {
        TagDeckError::Network("Volumio Socket.IO handshake missing JSON payload".to_string())
    })?;
    let val = serde_json::Deserializer::from_str(&body[json_start..])
        .into_iter::<serde_json::Value>()
        .next()
        .ok_or_else(|| {
            TagDeckError::Network("Volumio Socket.IO handshake JSON payload was empty".to_string())
        })?
        .map_err(|e| {
            TagDeckError::Network(format!(
                "Invalid JSON in Volumio Socket.IO handshake: {e}"
            ))
        })?;

    let sid = val
        .get("sid")
        .and_then(|v| v.as_str())
        .ok_or_else(|| {
            TagDeckError::Network("Volumio Socket.IO handshake missing 'sid' field".to_string())
        })?;

    if sid.is_empty()
        || sid
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '&' | '?' | '#'))
    {
        return Err(TagDeckError::Network(
            "Volumio Socket.IO handshake returned invalid 'sid'".to_string(),
        ));
    }

    Ok(sid.to_string())
}
