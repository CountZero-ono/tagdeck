use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Instant, UNIX_EPOCH};

use rayon::prelude::*;
use walkdir::WalkDir;

use crate::db::{LibraryDb, UpsertTrackInput};
use crate::error::Result;
use crate::path_engine::LibraryConfig;
use crate::tagging::{is_supported_audio_extension, read_track};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanOptions {
    pub concurrency: usize,
    pub follow_symlinks: bool,
    pub include_staging: bool,
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self {
            concurrency: 4,
            follow_symlinks: false,
            include_staging: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanProgress {
    pub discovered: usize,
    pub processed: usize,
    pub unchanged: usize,
    pub added: usize,
    pub updated: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanError {
    pub rel_path: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanReport {
    pub scanned_files: usize,
    pub added: usize,
    pub updated: usize,
    pub unchanged: usize,
    pub removed: usize,
    pub files_opened: usize,
    pub errors: Vec<ScanError>,
    pub elapsed_ms: u64,
}

struct PendingScanFile {
    abs_path: PathBuf,
    rel_path: String,
    file_size: u64,
    mtime_secs: i64,
    mtime_nanos: u32,
    in_staging: bool,
    is_update: bool,
}

pub fn scan_library<F>(
    db: &mut LibraryDb,
    config: &LibraryConfig,
    opts: &ScanOptions,
    on_progress: Option<F>,
) -> Result<ScanReport>
where
    F: Fn(ScanProgress) + Sync,
{
    let started = Instant::now();
    let existing = db.load_scan_index()?;
    let mut seen_rel_paths = HashSet::with_capacity(existing.len());

    let mut scanned_files = 0usize;
    let mut unchanged = 0usize;
    let mut pending = Vec::new();

    if config.local_library_root.exists() {
        let walker = WalkDir::new(&config.local_library_root)
            .follow_links(opts.follow_symlinks)
            .into_iter()
            .filter_entry(|entry| {
                let name = entry.file_name().to_string_lossy();
                if entry.depth() == 0 {
                    return true;
                }
                if entry.file_type().is_dir() {
                    if name == config.staging_dir_name {
                        return opts.include_staging;
                    }
                    // Skip hidden directories (.git, .Trash, @eaDir, etc.) except staging
                    return !name.starts_with('.');
                }
                // Skip internal TagDeck atomic temp files
                !name.starts_with(".tagdeck_")
            });

        for entry_res in walker {
            let entry = match entry_res {
                Ok(e) => e,
                Err(_) => continue,
            };
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            let ext = match path.extension().and_then(|e| e.to_str()) {
                Some(e) if is_supported_audio_extension(e) => e,
                _ => continue,
            };
            let _ = ext;

            let rel_path = match config.to_rel_path(path) {
                Ok(r) => r,
                Err(_) => continue,
            };

            let meta = match entry.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            };
            let (file_size, mtime_secs, mtime_nanos) = stat_tuple(&meta);
            let in_staging = config.is_in_staging(&rel_path);

            scanned_files += 1;
            seen_rel_paths.insert(rel_path.clone());

            if let Some(prev) = existing.get(&rel_path) {
                if prev.file_size == file_size
                    && prev.mtime_secs == mtime_secs
                    && prev.mtime_nanos == mtime_nanos
                    && prev.in_staging == in_staging
                {
                    unchanged += 1;
                    continue;
                }
                pending.push(PendingScanFile {
                    abs_path: path.to_path_buf(),
                    rel_path,
                    file_size,
                    mtime_secs,
                    mtime_nanos,
                    in_staging,
                    is_update: true,
                });
            } else {
                pending.push(PendingScanFile {
                    abs_path: path.to_path_buf(),
                    rel_path,
                    file_size,
                    mtime_secs,
                    mtime_nanos,
                    in_staging,
                    is_update: false,
                });
            }
        }
    }

    let discovered = scanned_files;
    let processed_ctr = AtomicUsize::new(0);
    let added_ctr = AtomicUsize::new(0);
    let updated_ctr = AtomicUsize::new(0);

    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(opts.concurrency.max(1))
        .build()
        .map_err(|e| crate::error::TagDeckError::InvalidConfig(format!("Thread pool error: {e}")))?;

    let results: Vec<std::result::Result<(UpsertTrackInput, bool), ScanError>> = pool.install(|| {
        pending
            .into_par_iter()
            .map(|item| {
                let res = read_track(&item.abs_path).map(|(metadata, properties)| {
                    (
                        UpsertTrackInput {
                            rel_path: item.rel_path.clone(),
                            file_size: item.file_size,
                            mtime_secs: item.mtime_secs,
                            mtime_nanos: item.mtime_nanos,
                            in_staging: item.in_staging,
                            metadata,
                            properties,
                        },
                        item.is_update,
                    )
                });

                let done = processed_ctr.fetch_add(1, Ordering::Relaxed) + 1;
                match &res {
                    Ok((_, true)) => {
                        updated_ctr.fetch_add(1, Ordering::Relaxed);
                    }
                    Ok((_, false)) => {
                        added_ctr.fetch_add(1, Ordering::Relaxed);
                    }
                    Err(_) => {}
                }

                if let Some(ref cb) = on_progress {
                    cb(ScanProgress {
                        discovered,
                        processed: done,
                        unchanged,
                        added: added_ctr.load(Ordering::Relaxed),
                        updated: updated_ctr.load(Ordering::Relaxed),
                    });
                }

                res.map_err(|e| ScanError {
                    rel_path: item.rel_path,
                    message: e.to_string(),
                })
            })
            .collect()
    });

    let files_opened = results.len();
    let mut upserts = Vec::new();
    let mut errors = Vec::new();
    let mut added = 0usize;
    let mut updated = 0usize;

    for r in results {
        match r {
            Ok((input, is_update)) => {
                if is_update {
                    updated += 1;
                } else {
                    added += 1;
                }
                upserts.push(input);
            }
            Err(err) => errors.push(err),
        }
    }

    let removed_rel_paths: Vec<String> = existing
        .keys()
        .filter(|rel| !seen_rel_paths.contains(*rel))
        .cloned()
        .collect();
    let removed = removed_rel_paths.len();

    db.apply_scan_delta(&upserts, &removed_rel_paths)?;

    Ok(ScanReport {
        scanned_files,
        added,
        updated,
        unchanged,
        removed,
        files_opened,
        errors,
        elapsed_ms: started.elapsed().as_millis() as u64,
    })
}

pub(crate) fn stat_tuple(meta: &fs::Metadata) -> (u64, i64, u32) {
    let size = meta.len();
    match meta.modified() {
        Ok(modified) => match modified.duration_since(UNIX_EPOCH) {
            Ok(d) => (size, d.as_secs() as i64, d.subsec_nanos()),
            Err(e) => {
                let d = e.duration();
                (size, -(d.as_secs() as i64), d.subsec_nanos())
            }
        },
        Err(_) => (size, 0, 0),
    }
}
