use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use rusqlite::params;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db::{unix_now_secs, LibraryDb};
use crate::error::{Result, TagDeckError};
use crate::model::{FieldPatch, TagPatch, TrackMetadata};
use crate::path_engine::{
    is_case_only_rename, is_distinct_existing_target, normalize_rel_path_str,
    render_auto_file_rel_path, safe_rename, CollisionPolicy, LibraryConfig, SanitizeOptions,
    DEFAULT_DUPLICATES_DIR,
};
use crate::scanner::stat_tuple;
use crate::tagging::{read_track_lyrics, write_track_patch, TagWriteOptions};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlannedTagOp {
    pub track_id: i64,
    pub rel_path: String,
    pub before: TrackMetadata,
    pub after: TrackMetadata,
    pub patch: TagPatch,
    #[serde(default)]
    pub before_lyrics: Option<String>,
    #[serde(default)]
    pub after_lyrics: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlannedMoveOp {
    pub track_id: i64,
    pub from_rel_path: String,
    pub to_rel_path: String,
    pub case_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BatchOperation {
    Tag(Box<PlannedTagOp>),
    Move(PlannedMoveOp),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchPlan {
    pub id: String,
    pub description: String,
    pub operations: Vec<BatchOperation>,
    pub warnings: Vec<String>,
    #[serde(default)]
    pub blocking_issues: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BatchStatus {
    InProgress,
    Committed,
    PartialFailure,
    RolledBack,
}

impl BatchStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::InProgress => "in_progress",
            Self::Committed => "committed",
            Self::PartialFailure => "partial_failure",
            Self::RolledBack => "rolled_back",
        }
    }

    pub fn from_db_str(s: &str) -> Self {
        match s {
            "in_progress" => Self::InProgress,
            "committed" => Self::Committed,
            "partial_failure" => Self::PartialFailure,
            "rolled_back" => Self::RolledBack,
            _ => Self::PartialFailure,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpFailure {
    pub seq: usize,
    pub track_id: Option<i64>,
    pub rel_path: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchCommitReport {
    pub batch_id: String,
    pub status: BatchStatus,
    pub applied: usize,
    pub failed: usize,
    pub failures: Vec<OpFailure>,
    pub in_place_flac_writes: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchRollbackReport {
    pub batch_id: String,
    pub rolled_back: usize,
    pub failed: usize,
    pub failures: Vec<OpFailure>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalBatchSummary {
    pub id: String,
    pub kind: String,
    pub status: BatchStatus,
    pub description: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub entry_count: u64,
}

#[derive(Debug, Serialize, Deserialize)]
struct TagJournalPayload {
    rel_path: String,
    metadata: TrackMetadata,
    #[serde(default)]
    lyrics_touched: bool,
    #[serde(default)]
    lyrics: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct MoveJournalPayload {
    rel_path: String,
    in_staging: bool,
}

pub fn plan_tag_batch(
    db: &LibraryDb,
    config: &LibraryConfig,
    track_ids: &[i64],
    patch: &TagPatch,
    description: impl Into<String>,
) -> Result<BatchPlan> {
    let mut operations = Vec::new();
    let mut warnings = Vec::new();

    for &track_id in track_ids {
        let track = db.get_track_by_id(track_id)?.ok_or_else(|| {
            TagDeckError::Journal(format!("Track id {track_id} not found in index"))
        })?;

        let abs_path = config.resolve_rel_path(&track.rel_path)?;
        if !abs_path.exists() {
            return Err(TagDeckError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("Track file missing on disk: {}", abs_path.display()),
            )));
        }

        let after = patch.apply_to(&track.metadata);
        let (before_lyrics, after_lyrics) = if matches!(patch.lyrics, FieldPatch::Keep) {
            (None, None)
        } else {
            let before_l = read_track_lyrics(&abs_path).ok().flatten();
            let after_l = patch.lyrics.apply(&before_l);
            (before_l, after_l)
        };
        if after == track.metadata && before_lyrics == after_lyrics {
            warnings.push(format!("No-op tag edit skipped for '{}'", track.rel_path));
            continue;
        }

        operations.push(BatchOperation::Tag(Box::new(PlannedTagOp {
            track_id,
            rel_path: track.rel_path,
            before: track.metadata,
            after,
            patch: patch.clone(),
            before_lyrics,
            after_lyrics,
        })));
    }

    Ok(BatchPlan {
        id: Uuid::new_v4().to_string(),
        description: description.into(),
        operations,
        warnings,
        blocking_issues: Vec::new(),
    })
}

/// Plans a single atomic journal batch with a distinct `TagPatch` per track ID
/// (used for cloud diff-and-merge where each track receives its own matched title,
/// track/disc number, work, and provider IDs).
pub fn plan_per_track_tag_batch(
    db: &LibraryDb,
    config: &LibraryConfig,
    track_patches: &[(i64, TagPatch)],
    description: impl Into<String>,
) -> Result<BatchPlan> {
    let mut seen_tracks = HashSet::new();
    let mut operations = Vec::new();
    let mut warnings = Vec::new();

    for (track_id, patch) in track_patches {
        if !seen_tracks.insert(*track_id) {
            return Err(TagDeckError::InvalidConfig(format!(
                "Duplicate track id {track_id} in per-track tag batch"
            )));
        }

        let track = db.get_track_by_id(*track_id)?.ok_or_else(|| {
            TagDeckError::Journal(format!("Track id {track_id} not found in index"))
        })?;

        let abs_path = config.resolve_rel_path(&track.rel_path)?;
        if !abs_path.exists() {
            return Err(TagDeckError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("Track file missing on disk: {}", abs_path.display()),
            )));
        }

        let after = patch.apply_to(&track.metadata);
        let (before_lyrics, after_lyrics) = if matches!(patch.lyrics, FieldPatch::Keep) {
            (None, None)
        } else {
            let before_l = read_track_lyrics(&abs_path).ok().flatten();
            let after_l = patch.lyrics.apply(&before_l);
            (before_l, after_l)
        };
        if after == track.metadata && before_lyrics == after_lyrics {
            warnings.push(format!("No-op tag edit skipped for '{}'", track.rel_path));
            continue;
        }

        operations.push(BatchOperation::Tag(Box::new(PlannedTagOp {
            track_id: *track_id,
            rel_path: track.rel_path,
            before: track.metadata,
            after,
            patch: patch.clone(),
            before_lyrics,
            after_lyrics,
        })));
    }

    Ok(BatchPlan {
        id: Uuid::new_v4().to_string(),
        description: description.into(),
        operations,
        warnings,
        blocking_issues: Vec::new(),
    })
}

fn collapse_ascii_spaces(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_space = false;
    for ch in input.chars() {
        if ch == ' ' {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out
}

fn clean_whitespace_patch(opt: &Option<String>, collapse_double_spaces: bool) -> FieldPatch<String> {
    match opt {
        Some(s) => {
            let trimmed = s.trim();
            let cleaned = if collapse_double_spaces {
                collapse_ascii_spaces(trimmed)
            } else {
                trimmed.to_string()
            };
            if cleaned == *s {
                FieldPatch::Keep
            } else if cleaned.is_empty() {
                FieldPatch::Clear
            } else {
                FieldPatch::Set(cleaned)
            }
        }
        None => FieldPatch::Keep,
    }
}

pub fn plan_clean_whitespace_batch(
    db: &LibraryDb,
    config: &LibraryConfig,
    track_ids: &[i64],
    collapse_double_spaces: bool,
    description: impl Into<String>,
) -> Result<BatchPlan> {
    let mut operations = Vec::new();
    let mut warnings = Vec::new();

    for &track_id in track_ids {
        let track = db.get_track_by_id(track_id)?.ok_or_else(|| {
            TagDeckError::Journal(format!("Track id {track_id} not found in index"))
        })?;

        let abs_path = config.resolve_rel_path(&track.rel_path)?;
        if !abs_path.exists() {
            warnings.push(format!("Skipped missing file '{}'", track.rel_path));
            continue;
        }

        let m = &track.metadata;
        let patch = TagPatch {
            title: clean_whitespace_patch(&m.title, collapse_double_spaces),
            artist: clean_whitespace_patch(&m.artist, collapse_double_spaces),
            album_artist: clean_whitespace_patch(&m.album_artist, collapse_double_spaces),
            album: clean_whitespace_patch(&m.album, collapse_double_spaces),
            genre: clean_whitespace_patch(&m.genre, collapse_double_spaces),
            composer: clean_whitespace_patch(&m.composer, collapse_double_spaces),
            conductor: clean_whitespace_patch(&m.conductor, collapse_double_spaces),
            performer: clean_whitespace_patch(&m.performer, collapse_double_spaces),
            orchestra: clean_whitespace_patch(&m.orchestra, collapse_double_spaces),
            work: clean_whitespace_patch(&m.work, collapse_double_spaces),
            disc_subtitle: clean_whitespace_patch(&m.disc_subtitle, collapse_double_spaces),
            grouping: clean_whitespace_patch(&m.grouping, collapse_double_spaces),
            label: clean_whitespace_patch(&m.label, collapse_double_spaces),
            catalog_number: clean_whitespace_patch(&m.catalog_number, collapse_double_spaces),
            ..TagPatch::default()
        };

        let after = patch.apply_to(&track.metadata);
        if after == track.metadata {
            warnings.push(format!(
                "No-op whitespace clean skipped for '{}'",
                track.rel_path
            ));
            continue;
        }

        operations.push(BatchOperation::Tag(Box::new(PlannedTagOp {
            track_id,
            rel_path: track.rel_path,
            before: track.metadata,
            after,
            patch,
            before_lyrics: None,
            after_lyrics: None,
        })));
    }

    Ok(BatchPlan {
        id: Uuid::new_v4().to_string(),
        description: description.into(),
        operations,
        warnings,
        blocking_issues: Vec::new(),
    })
}

pub fn plan_trim_whitespace_batch(
    db: &LibraryDb,
    config: &LibraryConfig,
    track_ids: &[i64],
    description: impl Into<String>,
) -> Result<BatchPlan> {
    plan_clean_whitespace_batch(db, config, track_ids, false, description)
}

pub fn plan_move_batch(
    db: &LibraryDb,
    config: &LibraryConfig,
    moves: &[(i64, String)],
    description: impl Into<String>,
) -> Result<BatchPlan> {
    let mut operations = Vec::new();
    let mut warnings = Vec::new();
    let mut planned_targets: HashSet<String> = HashSet::new();

    for (track_id, raw_target_rel) in moves {
        let track = db.get_track_by_id(*track_id)?.ok_or_else(|| {
            TagDeckError::Journal(format!("Track id {track_id} not found in index"))
        })?;

        let src_abs = config.resolve_rel_path(&track.rel_path)?;
        if !src_abs.exists() {
            return Err(TagDeckError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("Source file missing on disk: {}", src_abs.display()),
            )));
        }

        let target_rel = normalize_rel_path_str(raw_target_rel)?;
        let dst_abs = config.resolve_rel_path(&target_rel)?;

        if src_abs == dst_abs {
            warnings.push(format!(
                "No-op move skipped for '{}' (source equals destination)",
                track.rel_path
            ));
            continue;
        }

        let case_only = is_case_only_rename(&src_abs, &dst_abs);
        if is_distinct_existing_target(&src_abs, &dst_abs) {
            return Err(TagDeckError::Collision { target: dst_abs });
        }

        let target_key = target_rel.to_lowercase();
        if !planned_targets.insert(target_key) {
            return Err(TagDeckError::Collision { target: dst_abs });
        }

        operations.push(BatchOperation::Move(PlannedMoveOp {
            track_id: *track_id,
            from_rel_path: track.rel_path,
            to_rel_path: target_rel,
            case_only,
        }));
    }

    Ok(BatchPlan {
        id: Uuid::new_v4().to_string(),
        description: description.into(),
        operations,
        warnings,
        blocking_issues: Vec::new(),
    })
}

/// Plans atomic auto-filing moves using `render_auto_file_rel_path()`, collecting all
/// existing-target and intra-batch destination collisions into `blocking_issues` instead of
/// failing fast on the first collision.
pub fn plan_auto_file_batch(
    db: &LibraryDb,
    config: &LibraryConfig,
    track_ids: &[i64],
    sanitize_opts: &SanitizeOptions,
    description: impl Into<String>,
) -> Result<BatchPlan> {
    let mut operations = Vec::new();
    let mut warnings = Vec::new();
    let mut blocking_issues = Vec::new();
    let mut planned_targets: HashMap<String, String> = HashMap::new();

    for &track_id in track_ids {
        let track = db.get_track_by_id(track_id)?.ok_or_else(|| {
            TagDeckError::Journal(format!("Track id {track_id} not found in index"))
        })?;

        let src_abs = config.resolve_rel_path(&track.rel_path)?;
        if !src_abs.exists() {
            blocking_issues.push(format!("Source file missing on disk: '{}'", track.rel_path));
            continue;
        }

        let ext = Path::new(&track.rel_path)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("");
        let rendered = render_auto_file_rel_path(&track.metadata, ext, sanitize_opts);
        let target_rel = normalize_rel_path_str(&rendered)?;
        let dst_abs = config.resolve_rel_path(&target_rel)?;

        if src_abs == dst_abs {
            warnings.push(format!("Already filed: '{}'", track.rel_path));
            continue;
        }

        if is_distinct_existing_target(&src_abs, &dst_abs) {
            blocking_issues.push(format!(
                "Target already exists on disk: '{}' -> '{}'",
                track.rel_path, target_rel
            ));
            continue;
        }

        let target_key = target_rel.to_lowercase();
        if let Some(prev_src) = planned_targets.get(&target_key) {
            blocking_issues.push(format!(
                "Duplicate target path in batch: '{}' -> '{}' (conflicts with '{}')",
                track.rel_path, target_rel, prev_src
            ));
            continue;
        }
        planned_targets.insert(target_key, track.rel_path.clone());

        operations.push(BatchOperation::Move(PlannedMoveOp {
            track_id,
            from_rel_path: track.rel_path,
            to_rel_path: target_rel,
            case_only: is_case_only_rename(&src_abs, &dst_abs),
        }));
    }

    Ok(BatchPlan {
        id: Uuid::new_v4().to_string(),
        description: description.into(),
        operations,
        warnings,
        blocking_issues,
    })
}

/// Plans moving selected duplicate tracks into `<library_root>/.tagdeck_duplicates/<rel_path>`.
/// Quarantined files leave the active library immediately, are ignored by future rescans,
/// and can be restored cleanly via the standard Undo Journal.
pub fn plan_quarantine_duplicates_batch(
    db: &LibraryDb,
    config: &LibraryConfig,
    track_ids: &[i64],
    description: impl Into<String>,
) -> Result<BatchPlan> {
    let mut operations = Vec::new();
    let mut warnings = Vec::new();
    let mut blocking_issues = Vec::new();
    let mut planned_targets: HashSet<String> = HashSet::new();

    for &track_id in track_ids {
        let track = db.get_track_by_id(track_id)?.ok_or_else(|| {
            TagDeckError::Journal(format!("Track id {track_id} not found in index"))
        })?;

        if config.is_in_duplicates_quarantine(&track.rel_path) {
            warnings.push(format!("Already quarantined: '{}'", track.rel_path));
            continue;
        }

        let src_abs = config.resolve_rel_path(&track.rel_path)?;
        if !src_abs.exists() {
            blocking_issues.push(format!("Source file missing on disk: '{}'", track.rel_path));
            continue;
        }

        let base_target = format!("{DEFAULT_DUPLICATES_DIR}/{}", track.rel_path);
        let mut target_rel = normalize_rel_path_str(&base_target)?;
        let mut dst_abs = config.resolve_rel_path(&target_rel)?;

        // Avoid collision if an earlier copy with the same rel_path was already quarantined
        if dst_abs.exists() || planned_targets.contains(&target_rel.to_lowercase()) {
            let p = Path::new(&track.rel_path);
            let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("track");
            let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("");
            let parent = p.parent().and_then(|s| s.to_str()).unwrap_or("");
            let mut n = 2u32;
            loop {
                let candidate_name = if ext.is_empty() {
                    format!("{stem} ({n})")
                } else {
                    format!("{stem} ({n}).{ext}")
                };
                let candidate = if parent.is_empty() {
                    format!("{DEFAULT_DUPLICATES_DIR}/{candidate_name}")
                } else {
                    format!("{DEFAULT_DUPLICATES_DIR}/{parent}/{candidate_name}")
                };
                let norm = normalize_rel_path_str(&candidate)?;
                let abs = config.resolve_rel_path(&norm)?;
                if !abs.exists() && !planned_targets.contains(&norm.to_lowercase()) {
                    target_rel = norm;
                    dst_abs = abs;
                    break;
                }
                n += 1;
            }
        }

        planned_targets.insert(target_rel.to_lowercase());
        operations.push(BatchOperation::Move(PlannedMoveOp {
            track_id,
            from_rel_path: track.rel_path,
            to_rel_path: target_rel,
            case_only: is_case_only_rename(&src_abs, &dst_abs),
        }));
    }

    Ok(BatchPlan {
        id: Uuid::new_v4().to_string(),
        description: description.into(),
        operations,
        warnings,
        blocking_issues,
    })
}

/// Plans restoring selected tracks from `.tagdeck_duplicates/<orig>` back to `<orig>`.
pub fn plan_restore_duplicates_batch(
    db: &LibraryDb,
    config: &LibraryConfig,
    track_ids: &[i64],
    description: impl Into<String>,
) -> Result<BatchPlan> {
    let mut operations = Vec::new();
    let mut warnings = Vec::new();
    let mut blocking_issues = Vec::new();
    let mut planned_targets: HashSet<String> = HashSet::new();
    let prefix = format!("{DEFAULT_DUPLICATES_DIR}/");

    for &track_id in track_ids {
        let track = db.get_track_by_id(track_id)?.ok_or_else(|| {
            TagDeckError::Journal(format!("Track id {track_id} not found in index"))
        })?;

        let Some(restored_raw) = track.rel_path.strip_prefix(&prefix) else {
            warnings.push(format!("Not in duplicates quarantine: '{}'", track.rel_path));
            continue;
        };

        let src_abs = config.resolve_rel_path(&track.rel_path)?;
        if !src_abs.exists() {
            blocking_issues.push(format!("Source file missing on disk: '{}'", track.rel_path));
            continue;
        }

        let target_rel = normalize_rel_path_str(restored_raw)?;
        let dst_abs = config.resolve_rel_path(&target_rel)?;
        if is_distinct_existing_target(&src_abs, &dst_abs) {
            blocking_issues.push(format!(
                "Restore target already exists on disk: '{}' -> '{}'",
                track.rel_path, target_rel
            ));
            continue;
        }
        if !planned_targets.insert(target_rel.to_lowercase()) {
            blocking_issues.push(format!(
                "Duplicate restore target in batch: '{}'",
                target_rel
            ));
            continue;
        }

        operations.push(BatchOperation::Move(PlannedMoveOp {
            track_id,
            from_rel_path: track.rel_path,
            to_rel_path: target_rel,
            case_only: is_case_only_rename(&src_abs, &dst_abs),
        }));
    }

    Ok(BatchPlan {
        id: Uuid::new_v4().to_string(),
        description: description.into(),
        operations,
        warnings,
        blocking_issues,
    })
}

/// Permanently removes `<library_root>/.tagdeck_duplicates/` and clears its rows from SQLite.
/// Strictly confined to the `.tagdeck_duplicates` directory inside `local_library_root`.
pub fn empty_duplicates_quarantine(db: &mut LibraryDb, config: &LibraryConfig) -> Result<u64> {
    let quarantine_dir = config.local_library_root.join(DEFAULT_DUPLICATES_DIR);
    if !quarantine_dir.starts_with(&config.local_library_root)
        || quarantine_dir.file_name().and_then(|n| n.to_str()) != Some(DEFAULT_DUPLICATES_DIR)
    {
        return Err(TagDeckError::PathSafety(
            "Refusing to delete outside .tagdeck_duplicates".to_string(),
        ));
    }
    if quarantine_dir.exists() {
        std::fs::remove_dir_all(&quarantine_dir)?;
    }
    db.delete_duplicates_quarantine_rows()
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PermanentDeleteReport {
    pub deleted_count: u64,
    pub missing_on_disk: u64,
    pub pruned_playlists: u64,
}

/// Permanently deletes selected tracks from disk and SQLite, strictly confined to
/// `.tagdeck_staging/` and `.tagdeck_duplicates/` inside `local_library_root`.
/// Refuses the entire batch if any track is outside those two directories.
pub fn permanently_delete_staged_or_quarantined_tracks(
    db: &mut LibraryDb,
    config: &LibraryConfig,
    track_ids: &[i64],
) -> Result<PermanentDeleteReport> {
    if track_ids.is_empty() {
        return Ok(PermanentDeleteReport::default());
    }

    let staging_root = config.staging_root();
    let quarantine_root = config.local_library_root.join(DEFAULT_DUPLICATES_DIR);

    // Phase 1: Validate every track_id before deleting anything on disk.
    let mut validated: Vec<(i64, std::path::PathBuf, std::path::PathBuf)> =
        Vec::with_capacity(track_ids.len());
    let mut seen = HashSet::new();
    for &tid in track_ids {
        if !seen.insert(tid) {
            continue;
        }
        let track = db.get_track_by_id(tid)?.ok_or_else(|| {
            TagDeckError::Journal(format!("Track id {tid} not found in index"))
        })?;
        let in_staging = config.is_in_staging(&track.rel_path);
        let in_quarantine = config.is_in_duplicates_quarantine(&track.rel_path);
        if !in_staging && !in_quarantine {
            return Err(TagDeckError::PathSafety(format!(
                "Refusing to permanently delete main-library track '{}'; move to Quarantine first",
                track.rel_path
            )));
        }
        let abs = config.resolve_rel_path(&track.rel_path)?;
        let boundary = if in_staging {
            staging_root.clone()
        } else {
            quarantine_root.clone()
        };
        if !abs.starts_with(&boundary) || abs == boundary {
            return Err(TagDeckError::PathSafety(format!(
                "Resolved path '{}' is outside allowed delete boundary",
                abs.display()
            )));
        }
        validated.push((tid, abs, boundary));
    }

    // Phase 2: Remove files on disk and prune empty parent directories up to boundary.
    let mut missing_on_disk: u64 = 0;
    let mut ids_to_delete: Vec<i64> = Vec::with_capacity(validated.len());
    for (tid, abs, boundary) in &validated {
        match std::fs::remove_file(abs) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                missing_on_disk += 1;
            }
            Err(err) => return Err(TagDeckError::Io(err)),
        }
        // Prune empty parent directories strictly below `.tagdeck_staging` / `.tagdeck_duplicates`.
        let mut cur = abs.parent();
        while let Some(dir) = cur {
            if dir == boundary.as_path() || !dir.starts_with(boundary) {
                break;
            }
            if std::fs::remove_dir(dir).is_err() {
                break;
            }
            cur = dir.parent();
        }
        ids_to_delete.push(*tid);
    }

    let deleted_count = db.delete_tracks_by_ids(&ids_to_delete)?;
    let pruned_playlists = db.prune_empty_staging_playlists()?;

    Ok(PermanentDeleteReport {
        deleted_count,
        missing_on_disk,
        pruned_playlists,
    })
}

/// When "Keep library folder organized" is enabled, appends `BatchOperation::Move`
/// operations for every non-staging `BatchOperation::Tag` in `plan` whose path-relevant
/// tags changed and whose rendered Auto-File path differs from its current path.
/// Colliding targets are skipped with a warning rather than blocking the tag edit.
pub fn append_auto_organize_moves(
    db: &LibraryDb,
    config: &LibraryConfig,
    plan: &mut BatchPlan,
    sanitize_opts: &SanitizeOptions,
) -> Result<()> {
    let mut new_moves = Vec::new();
    let mut planned_targets: HashMap<String, String> = HashMap::new();

    for op in &plan.operations {
        let BatchOperation::Tag(tag_op) = op else {
            continue;
        };
        let path_tags_changed = tag_op.before.artist != tag_op.after.artist
            || tag_op.before.album_artist != tag_op.after.album_artist
            || tag_op.before.album != tag_op.after.album
            || tag_op.before.title != tag_op.after.title
            || tag_op.before.track_number != tag_op.after.track_number
            || tag_op.before.disc_number != tag_op.after.disc_number
            || tag_op.before.total_discs != tag_op.after.total_discs
            || tag_op.before.disc_subtitle != tag_op.after.disc_subtitle
            || tag_op.before.compilation != tag_op.after.compilation;
        if !path_tags_changed {
            continue;
        }

        let Some(track) = db.get_track_by_id(tag_op.track_id)? else {
            continue;
        };
        if track.in_staging || config.is_in_staging(&track.rel_path) {
            continue;
        }

        let src_abs = config.resolve_rel_path(&track.rel_path)?;
        let ext = Path::new(&track.rel_path)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("");
        let rendered = render_auto_file_rel_path(&tag_op.after, ext, sanitize_opts);
        let target_rel = normalize_rel_path_str(&rendered)?;
        let dst_abs = config.resolve_rel_path(&target_rel)?;

        if src_abs == dst_abs {
            continue;
        }

        if is_distinct_existing_target(&src_abs, &dst_abs) {
            plan.warnings.push(format!(
                "Auto-organize skipped (target exists): '{}' -> '{}'",
                track.rel_path, target_rel
            ));
            continue;
        }

        let target_key = target_rel.to_lowercase();
        if let Some(prev_src) = planned_targets.get(&target_key) {
            plan.warnings.push(format!(
                "Auto-organize skipped (batch collision with '{}'): '{}' -> '{}'",
                prev_src, track.rel_path, target_rel
            ));
            continue;
        }
        planned_targets.insert(target_key, track.rel_path.clone());

        new_moves.push(BatchOperation::Move(PlannedMoveOp {
            track_id: tag_op.track_id,
            from_rel_path: track.rel_path,
            to_rel_path: target_rel,
            case_only: is_case_only_rename(&src_abs, &dst_abs),
        }));
    }

    plan.operations.extend(new_moves);
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoxSetDiscSpec {
    pub disc_number: u32,
    pub disc_subtitle: Option<String>,
    pub track_ids: Vec<i64>,
    pub set_total_tracks: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoxSetBatchSpec {
    pub box_title: String,
    pub grouping: Option<String>,
    pub album_artist: Option<String>,
    pub composer: Option<String>,
    pub conductor: Option<String>,
    pub orchestra: Option<String>,
    pub genre: Option<String>,
    pub label: Option<String>,
    pub catalog_number: Option<String>,
    pub year: Option<i32>,
    pub total_discs: u32,
    pub discs: Vec<BoxSetDiscSpec>,
    pub description: String,
}

fn opt_str_patch(v: &Option<String>) -> FieldPatch<String> {
    match v.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => FieldPatch::Set(s.to_string()),
        None => FieldPatch::Keep,
    }
}

/// Plans a single atomic journal batch applying Box Set metadata (`ALBUM`, `TOTALDISCS`,
/// optional box-level fields without clobbering mixed fields when blank, plus per-disc
/// `DISCNUMBER`, `DISCSUBTITLE`, and optional `TOTALTRACKS`).
pub fn plan_box_set_batch(
    db: &LibraryDb,
    config: &LibraryConfig,
    spec: &BoxSetBatchSpec,
) -> Result<BatchPlan> {
    let box_title = spec.box_title.trim();
    if box_title.is_empty() {
        return Err(TagDeckError::InvalidConfig(
            "Box Set title (ALBUM) cannot be empty".to_string(),
        ));
    }
    if spec.total_discs == 0 {
        return Err(TagDeckError::InvalidConfig(
            "Total discs must be at least 1".to_string(),
        ));
    }

    let mut seen_tracks = HashSet::new();
    let mut operations = Vec::new();
    let mut warnings = Vec::new();

    for disc in &spec.discs {
        let disc_patch = TagPatch {
            album: FieldPatch::Set(box_title.to_string()),
            grouping: opt_str_patch(&spec.grouping),
            album_artist: opt_str_patch(&spec.album_artist),
            composer: opt_str_patch(&spec.composer),
            conductor: opt_str_patch(&spec.conductor),
            orchestra: opt_str_patch(&spec.orchestra),
            genre: opt_str_patch(&spec.genre),
            label: opt_str_patch(&spec.label),
            catalog_number: opt_str_patch(&spec.catalog_number),
            year: spec.year.map(FieldPatch::Set).unwrap_or(FieldPatch::Keep),
            total_discs: FieldPatch::Set(spec.total_discs),
            disc_number: FieldPatch::Set(disc.disc_number),
            disc_subtitle: opt_str_patch(&disc.disc_subtitle),
            total_tracks: if disc.set_total_tracks {
                FieldPatch::Set(disc.track_ids.len() as u32)
            } else {
                FieldPatch::Keep
            },
            ..TagPatch::default()
        };

        for &track_id in &disc.track_ids {
            if !seen_tracks.insert(track_id) {
                return Err(TagDeckError::InvalidConfig(format!(
                    "Duplicate track id {track_id} across Box Set discs"
                )));
            }

            let track = db.get_track_by_id(track_id)?.ok_or_else(|| {
                TagDeckError::Journal(format!("Track id {track_id} not found in index"))
            })?;
            let abs_path = config.resolve_rel_path(&track.rel_path)?;
            if !abs_path.exists() {
                return Err(TagDeckError::Io(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    format!("Track file missing on disk: {}", abs_path.display()),
                )));
            }

            let after = disc_patch.apply_to(&track.metadata);
            if after == track.metadata {
                warnings.push(format!("No-op box set edit skipped for '{}'", track.rel_path));
                continue;
            }

            operations.push(BatchOperation::Tag(Box::new(PlannedTagOp {
                track_id,
                rel_path: track.rel_path,
                before: track.metadata,
                after,
                patch: disc_patch.clone(),
                before_lyrics: None,
                after_lyrics: None,
            })));
        }
    }

    Ok(BatchPlan {
        id: Uuid::new_v4().to_string(),
        description: spec.description.clone(),
        operations,
        warnings,
        blocking_issues: Vec::new(),
    })
}

pub fn commit_plan(
    db: &mut LibraryDb,
    config: &LibraryConfig,
    plan: &BatchPlan,
    write_opts: &TagWriteOptions,
) -> Result<BatchCommitReport> {
    if !plan.blocking_issues.is_empty() {
        return Err(TagDeckError::Journal(format!(
            "Cannot commit batch '{}' with {} blocking issue(s): {}",
            plan.id,
            plan.blocking_issues.len(),
            plan.blocking_issues.join("; ")
        )));
    }
    let now = unix_now_secs();
    let batch_kind = infer_batch_kind(&plan.operations);

    // Persist batch and all pending entries BEFORE touching any file on disk
    {
        let tx = db.conn_mut().transaction()?;
        tx.execute(
            "INSERT INTO journal_batches (id, kind, status, description, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                &plan.id,
                batch_kind,
                BatchStatus::InProgress.as_str(),
                &plan.description,
                now,
                now
            ],
        )?;

        let mut stmt = tx.prepare(
            "INSERT INTO journal_entries \
             (batch_id, seq, op_kind, track_id, target_rel_path, before_json, after_json, status, error_msg) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'pending', NULL)",
        )?;

        for (seq, op) in plan.operations.iter().enumerate() {
            match op {
                BatchOperation::Tag(t) => {
                    let lyrics_touched = !matches!(t.patch.lyrics, FieldPatch::Keep);
                    let before_json = serde_json::to_string(&TagJournalPayload {
                        rel_path: t.rel_path.clone(),
                        metadata: t.before.clone(),
                        lyrics_touched,
                        lyrics: t.before_lyrics.clone(),
                    })?;
                    let after_json = serde_json::to_string(&TagJournalPayload {
                        rel_path: t.rel_path.clone(),
                        metadata: t.after.clone(),
                        lyrics_touched,
                        lyrics: t.after_lyrics.clone(),
                    })?;
                    stmt.execute(params![
                        &plan.id,
                        seq as i64,
                        "tag",
                        t.track_id,
                        &t.rel_path,
                        before_json,
                        after_json
                    ])?;
                }
                BatchOperation::Move(m) => {
                    let before_json = serde_json::to_string(&MoveJournalPayload {
                        rel_path: m.from_rel_path.clone(),
                        in_staging: config.is_in_staging(&m.from_rel_path)
                            || config.is_in_duplicates_quarantine(&m.from_rel_path),
                    })?;
                    let after_json = serde_json::to_string(&MoveJournalPayload {
                        rel_path: m.to_rel_path.clone(),
                        in_staging: config.is_in_staging(&m.to_rel_path)
                            || config.is_in_duplicates_quarantine(&m.to_rel_path),
                    })?;
                    stmt.execute(params![
                        &plan.id,
                        seq as i64,
                        "move",
                        m.track_id,
                        &m.to_rel_path,
                        before_json,
                        after_json
                    ])?;
                }
            }
        }
        drop(stmt);
        tx.commit()?;
    }

    let mut applied = 0usize;
    let mut failed = 0usize;
    let mut failures = Vec::new();
    let mut in_place_flac_writes = 0usize;

    for (seq, op) in plan.operations.iter().enumerate() {
        let exec_res: Result<()> = (|| {
            match op {
                BatchOperation::Tag(t) => {
                    let abs_path = config.resolve_rel_path(&t.rel_path)?;
                    let outcome = write_track_patch(&abs_path, &t.patch, write_opts)?;
                    if outcome.in_place {
                        in_place_flac_writes += 1;
                    }
                    let fs_meta = fs::metadata(&abs_path)?;
                    let (file_size, mtime_secs, mtime_nanos) = stat_tuple(&fs_meta);
                    db.update_track_metadata_and_stat(
                        t.track_id,
                        &t.after,
                        file_size,
                        mtime_secs,
                        mtime_nanos,
                    )?;
                    Ok(())
                }
                BatchOperation::Move(m) => {
                    safe_rename(config, &m.from_rel_path, &m.to_rel_path, CollisionPolicy::Error)?;
                    let in_staging = config.is_in_staging(&m.to_rel_path)
                        || config.is_in_duplicates_quarantine(&m.to_rel_path);
                    if let Err(db_err) = db.update_track_rel_path(m.track_id, &m.to_rel_path, in_staging) {
                        if let Err(undo_err) = safe_rename(
                            config,
                            &m.to_rel_path,
                            &m.from_rel_path,
                            CollisionPolicy::Error,
                        ) {
                            return Err(TagDeckError::Journal(format!(
                                "DB path update failed ({db_err}) and inverse rename '{}' -> '{}' also failed ({undo_err})",
                                m.to_rel_path, m.from_rel_path
                            )));
                        }
                        return Err(db_err);
                    }
                    Ok(())
                }
            }
        })();

        let (track_id, rel_path) = match op {
            BatchOperation::Tag(t) => (t.track_id, t.rel_path.clone()),
            BatchOperation::Move(m) => (m.track_id, m.to_rel_path.clone()),
        };

        match exec_res {
            Ok(()) => {
                applied += 1;
                db.conn().execute(
                    "UPDATE journal_entries SET status = 'applied', error_msg = NULL \
                     WHERE batch_id = ?1 AND seq = ?2",
                    params![&plan.id, seq as i64],
                )?;
            }
            Err(err) => {
                failed += 1;
                let msg = err.to_string();
                db.conn().execute(
                    "UPDATE journal_entries SET status = 'failed', error_msg = ?3 \
                     WHERE batch_id = ?1 AND seq = ?2",
                    params![&plan.id, seq as i64, &msg],
                )?;
                failures.push(OpFailure {
                    seq,
                    track_id: Some(track_id),
                    rel_path,
                    message: msg,
                });
            }
        }
    }

    let final_status = if failed == 0 {
        BatchStatus::Committed
    } else {
        BatchStatus::PartialFailure
    };
    db.conn().execute(
        "UPDATE journal_batches SET status = ?2, updated_at = ?3 WHERE id = ?1",
        params![&plan.id, final_status.as_str(), unix_now_secs()],
    )?;

    Ok(BatchCommitReport {
        batch_id: plan.id.clone(),
        status: final_status,
        applied,
        failed,
        failures,
        in_place_flac_writes,
    })
}

pub fn rollback_batch(
    db: &mut LibraryDb,
    config: &LibraryConfig,
    batch_id: &str,
    write_opts: &TagWriteOptions,
) -> Result<BatchRollbackReport> {
    let exists: Option<String> = db
        .conn()
        .query_row(
            "SELECT status FROM journal_batches WHERE id = ?1",
            params![batch_id],
            |r| r.get(0),
        )
        .ok();

    let status_str = exists.ok_or_else(|| {
        TagDeckError::Journal(format!("Journal batch '{batch_id}' not found"))
    })?;
    if status_str == BatchStatus::RolledBack.as_str() {
        return Err(TagDeckError::Journal(format!(
            "Journal batch '{batch_id}' was already rolled back"
        )));
    }

    struct AppliedEntry {
        id: i64,
        seq: i64,
        op_kind: String,
        track_id: Option<i64>,
        target_rel_path: String,
        before_json: String,
        after_json: String,
    }

    let entries: Vec<AppliedEntry> = {
        let mut stmt = db.conn().prepare(
            "SELECT id, seq, op_kind, track_id, target_rel_path, before_json, after_json \
             FROM journal_entries \
             WHERE batch_id = ?1 AND status = 'applied' \
             ORDER BY seq DESC",
        )?;
        let rows = stmt.query_map(params![batch_id], |row| {
            Ok(AppliedEntry {
                id: row.get(0)?,
                seq: row.get(1)?,
                op_kind: row.get(2)?,
                track_id: row.get(3)?,
                target_rel_path: row.get(4)?,
                before_json: row.get(5)?,
                after_json: row.get(6)?,
            })
        })?;
        let mut collected = Vec::new();
        for r in rows {
            collected.push(r?);
        }
        collected
    };

    let mut rolled_back = 0usize;
    let mut failed = 0usize;
    let mut failures = Vec::new();

    for entry in entries {
        let res: Result<()> = (|| {
            match entry.op_kind.as_str() {
                "tag" => {
                    let before: TagJournalPayload = serde_json::from_str(&entry.before_json)?;
                    let after: TagJournalPayload = serde_json::from_str(&entry.after_json)?;
                    let abs_path = config.resolve_rel_path(&before.rel_path)?;
                    let mut restore_patch =
                        TagPatch::from_full_metadata(&before.metadata, Some(&after.metadata));
                    if before.lyrics_touched {
                        restore_patch.lyrics = FieldPatch::from_option(&before.lyrics);
                    }
                    write_track_patch(&abs_path, &restore_patch, write_opts)?;
                    if let Some(tid) = entry.track_id {
                        let fs_meta = fs::metadata(&abs_path)?;
                        let (file_size, mtime_secs, mtime_nanos) = stat_tuple(&fs_meta);
                        db.update_track_metadata_and_stat(
                            tid,
                            &before.metadata,
                            file_size,
                            mtime_secs,
                            mtime_nanos,
                        )?;
                    }
                    Ok(())
                }
                "move" => {
                    let before: MoveJournalPayload = serde_json::from_str(&entry.before_json)?;
                    let after: MoveJournalPayload = serde_json::from_str(&entry.after_json)?;
                    safe_rename(config, &after.rel_path, &before.rel_path, CollisionPolicy::Error)?;
                    if let Some(tid) = entry.track_id {
                        db.update_track_rel_path(tid, &before.rel_path, before.in_staging)?;
                    }
                    Ok(())
                }
                other => Err(TagDeckError::Journal(format!(
                    "Unknown journal op_kind '{other}'"
                ))),
            }
        })();

        match res {
            Ok(()) => {
                rolled_back += 1;
                db.conn().execute(
                    "UPDATE journal_entries SET status = 'rolled_back', error_msg = NULL WHERE id = ?1",
                    params![entry.id],
                )?;
            }
            Err(err) => {
                failed += 1;
                let msg = err.to_string();
                db.conn().execute(
                    "UPDATE journal_entries SET error_msg = ?2 WHERE id = ?1",
                    params![entry.id, &msg],
                )?;
                failures.push(OpFailure {
                    seq: entry.seq as usize,
                    track_id: entry.track_id,
                    rel_path: entry.target_rel_path,
                    message: msg,
                });
            }
        }
    }

    if failed == 0 {
        db.conn().execute(
            "UPDATE journal_batches SET status = ?2, updated_at = ?3 WHERE id = ?1",
            params![batch_id, BatchStatus::RolledBack.as_str(), unix_now_secs()],
        )?;
    } else {
        db.conn().execute(
            "UPDATE journal_batches SET status = ?2, updated_at = ?3 WHERE id = ?1",
            params![batch_id, BatchStatus::PartialFailure.as_str(), unix_now_secs()],
        )?;
    }

    Ok(BatchRollbackReport {
        batch_id: batch_id.to_string(),
        rolled_back,
        failed,
        failures,
    })
}

pub fn list_journal_batches(db: &LibraryDb, limit: u32) -> Result<Vec<JournalBatchSummary>> {
    let mut stmt = db.conn().prepare(
        "SELECT b.id, b.kind, b.status, b.description, b.created_at, b.updated_at, \
                (SELECT COUNT(*) FROM journal_entries e WHERE e.batch_id = b.id) \
         FROM journal_batches b \
         ORDER BY b.created_at DESC, b.rowid DESC \
         LIMIT ?1",
    )?;
    let rows = stmt.query_map(params![limit as i64], |row| {
        Ok(JournalBatchSummary {
            id: row.get(0)?,
            kind: row.get(1)?,
            status: BatchStatus::from_db_str(&row.get::<_, String>(2)?),
            description: row.get(3)?,
            created_at: row.get(4)?,
            updated_at: row.get(5)?,
            entry_count: row.get::<_, i64>(6)? as u64,
        })
    })?;

    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

fn infer_batch_kind(ops: &[BatchOperation]) -> &'static str {
    let has_tag = ops.iter().any(|op| matches!(op, BatchOperation::Tag(_)));
    let has_move = ops.iter().any(|op| matches!(op, BatchOperation::Move(_)));
    match (has_tag, has_move) {
        (true, true) => "mixed",
        (true, false) => "tag",
        (false, true) => "move",
        (false, false) => "empty",
    }
}
