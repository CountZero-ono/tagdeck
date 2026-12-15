use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use uuid::Uuid;
use walkdir::WalkDir;

use crate::cue::{parse_cue_file, resolve_cue_audio_file, CueSheet};
use crate::cue_split::{carry_over_cover_art, detect_ffmpeg, split_cue_entry_to_dir};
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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IngestOptions {
    pub ffmpeg_path: Option<String>,
    pub move_sources: bool,
    pub skip_source_paths: HashSet<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IngestDuplicateMatch {
    pub source_path: String,
    pub display_label: String,
    pub matched_library_track_id: i64,
    pub matched_library_rel_path: String,
    pub match_reason: String,
    pub incoming_spec: String,
    pub existing_spec: String,
    pub is_quality_upgrade: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct IngestPrecheckReport {
    pub total_candidates: usize,
    pub new_candidates: usize,
    pub duplicate_matches: Vec<IngestDuplicateMatch>,
    pub matching_folders: Vec<String>,
}

struct PendingIngestFile {
    source_abs: PathBuf,
    target_rel_segments: Vec<String>,
    file_size: u64,
    mtime_secs: i64,
}

struct PendingCueJob {
    cue_path: PathBuf,
    cue_size: u64,
    cue_mtime: i64,
    image_path: PathBuf,
    image_size: u64,
    image_mtime: i64,
    sheet: CueSheet,
    entry_idx: usize,
    target_dir_segments: Vec<String>,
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

fn is_lossless_format(fmt: &str) -> bool {
    matches!(
        fmt.trim().to_ascii_uppercase().as_str(),
        "FLAC" | "ALAC" | "WAV" | "AIFF"
    )
}

fn format_audio_spec(
    format: &str,
    bit_depth: Option<u8>,
    sample_rate_hz: Option<u32>,
    bitrate_kbps: Option<u32>,
) -> String {
    let mut parts = vec![format.to_string()];
    if is_lossless_format(format) {
        match (bit_depth, sample_rate_hz) {
            (Some(b), Some(sr)) => {
                let khz = (sr as f64) / 1000.0;
                let khz_str = if (khz.fract()).abs() < 0.05 {
                    format!("{:.0}kHz", khz)
                } else {
                    format!("{:.1}kHz", khz)
                };
                parts.push(format!("{b}-bit/{khz_str}"));
            }
            (None, Some(sr)) => parts.push(format!("{:.1}kHz", (sr as f64) / 1000.0)),
            _ => {}
        }
    } else if let Some(kbps) = bitrate_kbps {
        parts.push(format!("{kbps} kbps"));
    }
    parts.join(" • ")
}

#[allow(clippy::too_many_arguments)]
fn compute_is_quality_upgrade(
    inc_fmt: &str,
    inc_bits: Option<u8>,
    inc_sr: Option<u32>,
    inc_kbps: Option<u32>,
    ex_fmt: &str,
    ex_bits: Option<u8>,
    ex_sr: Option<u32>,
    ex_kbps: Option<u32>,
) -> bool {
    let inc_lossless = is_lossless_format(inc_fmt);
    let ex_lossless = is_lossless_format(ex_fmt);
    if inc_lossless && !ex_lossless {
        return true;
    }
    if !inc_lossless && ex_lossless {
        return false;
    }
    if inc_lossless && ex_lossless {
        let ib = inc_bits.unwrap_or(16);
        let eb = ex_bits.unwrap_or(16);
        let isr = inc_sr.unwrap_or(44100);
        let esr = ex_sr.unwrap_or(44100);
        return (ib > eb && isr >= esr) || (isr > esr && ib >= eb);
    }
    match (inc_kbps, ex_kbps) {
        (Some(i), Some(e)) => i > e + 32,
        _ => false,
    }
}

fn norm_key(s: Option<&str>) -> String {
    s.unwrap_or("")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn build_skip_set(paths: &HashSet<PathBuf>) -> HashSet<PathBuf> {
    let mut out = HashSet::with_capacity(paths.len() * 2);
    for p in paths {
        out.insert(p.clone());
        if let Ok(c) = fs::canonicalize(p) {
            out.insert(c);
        }
    }
    out
}

fn is_skipped_path(path: &Path, skip_set: &HashSet<PathBuf>) -> bool {
    if skip_set.is_empty() {
        return false;
    }
    if skip_set.contains(path) {
        return true;
    }
    fs::canonicalize(path)
        .map(|c| skip_set.contains(&c))
        .unwrap_or(false)
}

/// Inspects candidate files/folders before copying or moving into `.tagdeck_staging/`,
/// detecting album folders and audio tracks that already exist in the active library.
pub fn inspect_ingest_candidates(
    db: &LibraryDb,
    config: &LibraryConfig,
    source_paths: &[PathBuf],
    _options: &IngestOptions,
) -> Result<IngestPrecheckReport> {
    if source_paths.is_empty() {
        return Ok(IngestPrecheckReport::default());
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
    let (cue_jobs, handled_by_cue, _pre_errors) = collect_cue_jobs(source_paths, multi_source_dirs);
    let mut collected = collect_audio_candidates(source_paths, multi_source_dirs, &handled_by_cue);
    collected.sort_by(|a, b| a.target_rel_segments.cmp(&b.target_rel_segments));

    let total_candidates = collected.len() + cue_jobs.len();
    if total_candidates == 0 {
        return Ok(IngestPrecheckReport::default());
    }

    let active_entries = db.list_active_library_match_entries()?;
    // Map normalized leaf folder -> example library folder path
    let mut lib_folders: HashMap<String, String> = HashMap::new();
    // Map (artist, album, title) -> Vec<usize> (indices into active_entries)
    let mut lib_by_meta: HashMap<(String, String, String), Vec<usize>> = HashMap::new();
    // Map (leaf_folder_lower, filename_lower) -> usize (index into active_entries)
    let mut lib_by_folder_file: HashMap<(String, String), usize> = HashMap::new();

    for (idx, entry) in active_entries.iter().enumerate() {
        let p = Path::new(&entry.rel_path);
        if let Some(parent) = p.parent() {
            let parent_str = parent.to_string_lossy().to_string();
            if let Some(leaf) = parent.file_name().and_then(|n| n.to_str()) {
                let leaf_low = norm_key(Some(leaf));
                if !leaf_low.is_empty() {
                    lib_folders.entry(leaf_low.clone()).or_insert_with(|| parent_str.clone());
                    if let Some(fname) = p.file_name().and_then(|n| n.to_str()) {
                        lib_by_folder_file
                            .entry((leaf_low, fname.to_lowercase()))
                            .or_insert(idx);
                    }
                }
            }
        }
        let artist = norm_key(entry.artist.as_deref().or(entry.album_artist.as_deref()));
        let album = norm_key(entry.album.as_deref());
        let title = norm_key(entry.title.as_deref());
        if !title.is_empty() && (!artist.is_empty() || !album.is_empty()) {
            lib_by_meta
                .entry((artist, album, title))
                .or_default()
                .push(idx);
        }
    }

    let mut matching_folders_set: BTreeSet<String> = BTreeSet::new();
    for src in source_paths {
        if src.is_dir() {
            if let Some(leaf) = src.file_name().and_then(|n| n.to_str()) {
                let low = norm_key(Some(leaf));
                if let Some(existing_dir) = lib_folders.get(&low) {
                    matching_folders_set.insert(existing_dir.clone());
                }
            }
        }
    }

    let mut duplicate_matches = Vec::new();
    for item in &collected {
        let mut matched: Option<(usize, String)> = None;
        let read_res = read_track(&item.source_abs).ok();
        if let Some((ref meta, ref props)) = read_res {
            let artist = norm_key(meta.artist.as_deref().or(meta.album_artist.as_deref()));
            let album = norm_key(meta.album.as_deref());
            let title = norm_key(meta.title.as_deref());
            if !title.is_empty() && (!artist.is_empty() || !album.is_empty()) {
                if let Some(candidates) = lib_by_meta.get(&(artist, album, title)) {
                    for &entry_idx in candidates {
                        let ex = &active_entries[entry_idx];
                        let diff = props.duration_ms.abs_diff(ex.duration_ms);
                        if diff <= 2_500 || props.duration_ms == 0 || ex.duration_ms == 0 {
                            matched = Some((
                                entry_idx,
                                "Same artist, album, title & duration".to_string(),
                            ));
                            break;
                        }
                    }
                }
            }
        }
        if matched.is_none() {
            if let (Some(parent), Some(fname)) = (
                item.source_abs
                    .parent()
                    .and_then(|p| p.file_name())
                    .and_then(|n| n.to_str()),
                item.source_abs.file_name().and_then(|n| n.to_str()),
            ) {
                let key = (norm_key(Some(parent)), fname.to_lowercase());
                if let Some(&entry_idx) = lib_by_folder_file.get(&key) {
                    matched = Some((entry_idx, "Same folder & filename".to_string()));
                }
            }
        }

        if let Some((entry_idx, reason)) = matched {
            let ex = &active_entries[entry_idx];
            let (inc_spec, is_upgrade) = if let Some((_, ref props)) = read_res {
                let fmt = props.format.as_str();
                (
                    format_audio_spec(fmt, props.bit_depth, props.sample_rate_hz, props.bitrate_kbps),
                    compute_is_quality_upgrade(
                        fmt,
                        props.bit_depth,
                        props.sample_rate_hz,
                        props.bitrate_kbps,
                        &ex.format,
                        ex.bit_depth,
                        ex.sample_rate_hz,
                        ex.bitrate_kbps,
                    ),
                )
            } else {
                let ext = item
                    .source_abs
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("Audio")
                    .to_ascii_uppercase();
                (ext.clone(), is_lossless_format(&ext) && !is_lossless_format(&ex.format))
            };
            let ex_spec = format_audio_spec(
                &ex.format,
                ex.bit_depth,
                ex.sample_rate_hz,
                ex.bitrate_kbps,
            );
            let display_label = item.target_rel_segments.join("/");
            duplicate_matches.push(IngestDuplicateMatch {
                source_path: item.source_abs.to_string_lossy().into_owned(),
                display_label,
                matched_library_track_id: ex.id,
                matched_library_rel_path: ex.rel_path.clone(),
                match_reason: reason,
                incoming_spec: inc_spec,
                existing_spec: ex_spec,
                is_quality_upgrade: is_upgrade,
            });
        }
    }

    for job in &cue_jobs {
        let entry = &job.sheet.files[job.entry_idx];
        let album = norm_key(job.sheet.title.as_deref());
        let album_artist = norm_key(job.sheet.performer.as_deref());
        let mut matched_idx: Option<usize> = None;
        for tr in &entry.tracks {
            let artist = norm_key(tr.performer.as_deref()).if_empty_or(&album_artist);
            let title = norm_key(tr.title.as_deref());
            if !title.is_empty() && (!artist.is_empty() || !album.is_empty()) {
                if let Some(cands) = lib_by_meta.get(&(artist, album.clone(), title)) {
                    if let Some(&idx) = cands.first() {
                        matched_idx = Some(idx);
                        break;
                    }
                }
            }
        }
        if let Some(idx) = matched_idx {
            let ex = &active_entries[idx];
            let label = job
                .cue_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("CUE album")
                .to_string();
            let ex_spec = format_audio_spec(
                &ex.format,
                ex.bit_depth,
                ex.sample_rate_hz,
                ex.bitrate_kbps,
            );
            duplicate_matches.push(IngestDuplicateMatch {
                source_path: job.cue_path.to_string_lossy().into_owned(),
                display_label: label,
                matched_library_track_id: ex.id,
                matched_library_rel_path: ex.rel_path.clone(),
                match_reason: "CUE album tracks already in library".to_string(),
                incoming_spec: "FLAC (CUE split)".to_string(),
                existing_spec: ex_spec,
                is_quality_upgrade: !is_lossless_format(&ex.format),
            });
        }
    }

    let dup_count = duplicate_matches.len();
    Ok(IngestPrecheckReport {
        total_candidates,
        new_candidates: total_candidates.saturating_sub(dup_count),
        duplicate_matches,
        matching_folders: matching_folders_set.into_iter().collect(),
    })
}

trait StrEmptyExt {
    fn if_empty_or(self, fallback: &str) -> String;
}

impl StrEmptyExt for String {
    fn if_empty_or(self, fallback: &str) -> String {
        if self.is_empty() {
            fallback.to_string()
        } else {
            self
        }
    }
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
    ingest_paths_to_staging_with_options(
        db,
        config,
        source_paths,
        playlist_name,
        &IngestOptions::default(),
    )
}

pub fn ingest_paths_to_staging_with_options(
    db: &mut LibraryDb,
    config: &LibraryConfig,
    source_paths: &[PathBuf],
    playlist_name: Option<&str>,
    options: &IngestOptions,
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

    let (mut cue_jobs, handled_by_cue, mut pre_errors) =
        collect_cue_jobs(source_paths, multi_source_dirs);

    let mut collected = collect_audio_candidates(source_paths, multi_source_dirs, &handled_by_cue);
    collected.sort_by(|a, b| a.target_rel_segments.cmp(&b.target_rel_segments));

    let skip_set = build_skip_set(&options.skip_source_paths);
    let mut skipped_count = 0usize;
    if !skip_set.is_empty() {
        let before_files = collected.len();
        collected.retain(|item| !is_skipped_path(&item.source_abs, &skip_set));
        skipped_count += before_files.saturating_sub(collected.len());

        let before_cues = cue_jobs.len();
        cue_jobs.retain(|job| {
            !is_skipped_path(&job.cue_path, &skip_set)
                && !is_skipped_path(&job.image_path, &skip_set)
        });
        skipped_count += before_cues.saturating_sub(cue_jobs.len());
    }

    let ffmpeg_bin = if !cue_jobs.is_empty() {
        let ff = detect_ffmpeg(options.ffmpeg_path.as_deref());
        if let (true, Some(bin)) = (ff.available, ff.resolved_path) {
            Some(bin)
        } else if collected.is_empty() {
            return Err(TagDeckError::ExternalTool(ff.message));
        } else {
            for job in &cue_jobs {
                pre_errors.push(IngestError {
                    source_path: job.cue_path.to_string_lossy().into_owned(),
                    message: ff.message.clone(),
                });
            }
            cue_jobs.clear();
            None
        }
    } else {
        None
    };

    if collected.is_empty() && cue_jobs.is_empty() {
        return Ok(IngestReport {
            skipped_count,
            errors: pre_errors,
            ..IngestReport::default()
        });
    }

    let resolved_name = resolve_playlist_name(source_paths, playlist_name, &cue_jobs);
    let report = ingest_collected_batch(
        db,
        config,
        &collected,
        &cue_jobs,
        ffmpeg_bin.as_deref(),
        &resolved_name,
        skipped_count,
        false,
        options.move_sources,
        pre_errors,
    )?;

    if options.move_sources && report.imported_count > 0 {
        prune_empty_source_dirs(source_paths);
    }

    Ok(report)
}

/// Scans an external staging watch folder, copying only unseen or modified audio files
/// into `<library_root>/.tagdeck_staging/` and recording them in `watch_imported`.
/// Source files in `watch_dir` are never modified or deleted.
pub fn scan_watch_folder_to_staging(
    db: &mut LibraryDb,
    config: &LibraryConfig,
    watch_dir: &Path,
) -> Result<IngestReport> {
    scan_watch_folder_to_staging_with_options(db, config, watch_dir, &IngestOptions::default())
}

pub fn scan_watch_folder_to_staging_with_options(
    db: &mut LibraryDb,
    config: &LibraryConfig,
    watch_dir: &Path,
    options: &IngestOptions,
) -> Result<IngestReport> {
    if !watch_dir.is_dir() {
        return Err(TagDeckError::InvalidConfig(format!(
            "Watch folder does not exist or is not a directory: {}",
            watch_dir.display()
        )));
    }
    reject_overlapping_root(watch_dir, &config.local_library_root)?;

    let src_slice = [watch_dir.to_path_buf()];
    let (cue_jobs, handled_by_cue, mut pre_errors) = collect_cue_jobs(&src_slice, false);

    let mut all_candidates = collect_audio_candidates(&src_slice, false, &handled_by_cue);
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

    let mut unseen_cue_jobs = Vec::new();
    for job in cue_jobs {
        let cue_str = job.cue_path.to_string_lossy();
        let img_str = job.image_path.to_string_lossy();
        let cue_seen = db.is_watch_file_imported(&cue_str, job.cue_size, job.cue_mtime)?;
        let img_seen = db.is_watch_file_imported(&img_str, job.image_size, job.image_mtime)?;
        if cue_seen && img_seen {
            skipped_count += 1;
        } else {
            unseen_cue_jobs.push(job);
        }
    }

    let ffmpeg_bin = if !unseen_cue_jobs.is_empty() {
        let ff = detect_ffmpeg(options.ffmpeg_path.as_deref());
        if let (true, Some(bin)) = (ff.available, ff.resolved_path) {
            Some(bin)
        } else if unseen.is_empty() {
            return Err(TagDeckError::ExternalTool(ff.message));
        } else {
            for job in &unseen_cue_jobs {
                pre_errors.push(IngestError {
                    source_path: job.cue_path.to_string_lossy().into_owned(),
                    message: ff.message.clone(),
                });
            }
            unseen_cue_jobs.clear();
            None
        }
    } else {
        None
    };

    if unseen.is_empty() && unseen_cue_jobs.is_empty() {
        return Ok(IngestReport {
            skipped_count,
            errors: pre_errors,
            ..IngestReport::default()
        });
    }

    let playlist_name = infer_watch_playlist_name(&unseen, &unseen_cue_jobs);
    ingest_collected_batch(
        db,
        config,
        &unseen,
        &unseen_cue_jobs,
        ffmpeg_bin.as_deref(),
        &playlist_name,
        skipped_count,
        true,
        false,
        pre_errors,
    )
}

fn collect_cue_jobs(
    source_paths: &[PathBuf],
    prefix_with_root_dir: bool,
) -> (Vec<PendingCueJob>, HashSet<PathBuf>, Vec<IngestError>) {
    let mut jobs = Vec::new();
    let mut handled_by_cue = HashSet::new();
    let mut errors = Vec::new();
    let mut seen_cues = HashSet::new();
    let opts = SanitizeOptions::default();

    let mut discovered_cues: Vec<(PathBuf, Vec<String>)> = Vec::new();

    for src in source_paths {
        if src.is_file() {
            let is_cue = src
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("cue"));
            if is_cue {
                let canon = fs::canonicalize(src).unwrap_or_else(|_| src.to_path_buf());
                if seen_cues.insert(canon) {
                    discovered_cues.push((src.to_path_buf(), Vec::new()));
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
                let is_cue = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("cue"));
                if !is_cue {
                    continue;
                }
                let canon = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
                if !seen_cues.insert(canon) {
                    continue;
                }

                let mut segs = Vec::new();
                if let Some(ref rp) = root_prefix {
                    segs.push(rp.clone());
                }
                if let Ok(rel) = path.strip_prefix(src) {
                    if let Some(rel_parent) = rel.parent() {
                        for comp in rel_parent.components() {
                            if let Component::Normal(os) = comp {
                                if let Some(raw) = os.to_str() {
                                    segs.push(sanitize_component(raw, &opts));
                                }
                            }
                        }
                    }
                }
                discovered_cues.push((path.to_path_buf(), segs));
            }
        }
    }

    discovered_cues.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));

    for (cue_path, target_dir_segments) in discovered_cues {
        let Ok(cue_meta) = fs::metadata(&cue_path) else {
            continue;
        };
        let (cue_size, cue_mtime, _) = stat_tuple(&cue_meta);

        let sheet = match parse_cue_file(&cue_path) {
            Ok(s) => s,
            Err(err) => {
                errors.push(IngestError {
                    source_path: cue_path.to_string_lossy().into_owned(),
                    message: err.to_string(),
                });
                continue;
            }
        };

        let total_entries = sheet.files.len();
        for (entry_idx, entry) in sheet.files.iter().enumerate() {
            let Some(image_path) =
                resolve_cue_audio_file(&cue_path, &entry.filename, total_entries)
            else {
                errors.push(IngestError {
                    source_path: cue_path.to_string_lossy().into_owned(),
                    message: format!(
                        "CUE companion audio file not found for '{}'",
                        entry.filename
                    ),
                });
                continue;
            };

            let natively_supported = image_path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(is_supported_audio_extension);
            let needs_split = entry.tracks.len() >= 2 || !natively_supported;
            if !needs_split {
                continue;
            }

            let Ok(img_meta) = fs::metadata(&image_path) else {
                continue;
            };
            let (image_size, image_mtime, _) = stat_tuple(&img_meta);
            let img_canon =
                fs::canonicalize(&image_path).unwrap_or_else(|_| image_path.clone());
            handled_by_cue.insert(img_canon);

            jobs.push(PendingCueJob {
                cue_path: cue_path.clone(),
                cue_size,
                cue_mtime,
                image_path,
                image_size,
                image_mtime,
                sheet: sheet.clone(),
                entry_idx,
                target_dir_segments: target_dir_segments.clone(),
            });
        }
    }

    (jobs, handled_by_cue, errors)
}

fn collect_audio_candidates(
    source_paths: &[PathBuf],
    prefix_with_root_dir: bool,
    handled_by_cue: &HashSet<PathBuf>,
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
            let canon = fs::canonicalize(src).unwrap_or_else(|_| src.to_path_buf());
            if handled_by_cue.contains(&canon) {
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
                let canon = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
                if handled_by_cue.contains(&canon) {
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

fn resolve_playlist_name(
    source_paths: &[PathBuf],
    explicit_name: Option<&str>,
    cue_jobs: &[PendingCueJob],
) -> String {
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
    if source_paths.len() == 1 && cue_jobs.len() == 1 {
        if let Some(title) = cue_jobs[0]
            .sheet
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return normalize_nfc(title);
        }
    }
    "Untitled Playlist".to_string()
}

fn infer_watch_playlist_name(items: &[PendingIngestFile], cue_jobs: &[PendingCueJob]) -> String {
    let mut top_folders: BTreeSet<&str> = items
        .iter()
        .filter_map(|item| {
            if item.target_rel_segments.len() > 1 {
                Some(item.target_rel_segments[0].as_str())
            } else {
                None
            }
        })
        .collect();
    for job in cue_jobs {
        if let Some(first) = job.target_dir_segments.first() {
            top_folders.insert(first.as_str());
        }
    }
    if top_folders.len() == 1 {
        top_folders.into_iter().next().unwrap().to_string()
    } else if items.is_empty() && cue_jobs.len() == 1 {
        cue_jobs[0]
            .sheet
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(normalize_nfc)
            .unwrap_or_else(|| "Watch Import".to_string())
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

fn transfer_file_safe(src: &Path, dst: &Path, expected_size: u64, move_source: bool) -> Result<()> {
    let parent = dst.parent().ok_or_else(|| {
        TagDeckError::PathSafety(format!("Missing parent dir for '{}'", dst.display()))
    })?;
    fs::create_dir_all(parent)?;

    if move_source {
        if fs::rename(src, dst).is_ok() {
            return Ok(());
        }
        // Cross-filesystem move fallback: copy atomically -> verify size -> delete source.
        copy_file_atomic(src, dst)?;
        let dst_len = fs::metadata(dst)?.len();
        if dst_len != expected_size {
            let _ = fs::remove_file(dst);
            return Err(TagDeckError::Io(std::io::Error::other(format!(
                "Verified size mismatch moving '{}' (expected {expected_size}, got {dst_len})",
                src.display()
            ))));
        }
        fs::remove_file(src)?;
        return Ok(());
    }

    copy_file_atomic(src, dst)
}

fn prune_empty_source_dirs(source_paths: &[PathBuf]) {
    let mut dirs: Vec<PathBuf> = Vec::new();
    for src in source_paths {
        if !src.is_dir() {
            continue;
        }
        for entry in WalkDir::new(src).follow_links(false).into_iter().flatten() {
            if entry.file_type().is_dir() {
                dirs.push(entry.into_path());
            }
        }
    }
    // Deepest-first so child directories are removed before their parents.
    dirs.sort_by_key(|a| std::cmp::Reverse(a.components().count()));
    for dir in dirs {
        let _ = fs::remove_dir(&dir);
    }
}

#[allow(clippy::too_many_arguments)]
fn ingest_collected_batch(
    db: &mut LibraryDb,
    config: &LibraryConfig,
    items: &[PendingIngestFile],
    cue_jobs: &[PendingCueJob],
    ffmpeg_bin: Option<&str>,
    playlist_name: &str,
    skipped_count: usize,
    mark_watch_imported: bool,
    move_sources: bool,
    mut errors: Vec<IngestError>,
) -> Result<IngestReport> {
    let batch_dir = allocate_unique_batch_dir(&config.staging_root(), playlist_name)?;
    let staging_rel_dir = config.to_rel_path(&batch_dir)?;

    let mut claimed_paths = HashSet::new();
    let mut imported_ids = Vec::with_capacity(items.len() + cue_jobs.len() * 8);
    let mut watch_records = Vec::with_capacity(items.len() + cue_jobs.len() * 2);

    for item in items {
        let mut desired = batch_dir.clone();
        for seg in &item.target_rel_segments {
            desired.push(seg);
        }
        let dst = unique_dest_path(&desired, &mut claimed_paths);

        let import_res: Result<(i64, u64, i64)> = (|| {
            transfer_file_safe(&item.source_abs, &dst, item.file_size, move_sources)?;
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

    if let Some(bin) = ffmpeg_bin {
        let mut cue_refs_remaining: HashMap<PathBuf, usize> = HashMap::new();
        for job in cue_jobs {
            *cue_refs_remaining.entry(job.cue_path.clone()).or_insert(0) += 1;
        }
        let mut cue_failed: HashSet<PathBuf> = HashSet::new();

        for job in cue_jobs {
            let mut target_dir = batch_dir.clone();
            for seg in &job.target_dir_segments {
                target_dir.push(seg);
            }

            let split_res = (|| -> Result<Vec<i64>> {
                let outputs = split_cue_entry_to_dir(
                    &job.sheet,
                    &job.sheet.files[job.entry_idx],
                    &job.image_path,
                    &target_dir,
                    bin,
                )?;
                if let Some(src_dir) = job.cue_path.parent() {
                    let _ = carry_over_cover_art(src_dir, &target_dir);
                }
                let mut track_ids = Vec::with_capacity(outputs.len());
                for flac_path in outputs {
                    claimed_paths.insert(flac_path.clone());
                    let (metadata, properties) = read_track(&flac_path)?;
                    let fs_meta = fs::metadata(&flac_path)?;
                    let (file_size, mtime_secs, mtime_nanos) = stat_tuple(&fs_meta);
                    let rel_path = config.to_rel_path(&flac_path)?;
                    let track_id = db.upsert_track(&UpsertTrackInput {
                        rel_path,
                        file_size,
                        mtime_secs,
                        mtime_nanos,
                        in_staging: true,
                        metadata,
                        properties,
                    })?;
                    track_ids.push(track_id);
                }
                Ok(track_ids)
            })();

            if let Some(rem) = cue_refs_remaining.get_mut(&job.cue_path) {
                *rem = rem.saturating_sub(1);
            }

            match split_res {
                Ok(track_ids) => {
                    let any_imported = !track_ids.is_empty();
                    imported_ids.extend(track_ids);
                    if mark_watch_imported && any_imported {
                        watch_records.push((
                            job.cue_path.to_string_lossy().into_owned(),
                            job.cue_size,
                            job.cue_mtime,
                        ));
                        watch_records.push((
                            job.image_path.to_string_lossy().into_owned(),
                            job.image_size,
                            job.image_mtime,
                        ));
                    }
                    if move_sources && any_imported {
                        let _ = fs::remove_file(&job.image_path);
                        let rem = cue_refs_remaining.get(&job.cue_path).copied().unwrap_or(0);
                        if rem == 0 && !cue_failed.contains(&job.cue_path) {
                            let _ = fs::remove_file(&job.cue_path);
                        }
                    }
                }
                Err(err) => {
                    cue_failed.insert(job.cue_path.clone());
                    errors.push(IngestError {
                        source_path: job.cue_path.to_string_lossy().into_owned(),
                        message: err.to_string(),
                    });
                }
            }
        }
    }

    if imported_ids.is_empty() {
        let _ = fs::remove_dir_all(&batch_dir);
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
