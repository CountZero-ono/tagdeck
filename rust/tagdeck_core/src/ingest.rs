use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use uuid::Uuid;
use walkdir::WalkDir;

use crate::db::{LibraryDb, UpsertTrackInput};
use crate::error::{Result, TagDeckError};
use crate::path_engine::{normalize_nfc, sanitize_component, LibraryConfig, SanitizeOptions};
use crate::scanner::stat_tuple;
use crate::tagging::{is_supported_audio_extension, read_track};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IngestError {
    pub source_path: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct IngestReport {
    pub playlist_id: Option<i64>,
    pub playlist_name: Option<String>,
    pub staging_rel_dir: Option<String>,
    pub imported_count: usize,
    pub skipped_count: usize,
    pub errors: Vec<IngestError>,
}

struct PendingIngestFile {
    source_abs: PathBuf,
    target_rel_segments: Vec<String>,
    file_size: u64,
    mtime_secs: i64,
}

/// Ensures `source` neither resides inside `library_root` (preventing self-ingest /
/// recursive `.tagdeck_staging` copies) nor is an ancestor containing `library_root`.
pub fn reject_overlapping_root(source: &Path, library_root: &Path) -> Result<()> {
    let src_canon = fs::canonicalize(source).unwrap_or_else(|_| source.to_path_buf());
    let root_canon = fs::canonicalize(library_root).unwrap_or_else(|_| library_root.to_path_buf());

    if src_canon.starts_with(&root_canon) {
        return Err(TagDeckError::PathSafety(format!(
            "Source path '{}' is already inside library root '{}'",
            source.display(),
            library_root.display()
        )));
    }
    if root_canon.starts_with(&src_canon) {
        return Err(TagDeckError::PathSafety(format!(
            "Source path '{}' contains library root '{}'",
            source.display(),
            library_root.display()
        )));
    }
    Ok(())
}

/// Copies dropped or picked external audio files/folders into a unique directory under
/// `<library_root>/.tagdeck_staging/`, indexes them with `in_staging = true`, and creates
/// a staging playlist containing all imported tracks. Preserves source subfolder hierarchy
/// (e.g. `CD 1/`, `CD 2/`) for Box Set disc auto-detection.
pub fn ingest_paths_to_staging(
    db: &mut LibraryDb,
    config: &LibraryConfig,
    source_paths: &[PathBuf],
    playlist_name: Option<&str>,
) -> Result<IngestReport> {
    if source_paths.is_empty() {
        return Err(TagDeckError::InvalidConfig(
            "No source paths provided for staging ingest".to_string(),
        ));
    }

    for src in source_paths {
        if !src.exists() {
            return Err(TagDeckError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("Ingest source does not exist: {}", src.display()),
            )));
        }
        reject_overlapping_root(src, &config.local_library_root)?;
    }

    let dir_count = source_paths.iter().filter(|p| p.is_dir()).count();
    let multi_source_dirs = dir_count > 1 || (dir_count >= 1 && source_paths.len() > 1);
    let mut collected = collect_audio_candidates(source_paths, multi_source_dirs);
    collected.sort_by(|a, b| a.target_rel_segments.cmp(&b.target_rel_segments));

    if collected.is_empty() {
        return Ok(IngestReport::default());
    }

    let resolved_name = resolve_playlist_name(source_paths, playlist_name);
    ingest_collected_batch(db, config, &collected, &resolved_name, 0, false)
}

/// Scans an external staging watch folder, copying only unseen or modified audio files
/// into `<library_root>/.tagdeck_staging/` and recording them in `watch_imported`.
/// Source files in `watch_dir` are never modified or deleted.
pub fn scan_watch_folder_to_staging(
    db: &mut LibraryDb,
    config: &LibraryConfig,
    watch_dir: &Path,
) -> Result<IngestReport> {
    if !watch_dir.is_dir() {
        return Err(TagDeckError::InvalidConfig(format!(
            "Watch folder does not exist or is not a directory: {}",
            watch_dir.display()
        )));
    }
    reject_overlapping_root(watch_dir, &config.local_library_root)?;

    let mut all_candidates = collect_audio_candidates(&[watch_dir.to_path_buf()], false);
    all_candidates.sort_by(|a, b| a.target_rel_segments.cmp(&b.target_rel_segments));

    let mut unseen = Vec::new();
    let mut skipped_count = 0usize;

    for item in all_candidates {
        let abs_str = item.source_abs.to_string_lossy();
        if db.is_watch_file_imported(&abs_str, item.file_size, item.mtime_secs)? {
            skipped_count += 1;
        } else {
            unseen.push(item);
        }
    }

    if unseen.is_empty() {
        return Ok(IngestReport {
            skipped_count,
            ..IngestReport::default()
        });
    }

    let playlist_name = infer_watch_playlist_name(&unseen);
    ingest_collected_batch(db, config, &unseen, &playlist_name, skipped_count, true)
}

fn collect_audio_candidates(
    source_paths: &[PathBuf],
    prefix_with_root_dir: bool,
) -> Vec<PendingIngestFile> {
    let mut collected = Vec::new();
    let opts = SanitizeOptions::default();

    for src in source_paths {
        if src.is_file() {
            let ext_ok = src
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(is_supported_audio_extension);
            if !ext_ok {
                continue;
            }
            if let Ok(meta) = fs::metadata(src) {
                let (file_size, mtime_secs, _) = stat_tuple(&meta);
                if let Some(fname) = src.file_name().and_then(|n| n.to_str()) {
                    collected.push(PendingIngestFile {
                        source_abs: src.to_path_buf(),
                        target_rel_segments: vec![sanitize_audio_filename(fname, &opts)],
                        file_size,
                        mtime_secs,
                    });
                }
            }
        } else if src.is_dir() {
            let root_prefix = if prefix_with_root_dir {
                src.file_name()
                    .and_then(|n| n.to_str())
                    .map(|s| sanitize_component(s, &opts))
            } else {
                None
            };

            let walker = WalkDir::new(src)
                .follow_links(false)
                .into_iter()
                .filter_entry(|entry| {
                    if entry.depth() == 0 {
                        return true;
                    }
                    let name = entry.file_name().to_string_lossy();
                    !name.starts_with('.')
                });

            for entry in walker.flatten() {
                if !entry.file_type().is_file() {
                    continue;
                }
                let path = entry.path();
                let ext_ok = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(is_supported_audio_extension);
                if !ext_ok {
                    continue;
                }
                let meta = match entry.metadata() {
                    Ok(m) => m,
                    Err(_) => continue,
                };
                let (file_size, mtime_secs, _) = stat_tuple(&meta);
                let rel = match path.strip_prefix(src) {
                    Ok(r) => r,
                    Err(_) => continue,
                };

                let mut segs = Vec::new();
                if let Some(ref rp) = root_prefix {
                    segs.push(rp.clone());
                }
                let mut components = rel.components().peekable();
                while let Some(comp) = components.next() {
                    if let Component::Normal(os) = comp {
                        let raw = match os.to_str() {
                            Some(s) => s,
                            None => continue,
                        };
                        if components.peek().is_none() {
                            segs.push(sanitize_audio_filename(raw, &opts));
                        } else {
                            segs.push(sanitize_component(raw, &opts));
                        }
                    }
                }
                if !segs.is_empty() {
                    collected.push(PendingIngestFile {
                        source_abs: path.to_path_buf(),
                        target_rel_segments: segs,
                        file_size,
                        mtime_secs,
                    });
                }
            }
        }
    }

    collected
}

fn sanitize_audio_filename(raw_name: &str, opts: &SanitizeOptions) -> String {
    let p = Path::new(raw_name);
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let stem = p
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Untitled");
    if ext.is_empty() {
        sanitize_component(stem, opts)
    } else {
        let mut ext_opts = opts.clone();
        ext_opts.max_component_bytes = opts.max_component_bytes.saturating_sub(ext.len() + 1).max(16);
        let safe_stem = sanitize_component(stem, &ext_opts);
        format!("{safe_stem}.{ext}")
    }
}

fn resolve_playlist_name(source_paths: &[PathBuf], explicit_name: Option<&str>) -> String {
    if let Some(name) = explicit_name.map(str::trim).filter(|s| !s.is_empty()) {
        return normalize_nfc(name);
    }
    if source_paths.len() == 1 && source_paths[0].is_dir() {
        if let Some(base) = source_paths[0]
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return normalize_nfc(base);
        }
    }
    "Untitled Playlist".to_string()
}

fn infer_watch_playlist_name(items: &[PendingIngestFile]) -> String {
    let top_folders: BTreeSet<&str> = items
        .iter()
        .filter_map(|item| {
            if item.target_rel_segments.len() > 1 {
                Some(item.target_rel_segments[0].as_str())
            } else {
                None
            }
        })
        .collect();
    if top_folders.len() == 1 {
        top_folders.into_iter().next().unwrap().to_string()
    } else {
        "Watch Import".to_string()
    }
}

fn allocate_unique_batch_dir(staging_root: &Path, batch_label: &str) -> Result<PathBuf> {
    fs::create_dir_all(staging_root)?;
    let opts = SanitizeOptions::default();
    let base = sanitize_component(batch_label, &opts);
    let first = staging_root.join(&base);
    if !first.exists() {
        fs::create_dir_all(&first)?;
        return Ok(first);
    }
    for n in 2..=9999 {
        let candidate = staging_root.join(format!("{base} - {n}"));
        if !candidate.exists() {
            fs::create_dir_all(&candidate)?;
            return Ok(candidate);
        }
    }
    let fallback = staging_root.join(format!("{base} - {}", Uuid::new_v4()));
    fs::create_dir_all(&fallback)?;
    Ok(fallback)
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
    let fallback_name = match ext {
        Some(e) if !e.is_empty() => format!("{stem}_{}.{e}", Uuid::new_v4()),
        _ => format!("{stem}_{}", Uuid::new_v4()),
    };
    let cand = parent.join(fallback_name);
    claimed.insert(cand.clone());
    cand
}

fn copy_file_atomic(src: &Path, dst: &Path) -> Result<()> {
    let parent = dst.parent().ok_or_else(|| {
        TagDeckError::PathSafety(format!("Missing parent dir for '{}'", dst.display()))
    })?;
    fs::create_dir_all(parent)?;

    let tmp = parent.join(format!(".tagdeck_copy_tmp_{}", Uuid::new_v4()));
    if let Err(err) = fs::copy(src, &tmp) {
        let _ = fs::remove_file(&tmp);
        return Err(err.into());
    }
    if let Err(err) = fs::rename(&tmp, dst) {
        let _ = fs::remove_file(&tmp);
        return Err(err.into());
    }
    Ok(())
}

fn ingest_collected_batch(
    db: &mut LibraryDb,
    config: &LibraryConfig,
    items: &[PendingIngestFile],
    playlist_name: &str,
    skipped_count: usize,
    mark_watch_imported: bool,
) -> Result<IngestReport> {
    let batch_dir = allocate_unique_batch_dir(&config.staging_root(), playlist_name)?;
    let staging_rel_dir = config.to_rel_path(&batch_dir)?;

    let mut claimed_paths = HashSet::new();
    let mut imported_ids = Vec::with_capacity(items.len());
    let mut watch_records = Vec::with_capacity(items.len());
    let mut errors = Vec::new();

    for item in items {
        let mut desired = batch_dir.clone();
        for seg in &item.target_rel_segments {
            desired.push(seg);
        }
        let dst = unique_dest_path(&desired, &mut claimed_paths);

        let import_res: Result<(i64, u64, i64)> = (|| {
            copy_file_atomic(&item.source_abs, &dst)?;
            let (metadata, properties) = read_track(&dst)?;
            let fs_meta = fs::metadata(&dst)?;
            let (file_size, mtime_secs, mtime_nanos) = stat_tuple(&fs_meta);
            let rel_path = config.to_rel_path(&dst)?;
            let track_id = db.upsert_track(&UpsertTrackInput {
                rel_path,
                file_size,
                mtime_secs,
                mtime_nanos,
                in_staging: true,
                metadata,
                properties,
            })?;
            Ok((track_id, item.file_size, item.mtime_secs))
        })();

        match import_res {
            Ok((track_id, src_size, src_mtime)) => {
                imported_ids.push(track_id);
                if mark_watch_imported {
                    watch_records.push((
                        item.source_abs.to_string_lossy().into_owned(),
                        src_size,
                        src_mtime,
                    ));
                }
            }
            Err(err) => {
                errors.push(IngestError {
                    source_path: item.source_abs.to_string_lossy().into_owned(),
                    message: err.to_string(),
                });
            }
        }
    }

    if imported_ids.is_empty() {
        return Ok(IngestReport {
            playlist_id: None,
            playlist_name: None,
            staging_rel_dir: Some(staging_rel_dir),
            imported_count: 0,
            skipped_count,
            errors,
        });
    }

    if mark_watch_imported && !watch_records.is_empty() {
        db.mark_watch_files_imported(&watch_records)?;
    }

    let playlist_id = db.create_playlist(playlist_name, true)?;
    db.add_tracks_to_playlist(playlist_id, &imported_ids)?;

    Ok(IngestReport {
        playlist_id: Some(playlist_id),
        playlist_name: Some(playlist_name.to_string()),
        staging_rel_dir: Some(staging_rel_dir),
        imported_count: imported_ids.len(),
        skipped_count,
        errors,
    })
}
