use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use uuid::Uuid;

use crate::cloud::{
    discogs, http_get_bytes, http_get_json, url_encode, CloudConfig, CloudProvider,
    CoverArtApplyReport, CoverArtCandidate, CoverArtMode, TrackCoverArt, MAX_COVER_ART_BYTES,
};
use crate::db::LibraryDb;
use crate::error::{Result, TagDeckError};
use crate::path_engine::LibraryConfig;
use crate::scanner::stat_tuple;
use crate::tagging::{
    read_embedded_front_cover, read_track, write_embedded_front_cover, TagWriteOptions,
};

const SIDECAR_CANDIDATES: &[&str] = &[
    "front.jpg",
    "front.jpeg",
    "front.png",
    "front.webp",
    "cover.jpg",
    "cover.jpeg",
    "cover.png",
    "folder.jpg",
];

pub fn fetch_cover_art_candidates(
    cfg: &CloudConfig,
    provider: CloudProvider,
    release_id: &str,
) -> Result<Vec<CoverArtCandidate>> {
    match provider {
        CloudProvider::MusicBrainz | CloudProvider::AcoustId => {
            let base = cfg.cover_art_base_url.trim_end_matches('/');
            let url = format!("{base}/release/{}", url_encode(release_id.trim()));
            let (status, json) =
                http_get_json(cfg, CloudProvider::MusicBrainz.rate_key(), &url, None, true)?;
            if status == 404 {
                return Ok(Vec::new());
            }
            let images = json
                .get("images")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();

            let mut out = Vec::with_capacity(images.len());
            for img in images {
                let Some(image_url) = img.get("image").and_then(|v| v.as_str()) else {
                    continue;
                };
                let is_front = img.get("front").and_then(|v| v.as_bool()).unwrap_or(false);
                let types = img
                    .get("types")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|t| t.as_str().map(ToOwned::to_owned))
                            .collect()
                    })
                    .unwrap_or_default();
                let thumb = img.get("thumbnails").and_then(|t| {
                    t.get("500")
                        .or_else(|| t.get("large"))
                        .or_else(|| t.get("small"))
                        .and_then(|v| v.as_str())
                        .map(ToOwned::to_owned)
                });
                out.push(CoverArtCandidate {
                    provider: CloudProvider::MusicBrainz,
                    image_url: image_url.to_string(),
                    thumbnail_url: thumb,
                    is_front,
                    types,
                    width: None,
                    height: None,
                });
            }
            out.sort_by_key(|a| std::cmp::Reverse(a.is_front));
            Ok(out)
        }
        CloudProvider::Discogs => {
            let detail = discogs::fetch_release_detail(cfg, release_id)?;
            Ok(detail.cover_art_urls)
        }
    }
}

pub fn download_cover_art(cfg: &CloudConfig, image_url: &str) -> Result<(String, Vec<u8>)> {
    let trimmed = image_url.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return Err(TagDeckError::InvalidConfig(format!(
            "Cover art URL must use http:// or https://: '{trimmed}'"
        )));
    }
    let auth_header = if is_trusted_discogs_url(trimmed, &cfg.discogs_base_url) {
        cfg.discogs_token
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|t| format!("Discogs token={t}"))
    } else {
        None
    };
    let extra = auth_header.as_deref().map(|v| ("Authorization", v));
    let (_, bytes) = http_get_bytes(cfg, "cover_art", trimmed, extra, MAX_COVER_ART_BYTES, false)?;
    let mime = detect_image_mime(&bytes).ok_or_else(|| {
        TagDeckError::Network(format!(
            "Downloaded payload from {trimmed} is not a valid JPEG, PNG, or WebP image"
        ))
    })?;
    Ok((mime.to_string(), bytes))
}

pub fn detect_image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() >= 3 && bytes[0..3] == [0xFF, 0xD8, 0xFF] {
        return Some("image/jpeg");
    }
    if bytes.len() >= 8 && bytes[0..8] == [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A] {
        return Some("image/png");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    None
}

pub fn apply_cover_art(
    db: &LibraryDb,
    config: &LibraryConfig,
    track_ids: &[i64],
    mime: &str,
    bytes: &[u8],
    mode: CoverArtMode,
    write_opts: &TagWriteOptions,
) -> Result<CoverArtApplyReport> {
    if track_ids.is_empty() {
        return Err(TagDeckError::InvalidConfig(
            "Select at least one track to apply cover art".to_string(),
        ));
    }
    if detect_image_mime(bytes).is_none() {
        return Err(TagDeckError::InvalidConfig(
            "Cover art bytes are not a supported JPEG, PNG, or WebP image".to_string(),
        ));
    }

    match mode {
        CoverArtMode::SidecarFrontFile => {
            let ext = match mime.to_ascii_lowercase().as_str() {
                "image/png" => "png",
                "image/webp" => "webp",
                _ => "jpg",
            };
            let filename = format!("front.{ext}");
            let mut dirs: HashSet<PathBuf> = HashSet::new();
            let mut output_paths = Vec::new();

            for &tid in track_ids {
                let track = db.get_track_by_id(tid)?.ok_or_else(|| {
                    TagDeckError::Journal(format!("Track id {tid} not found in index"))
                })?;
                let abs_track = config.resolve_rel_path(&track.rel_path)?;
                let parent = abs_track.parent().ok_or_else(|| {
                    TagDeckError::PathSafety(format!(
                        "Track '{}' has no parent directory",
                        track.rel_path
                    ))
                })?;
                if !parent.starts_with(&config.local_library_root) {
                    return Err(TagDeckError::PathSafety(format!(
                        "Directory '{}' escapes library root",
                        parent.display()
                    )));
                }
                if dirs.insert(parent.to_path_buf()) {
                    let target = parent.join(&filename);
                    write_bytes_atomically(&target, bytes)?;
                    output_paths.push(target.to_string_lossy().into_owned());
                }
            }

            Ok(CoverArtApplyReport {
                mode,
                files_written: output_paths.len(),
                tracks_updated: 0,
                in_place_flac_writes: 0,
                output_paths,
            })
        }
        CoverArtMode::EmbedInAudio => {
            let mut seen = HashSet::new();
            let mut tracks_updated = 0usize;
            let mut in_place_flac_writes = 0usize;
            let mut output_paths = Vec::new();

            for &tid in track_ids {
                if !seen.insert(tid) {
                    continue;
                }
                let track = db.get_track_by_id(tid)?.ok_or_else(|| {
                    TagDeckError::Journal(format!("Track id {tid} not found in index"))
                })?;
                let abs_track = config.resolve_rel_path(&track.rel_path)?;
                let outcome = write_embedded_front_cover(&abs_track, mime, bytes, write_opts)?;
                if outcome.in_place {
                    in_place_flac_writes += 1;
                }
                let fs_meta = fs::metadata(&abs_track)?;
                let (file_size, mtime_secs, mtime_nanos) = stat_tuple(&fs_meta);
                let new_count = read_track(&abs_track)
                    .map(|(meta, _)| meta.artwork_count.max(1))
                    .unwrap_or_else(|_| track.metadata.artwork_count.max(1));
                db.update_track_artwork_and_stat(
                    tid,
                    true,
                    new_count,
                    file_size,
                    mtime_secs,
                    mtime_nanos,
                )?;
                tracks_updated += 1;
                output_paths.push(track.rel_path);
            }

            Ok(CoverArtApplyReport {
                mode,
                files_written: tracks_updated,
                tracks_updated,
                in_place_flac_writes,
                output_paths,
            })
        }
    }
}

pub fn read_track_cover_art(
    db: &LibraryDb,
    config: &LibraryConfig,
    track_id: i64,
) -> Result<Option<TrackCoverArt>> {
    let track = match db.get_track_by_id(track_id)? {
        Some(t) => t,
        None => return Ok(None),
    };
    let abs_track = config.resolve_rel_path(&track.rel_path)?;
    if !abs_track.exists() {
        return Ok(None);
    }

    if let Ok(Some((mime, bytes))) = read_embedded_front_cover(&abs_track) {
        return Ok(Some(TrackCoverArt {
            mime,
            bytes,
            source: "embedded".to_string(),
        }));
    }

    if let Some(parent) = abs_track.parent() {
        for cand in SIDECAR_CANDIDATES {
            let sidecar = parent.join(cand);
            if sidecar.is_file() {
                if let Ok(bytes) = fs::read(&sidecar) {
                    if let Some(mime) = detect_image_mime(&bytes) {
                        return Ok(Some(TrackCoverArt {
                            mime: mime.to_string(),
                            bytes,
                            source: cand.to_string(),
                        }));
                    }
                }
            }
        }
    }

    Ok(None)
}

fn write_bytes_atomically(target: &Path, bytes: &[u8]) -> Result<()> {
    let parent = target.parent().ok_or_else(|| {
        TagDeckError::PathSafety(format!("Target '{}' has no parent dir", target.display()))
    })?;
    fs::create_dir_all(parent)?;
    let tmp = parent.join(format!(".tagdeck_art_tmp_{}", Uuid::new_v4()));
    let write_res: Result<()> = (|| {
        let mut f = OpenOptions::new().create_new(true).write(true).open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    if let Err(err) = fs::rename(&tmp, target) {
        let _ = fs::remove_file(&tmp);
        return Err(err.into());
    }
    Ok(())
}

pub fn is_trusted_discogs_url(url: &str, discogs_base_url: &str) -> bool {
    let base = discogs_base_url.trim().trim_end_matches('/');
    if !base.is_empty()
        && (url == base
            || url
                .strip_prefix(base)
                .is_some_and(|rest| rest.starts_with('/') || rest.starts_with('?')))
    {
        return true;
    }

    let Some(after_scheme) = url.strip_prefix("https://") else {
        return false;
    };
    let authority = after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = host_port.split(':').next().unwrap_or(host_port);
    host.eq_ignore_ascii_case("discogs.com")
        || host
            .to_ascii_lowercase()
            .ends_with(".discogs.com")
}
