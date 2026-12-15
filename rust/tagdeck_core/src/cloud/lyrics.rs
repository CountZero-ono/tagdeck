use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::cloud::{build_agent, url_encode, CloudConfig};
use crate::db::LibraryDb;
use crate::error::{Result, TagDeckError};
use crate::path_engine::LibraryConfig;
use crate::tagging::read_track_lyrics;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LyricsMatchStatus {
    Synced,
    Plain,
    Instrumental,
    NotFound,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricsLookupResult {
    pub track_id: i64,
    pub status: LyricsMatchStatus,
    pub synced_lyrics: Option<String>,
    pub plain_lyrics: Option<String>,
    pub matched_artist: Option<String>,
    pub matched_title: Option<String>,
    pub matched_album: Option<String>,
    pub existing_lyrics_present: bool,
    pub error_message: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LrclibRecord {
    track_name: Option<String>,
    artist_name: Option<String>,
    album_name: Option<String>,
    duration: Option<f64>,
    #[serde(default)]
    instrumental: bool,
    plain_lyrics: Option<String>,
    synced_lyrics: Option<String>,
}

fn clean_opt(s: Option<String>) -> Option<String> {
    s.and_then(|v| {
        let t = v.trim();
        if t.is_empty() {
            None
        } else {
            Some(v)
        }
    })
}

fn record_to_result(
    track_id: i64,
    rec: LrclibRecord,
    existing_lyrics_present: bool,
) -> LyricsLookupResult {
    let synced = clean_opt(rec.synced_lyrics);
    let plain = clean_opt(rec.plain_lyrics);
    let status = if synced.is_some() {
        LyricsMatchStatus::Synced
    } else if plain.is_some() {
        LyricsMatchStatus::Plain
    } else if rec.instrumental {
        LyricsMatchStatus::Instrumental
    } else {
        LyricsMatchStatus::NotFound
    };
    LyricsLookupResult {
        track_id,
        status,
        synced_lyrics: synced,
        plain_lyrics: plain,
        matched_artist: rec.artist_name,
        matched_title: rec.track_name,
        matched_album: rec.album_name,
        existing_lyrics_present,
        error_message: None,
    }
}

fn fetch_json_allow_404(
    agent: &ureq::Agent,
    url: &str,
    user_agent: &str,
) -> std::result::Result<Option<String>, String> {
    let resp = agent
        .get(url)
        .header("User-Agent", user_agent)
        .header("Accept", "application/json")
        .call();

    match resp {
        Ok(mut r) => {
            let status = r.status().as_u16();
            if status == 404 {
                Ok(None)
            } else if (200..=299).contains(&status) {
                r.body_mut()
                    .read_to_string()
                    .map(Some)
                    .map_err(|e| format!("Failed reading LRCLIB response: {e}"))
            } else {
                Err(format!("LRCLIB returned HTTP {status}"))
            }
        }
        Err(ureq::Error::StatusCode(404)) => Ok(None),
        Err(err) => Err(format!("LRCLIB request failed: {err}")),
    }
}

#[allow(clippy::too_many_arguments)]
fn lookup_single_track(
    agent: &ureq::Agent,
    cloud_config: &CloudConfig,
    track_id: i64,
    artist: &str,
    title: &str,
    album: &str,
    duration_secs: u64,
    existing_lyrics_present: bool,
) -> LyricsLookupResult {
    let base = cloud_config.lrclib_base_url.trim_end_matches('/');
    let ua = cloud_config.user_agent.as_str();

    if title.trim().is_empty() || artist.trim().is_empty() {
        return LyricsLookupResult {
            track_id,
            status: LyricsMatchStatus::NotFound,
            synced_lyrics: None,
            plain_lyrics: None,
            matched_artist: None,
            matched_title: None,
            matched_album: None,
            existing_lyrics_present,
            error_message: Some("Track is missing artist or title metadata".to_string()),
        };
    }

    // 1. Exact lookup via /api/get
    let mut get_url = format!(
        "{base}/api/get?track_name={}&artist_name={}",
        url_encode(title),
        url_encode(artist),
    );
    if !album.trim().is_empty() {
        get_url.push_str("&album_name=");
        get_url.push_str(&url_encode(album));
    }
    if duration_secs > 0 {
        get_url.push_str(&format!("&duration={duration_secs}"));
    }

    match fetch_json_allow_404(agent, &get_url, ua) {
        Ok(Some(body)) => {
            if let Ok(rec) = serde_json::from_str::<LrclibRecord>(&body) {
                return record_to_result(track_id, rec, existing_lyrics_present);
            }
        }
        Ok(None) => {}
        Err(msg) => {
            return LyricsLookupResult {
                track_id,
                status: LyricsMatchStatus::Error,
                synced_lyrics: None,
                plain_lyrics: None,
                matched_artist: None,
                matched_title: None,
                matched_album: None,
                existing_lyrics_present,
                error_message: Some(msg),
            };
        }
    }

    // 2. Fallback via /api/search
    let search_url = format!(
        "{base}/api/search?track_name={}&artist_name={}",
        url_encode(title),
        url_encode(artist),
    );
    match fetch_json_allow_404(agent, &search_url, ua) {
        Ok(Some(body)) => {
            let candidates: Vec<LrclibRecord> = serde_json::from_str(&body).unwrap_or_default();
            if let Some(best) = pick_best_candidate(candidates, duration_secs) {
                return record_to_result(track_id, best, existing_lyrics_present);
            }
            LyricsLookupResult {
                track_id,
                status: LyricsMatchStatus::NotFound,
                synced_lyrics: None,
                plain_lyrics: None,
                matched_artist: None,
                matched_title: None,
                matched_album: None,
                existing_lyrics_present,
                error_message: None,
            }
        }
        Ok(None) => LyricsLookupResult {
            track_id,
            status: LyricsMatchStatus::NotFound,
            synced_lyrics: None,
            plain_lyrics: None,
            matched_artist: None,
            matched_title: None,
            matched_album: None,
            existing_lyrics_present,
            error_message: None,
        },
        Err(msg) => LyricsLookupResult {
            track_id,
            status: LyricsMatchStatus::Error,
            synced_lyrics: None,
            plain_lyrics: None,
            matched_artist: None,
            matched_title: None,
            matched_album: None,
            existing_lyrics_present,
            error_message: Some(msg),
        },
    }
}

fn pick_best_candidate(
    mut candidates: Vec<LrclibRecord>,
    target_duration_secs: u64,
) -> Option<LrclibRecord> {
    if candidates.is_empty() {
        return None;
    }
    candidates.sort_by_key(|c| {
        let has_synced = c
            .synced_lyrics
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty());
        let has_plain = c
            .plain_lyrics
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty());
        let quality_rank: u8 = if has_synced {
            0
        } else if has_plain {
            1
        } else if c.instrumental {
            2
        } else {
            3
        };
        let dur_delta = match (target_duration_secs, c.duration) {
            (t, Some(d)) if t > 0 => (d.round() as i64 - t as i64).unsigned_abs(),
            _ => 0,
        };
        (quality_rank, dur_delta)
    });
    candidates.into_iter().next()
}

/// Fetches lyrics from LRCLIB for each requested track ID, checking on-disk
/// embedded lyrics presence on demand.
pub fn fetch_lyrics_for_tracks(
    db: &LibraryDb,
    config: &LibraryConfig,
    cloud_config: &CloudConfig,
    track_ids: &[i64],
) -> Result<Vec<LyricsLookupResult>> {
    let agent = build_agent(cloud_config.timeout_secs);
    let mut results = Vec::with_capacity(track_ids.len());

    for &track_id in track_ids {
        let Some(track) = db.get_track_by_id(track_id)? else {
            results.push(LyricsLookupResult {
                track_id,
                status: LyricsMatchStatus::Error,
                synced_lyrics: None,
                plain_lyrics: None,
                matched_artist: None,
                matched_title: None,
                matched_album: None,
                existing_lyrics_present: false,
                error_message: Some(format!("Track id {track_id} not found in index")),
            });
            continue;
        };

        let existing_lyrics_present = config
            .resolve_rel_path(&track.rel_path)
            .ok()
            .and_then(|abs| read_track_lyrics(&abs).ok().flatten())
            .is_some();

        let artist = track
            .metadata
            .artist
            .as_deref()
            .or(track.metadata.album_artist.as_deref())
            .unwrap_or("");
        let title = track.metadata.title.as_deref().unwrap_or("");
        let album = track.metadata.album.as_deref().unwrap_or("");
        let duration_secs = (track.properties.duration_ms + 500) / 1000;

        results.push(lookup_single_track(
            &agent,
            cloud_config,
            track_id,
            artist,
            title,
            album,
            duration_secs,
            existing_lyrics_present,
        ));
    }

    Ok(results)
}

/// Atomically writes a UTF-8 `.lrc` sidecar file next to `audio_path` (`<stem>.lrc`).
pub fn write_lrc_sidecar(audio_path: &Path, synced_lyrics: &str) -> Result<PathBuf> {
    let parent = audio_path.parent().ok_or_else(|| {
        TagDeckError::PathSafety(format!(
            "Missing parent directory for '{}'",
            audio_path.display()
        ))
    })?;
    let stem = audio_path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| {
            TagDeckError::PathSafety(format!(
                "Invalid filename for '{}'",
                audio_path.display()
            ))
        })?;
    let target = parent.join(format!("{stem}.lrc"));
    let tmp = parent.join(format!(".tagdeck_lrc_tmp_{}", Uuid::new_v4()));
    if let Err(err) = fs::write(&tmp, synced_lyrics.as_bytes()) {
        let _ = fs::remove_file(&tmp);
        return Err(err.into());
    }
    if let Err(err) = fs::rename(&tmp, &target) {
        let _ = fs::remove_file(&tmp);
        return Err(err.into());
    }
    Ok(target)
}
