use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::cue::{CueFileEntry, CueSheet};
use crate::error::{Result, TagDeckError};
use crate::model::{parse_year_prefix, FieldPatch, TagPatch};
use crate::path_engine::{sanitize_component, SanitizeOptions};
use crate::tagging::{write_track_patch, TagWriteOptions};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FfmpegStatus {
    pub available: bool,
    pub resolved_path: Option<String>,
    pub version: Option<String>,
    pub message: String,
}

/// Discovers `ffmpeg` on PATH or common OS installation paths, or validates a custom executable path.
pub fn detect_ffmpeg(custom_path: Option<&str>) -> FfmpegStatus {
    if let Some(custom) = custom_path.map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(output) = Command::new(custom).arg("-version").output() {
            if output.status.success() {
                return FfmpegStatus {
                    available: true,
                    resolved_path: Some(custom.to_string()),
                    version: first_line(&output.stdout),
                    message: "ffmpeg ready".to_string(),
                };
            }
        }
        return FfmpegStatus {
            available: false,
            resolved_path: None,
            version: None,
            message: format!("Configured ffmpeg path not executable: {custom}"),
        };
    }

    let bin_name = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
    let mut candidates = vec![PathBuf::from(bin_name)];

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join(bin_name));
        }
    }

    #[cfg(not(windows))]
    {
        candidates.push(PathBuf::from("/usr/bin/ffmpeg"));
        candidates.push(PathBuf::from("/usr/local/bin/ffmpeg"));
        candidates.push(PathBuf::from("/opt/homebrew/bin/ffmpeg"));
    }

    #[cfg(windows)]
    {
        candidates.push(PathBuf::from(r"C:\ffmpeg\bin\ffmpeg.exe"));
    }

    for cand in candidates {
        if let Ok(output) = Command::new(&cand).arg("-version").output() {
            if output.status.success() {
                return FfmpegStatus {
                    available: true,
                    resolved_path: Some(cand.to_string_lossy().into_owned()),
                    version: first_line(&output.stdout),
                    message: "ffmpeg ready".to_string(),
                };
            }
        }
    }

    FfmpegStatus {
        available: false,
        resolved_path: None,
        version: None,
        message: "ffmpeg not found. Install ffmpeg or set ffmpeg path in Integrations & Server Settings.".to_string(),
    }
}

/// Losslessly splits one `CueFileEntry` into tagged FLAC tracks inside `target_dir`, leaving `source_image` untouched.
pub fn split_cue_entry_to_dir(
    sheet: &CueSheet,
    entry: &CueFileEntry,
    source_image: &Path,
    target_dir: &Path,
    ffmpeg_bin: &str,
) -> Result<Vec<PathBuf>> {
    if !source_image.is_file() {
        return Err(TagDeckError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("CUE companion audio file not found: {}", source_image.display()),
        )));
    }
    if entry.tracks.is_empty() {
        return Err(TagDeckError::InvalidConfig(
            "CUE FILE entry has no audio tracks to split".to_string(),
        ));
    }

    fs::create_dir_all(target_dir)?;

    let total_tracks = sheet.total_audio_tracks().max(entry.tracks.len() as u32);
    let stem_opts = SanitizeOptions {
        max_component_bytes: 180,
        ..SanitizeOptions::default()
    };

    let mut claimed = HashSet::new();
    let mut created_outputs = Vec::with_capacity(entry.tracks.len());

    for (idx, track) in entry.tracks.iter().enumerate() {
        let start = track.start_timestamp().ok_or_else(|| {
            TagDeckError::InvalidConfig(format!(
                "Track {:02} missing INDEX 01 timestamp",
                track.number
            ))
        })?;
        let end = entry
            .tracks
            .get(idx + 1)
            .and_then(|next| next.start_timestamp());

        if let Some(end_ts) = end {
            if end_ts.to_seconds_f64() <= start.to_seconds_f64() {
                cleanup_created(&created_outputs);
                return Err(TagDeckError::InvalidConfig(format!(
                    "Track {:02} end timestamp ({}) is not after start ({})",
                    track.number,
                    end_ts.to_ffmpeg_time(),
                    start.to_ffmpeg_time()
                )));
            }
        }

        let raw_title = track
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| format!("Track {:02}", track.number));
        let safe_title = sanitize_component(&raw_title, &stem_opts);
        let desired = target_dir.join(format!("{:02} - {safe_title}.flac", track.number));
        let final_path = unique_dest_path(&desired, &mut claimed);
        let tmp_path = target_dir.join(format!(".tagdeck_cue_tmp_{}.flac", Uuid::new_v4()));

        let track_res: Result<()> = (|| {
            let mut cmd = Command::new(ffmpeg_bin);
            cmd.args(["-nostdin", "-hide_banner", "-loglevel", "error", "-i"])
                .arg(source_image)
                .args(["-ss", &start.to_ffmpeg_time()]);
            if let Some(end_ts) = end {
                cmd.args(["-to", &end_ts.to_ffmpeg_time()]);
            }
            cmd.args([
                "-map",
                "0:a:0",
                "-map_metadata",
                "-1",
                "-c:a",
                "flac",
                "-compression_level",
                "5",
                "-f",
                "flac",
                "-y",
            ])
            .arg(&tmp_path);

            let output = cmd.output().map_err(|e| {
                TagDeckError::ExternalTool(format!("Failed to execute ffmpeg ({ffmpeg_bin}): {e}"))
            })?;
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                return Err(TagDeckError::ExternalTool(format!(
                    "ffmpeg failed splitting track {:02} from '{}': {}",
                    track.number,
                    source_image.display(),
                    if stderr.is_empty() {
                        format!("exit code {:?}", output.status.code())
                    } else {
                        stderr
                    }
                )));
            }

            let patch = build_cue_track_patch(sheet, track, &raw_title, total_tracks);
            write_track_patch(&tmp_path, &patch, &TagWriteOptions::default())?;
            fs::rename(&tmp_path, &final_path)?;
            Ok(())
        })();

        if let Err(err) = track_res {
            let _ = fs::remove_file(&tmp_path);
            cleanup_created(&created_outputs);
            return Err(err);
        }

        created_outputs.push(final_path);
    }

    Ok(created_outputs)
}

/// Carries over a front cover image (`front`/`cover`/`folder` `.jpg`/`.jpeg`/`.png`) as `front.jpg` or `front.png`.
pub fn carry_over_cover_art(source_dir: &Path, target_dir: &Path) -> Result<Option<PathBuf>> {
    if !source_dir.is_dir() {
        return Ok(None);
    }
    fs::create_dir_all(target_dir)?;

    if target_dir.join("front.jpg").is_file() || target_dir.join("front.png").is_file() {
        return Ok(None);
    }

    let mut best: Option<(usize, PathBuf, &'static str)> = None;
    for entry in fs::read_dir(source_dir)?.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
            continue;
        };

        let stem_prio = if stem.eq_ignore_ascii_case("front") {
            0
        } else if stem.eq_ignore_ascii_case("cover") {
            1
        } else if stem.eq_ignore_ascii_case("folder") {
            2
        } else {
            continue;
        };

        let target_name = if ext.eq_ignore_ascii_case("png") {
            "front.png"
        } else if ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("jpeg") {
            "front.jpg"
        } else {
            continue;
        };

        let replace = match &best {
            None => true,
            Some((best_prio, best_path, _)) => {
                stem_prio < *best_prio || (stem_prio == *best_prio && path < *best_path)
            }
        };
        if replace {
            best = Some((stem_prio, path, target_name));
        }
    }

    let Some((_, src_img, target_name)) = best else {
        return Ok(None);
    };

    let dest = target_dir.join(target_name);
    let tmp = target_dir.join(format!(".tagdeck_cover_tmp_{}", Uuid::new_v4()));
    if let Err(err) = fs::copy(&src_img, &tmp) {
        let _ = fs::remove_file(&tmp);
        return Err(err.into());
    }
    if let Err(err) = fs::rename(&tmp, &dest) {
        let _ = fs::remove_file(&tmp);
        return Err(err.into());
    }

    Ok(Some(dest))
}

fn build_cue_track_patch(
    sheet: &CueSheet,
    track: &crate::cue::CueTrack,
    resolved_title: &str,
    total_tracks: u32,
) -> TagPatch {
    let mut patch = TagPatch {
        title: FieldPatch::Set(resolved_title.to_string()),
        track_number: FieldPatch::Set(track.number),
        total_tracks: FieldPatch::Set(total_tracks),
        ..TagPatch::default()
    };

    if let Some(artist) = track
        .performer
        .as_deref()
        .or(sheet.performer.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        patch.artist = FieldPatch::Set(artist.to_string());
    }
    if let Some(album_artist) = sheet
        .performer
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        patch.album_artist = FieldPatch::Set(album_artist.to_string());
    }
    if let Some(album) = sheet
        .title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        patch.album = FieldPatch::Set(album.to_string());
    }
    if let Some(genre) = sheet
        .genre
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        patch.genre = FieldPatch::Set(genre.to_string());
    }
    if let Some(date) = sheet
        .date
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        patch.date = FieldPatch::Set(date.to_string());
        if let Some(year) = parse_year_prefix(date) {
            patch.year = FieldPatch::Set(year);
        }
    }
    if let Some(catalog) = sheet
        .catalog
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        patch.catalog_number = FieldPatch::Set(catalog.to_string());
    }
    if let Some(comment) = sheet
        .comment
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        patch.comment = FieldPatch::Set(comment.to_string());
    }
    if let Some(isrc) = track
        .isrc
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        patch
            .extra_set
            .insert("ISRC".to_string(), vec![isrc.to_string()]);
    }
    if let Some(disc_id) = sheet
        .disc_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        patch
            .extra_set
            .insert("DISCID".to_string(), vec![disc_id.to_string()]);
    }

    patch
}

fn first_line(bytes: &[u8]) -> Option<String> {
    String::from_utf8_lossy(bytes)
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(ToOwned::to_owned)
}

fn cleanup_created(paths: &[PathBuf]) {
    for p in paths {
        let _ = fs::remove_file(p);
    }
}

fn unique_dest_path(desired: &Path, claimed: &mut HashSet<PathBuf>) -> PathBuf {
    if !desired.exists() && !claimed.contains(desired) {
        claimed.insert(desired.to_path_buf());
        return desired.to_path_buf();
    }
    let parent = desired.parent().unwrap_or_else(|| Path::new("."));
    let stem = desired
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("track");
    let ext = desired.extension().and_then(|e| e.to_str());
    for idx in 2..=9999 {
        let filename = match ext {
            Some(e) if !e.is_empty() => format!("{stem} ({idx}).{e}"),
            _ => format!("{stem} ({idx})"),
        };
        let cand = parent.join(filename);
        if !cand.exists() && !claimed.contains(&cand) {
            claimed.insert(cand.clone());
            return cand;
        }
    }
    let fallback = parent.join(format!("{stem}_{}.flac", Uuid::new_v4()));
    claimed.insert(fallback.clone());
    fallback
}
