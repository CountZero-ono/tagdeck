use std::fs;
use std::path::{Path, PathBuf};

use tempfile::TempDir;

use tagdeck_core::db::LibraryDb;
use tagdeck_core::journal::{
    commit_plan, list_journal_batches, plan_clean_whitespace_batch, plan_move_batch,
    plan_tag_batch, plan_trim_whitespace_batch, rollback_batch, BatchStatus,
};
use tagdeck_core::model::{FieldPatch, TagPatch};
use tagdeck_core::path_engine::LibraryConfig;
use tagdeck_core::scanner::{scan_library, ScanOptions, ScanProgress};
use tagdeck_core::tagging::{read_track, write_track_patch, TagWriteOptions};

fn fixture_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

#[test]
fn dry_run_commit_and_lifo_rollback_for_tags_and_moves() {
    let dir = TempDir::new().unwrap();
    let cfg = LibraryConfig::new(dir.path());
    let mut db = LibraryDb::open(&dir.path().join("index.sqlite")).unwrap();

    fs::create_dir_all(dir.path().join(".tagdeck_staging")).unwrap();
    let flac_rel = ".tagdeck_staging/01.flac";
    let mp3_rel = ".tagdeck_staging/02.mp3";
    fs::copy(fixture_path("padded.flac"), dir.path().join(flac_rel)).unwrap();
    fs::copy(fixture_path("sample.mp3"), dir.path().join(mp3_rel)).unwrap();

    write_track_patch(
        &dir.path().join(flac_rel),
        &TagPatch {
            title: FieldPatch::Set("Original FLAC Title".to_string()),
            composer: FieldPatch::Set("Original Composer".to_string()),
            ..TagPatch::default()
        },
        &TagWriteOptions::default(),
    )
    .unwrap();

    scan_library(&mut db, &cfg, &ScanOptions::default(), None::<fn(ScanProgress)>).unwrap();
    let t1 = db.get_track_by_rel_path(flac_rel).unwrap().unwrap();
    let t2 = db.get_track_by_rel_path(mp3_rel).unwrap().unwrap();

    // 1. Dry-run tag plan must not modify disk or DB
    let tag_patch = TagPatch {
        composer: FieldPatch::Set("Johann Sebastian Bach".to_string()),
        disc_subtitle: FieldPatch::Set("Disc 1".to_string()),
        ..TagPatch::default()
    };
    let tag_plan = plan_tag_batch(
        &db,
        &cfg,
        &[t1.id, t2.id],
        &tag_patch,
        "Bulk set classical composer",
    )
    .unwrap();
    assert_eq!(tag_plan.operations.len(), 2);
    assert_eq!(
        read_track(&dir.path().join(flac_rel)).unwrap().0.composer.as_deref(),
        Some("Original Composer")
    );

    // 2. Commit tag plan
    let commit_rep = commit_plan(&mut db, &cfg, &tag_plan, &TagWriteOptions::default()).unwrap();
    assert_eq!(commit_rep.status, BatchStatus::Committed);
    assert_eq!(commit_rep.applied, 2);
    assert_eq!(commit_rep.in_place_flac_writes, 1);
    assert_eq!(
        read_track(&dir.path().join(flac_rel)).unwrap().0.composer.as_deref(),
        Some("Johann Sebastian Bach")
    );
    assert_eq!(
        db.get_track_by_id(t2.id).unwrap().unwrap().metadata.disc_subtitle.as_deref(),
        Some("Disc 1")
    );

    // 3. Rollback tag plan
    let rb_rep = rollback_batch(&mut db, &cfg, &tag_plan.id, &TagWriteOptions::default()).unwrap();
    assert_eq!(rb_rep.rolled_back, 2);
    assert_eq!(rb_rep.failed, 0);
    assert_eq!(
        read_track(&dir.path().join(flac_rel)).unwrap().0.composer.as_deref(),
        Some("Original Composer")
    );
    assert_eq!(
        read_track(&dir.path().join(mp3_rel)).unwrap().0.composer,
        None
    );
    assert_eq!(
        db.get_track_by_id(t1.id).unwrap().unwrap().metadata.disc_subtitle,
        None
    );

    // 4. Move plan (including case-only rename) -> commit -> rollback
    let move_plan = plan_move_batch(
        &db,
        &cfg,
        &[
            (t1.id, "Bach/Goldberg/01 - Aria.flac".to_string()),
            (t2.id, ".tagdeck_staging/02.MP3".to_string()),
        ],
        "Auto-file + case rename",
    )
    .unwrap();
    assert_eq!(move_plan.operations.len(), 2);

    let move_commit = commit_plan(&mut db, &cfg, &move_plan, &TagWriteOptions::default()).unwrap();
    assert_eq!(move_commit.status, BatchStatus::Committed);
    assert!(dir.path().join("Bach/Goldberg/01 - Aria.flac").exists());
    assert!(!db.get_track_by_id(t1.id).unwrap().unwrap().in_staging);

    let move_rb = rollback_batch(&mut db, &cfg, &move_plan.id, &TagWriteOptions::default()).unwrap();
    assert_eq!(move_rb.rolled_back, 2);
    assert!(dir.path().join(flac_rel).exists());
    assert!(dir.path().join(mp3_rel).exists());
    assert!(db.get_track_by_id(t1.id).unwrap().unwrap().in_staging);

    let batches = list_journal_batches(&db, 10).unwrap();
    assert_eq!(batches.len(), 2);
    assert!(batches.iter().all(|b| b.status == BatchStatus::RolledBack));
}

#[test]
fn partial_failure_commit_can_still_be_rolled_back_cleanly() {
    let dir = TempDir::new().unwrap();
    let cfg = LibraryConfig::new(dir.path());
    let mut db = LibraryDb::open(&dir.path().join("index.sqlite")).unwrap();

    fs::copy(fixture_path("padded.flac"), dir.path().join("a.flac")).unwrap();
    fs::copy(fixture_path("sample.mp3"), dir.path().join("b.mp3")).unwrap();
    scan_library(&mut db, &cfg, &ScanOptions::default(), None::<fn(ScanProgress)>).unwrap();

    let a = db.get_track_by_rel_path("a.flac").unwrap().unwrap();
    let b = db.get_track_by_rel_path("b.mp3").unwrap().unwrap();

    let plan = plan_tag_batch(
        &db,
        &cfg,
        &[a.id, b.id],
        &TagPatch {
            composer: FieldPatch::Set("Test Composer".to_string()),
            ..TagPatch::default()
        },
        "Partial failure test",
    )
    .unwrap();

    // Remove second file after planning to trigger partial failure during commit
    fs::remove_file(dir.path().join("b.mp3")).unwrap();

    let rep = commit_plan(&mut db, &cfg, &plan, &TagWriteOptions::default()).unwrap();
    assert_eq!(rep.status, BatchStatus::PartialFailure);
    assert_eq!(rep.applied, 1);
    assert_eq!(rep.failed, 1);
    assert_eq!(
        read_track(&dir.path().join("a.flac")).unwrap().0.composer.as_deref(),
        Some("Test Composer")
    );

    // Rollback must cleanly revert the 1 applied entry
    let rb = rollback_batch(&mut db, &cfg, &plan.id, &TagWriteOptions::default()).unwrap();
    assert_eq!(rb.rolled_back, 1);
    assert_eq!(rb.failed, 0);
    assert_eq!(read_track(&dir.path().join("a.flac")).unwrap().0.composer, None);
}

#[test]
fn trim_whitespace_batch_commits_inplace_flac_and_rolls_back_exact_spaces() {
    let dir = TempDir::new().unwrap();
    let cfg = LibraryConfig::new(dir.path());
    let mut db = LibraryDb::open(&dir.path().join("index.sqlite")).unwrap();

    fs::copy(fixture_path("padded.flac"), dir.path().join("dirty.flac")).unwrap();
    write_track_patch(
        &dir.path().join("dirty.flac"),
        &TagPatch {
            artist: FieldPatch::Set(" Pete Rodriguez ".to_string()),
            album: FieldPatch::Set("  Chef".to_string()),
            ..TagPatch::default()
        },
        &TagWriteOptions::default(),
    )
    .unwrap();

    scan_library(&mut db, &cfg, &ScanOptions::default(), None::<fn(ScanProgress)>).unwrap();
    let dirty_ids = db.list_whitespace_dirty_track_ids(true).unwrap();
    assert_eq!(dirty_ids.len(), 1);

    let plan = plan_trim_whitespace_batch(&db, &cfg, &dirty_ids, "Trim spaces").unwrap();
    assert_eq!(plan.operations.len(), 1);

    let commit = commit_plan(&mut db, &cfg, &plan, &TagWriteOptions::default()).unwrap();
    assert_eq!(commit.applied, 1);
    assert_eq!(commit.in_place_flac_writes, 1);

    let cleaned = read_track(&dir.path().join("dirty.flac")).unwrap().0;
    assert_eq!(cleaned.artist.as_deref(), Some("Pete Rodriguez"));
    assert_eq!(cleaned.album.as_deref(), Some("Chef"));
    assert!(db.list_whitespace_dirty_track_ids(true).unwrap().is_empty());

    let rb = rollback_batch(&mut db, &cfg, &plan.id, &TagWriteOptions::default()).unwrap();
    assert_eq!(rb.rolled_back, 1);
    let restored = read_track(&dir.path().join("dirty.flac")).unwrap().0;
    assert_eq!(restored.artist.as_deref(), Some(" Pete Rodriguez "));
    assert_eq!(restored.album.as_deref(), Some("  Chef"));
}

#[test]
fn clean_whitespace_batch_collapses_double_spaces_and_rolls_back() {
    let dir = TempDir::new().unwrap();
    let cfg = LibraryConfig::new(dir.path());
    let mut db = LibraryDb::open(&dir.path().join("index.sqlite")).unwrap();

    fs::copy(fixture_path("padded.flac"), dir.path().join("dbl.flac")).unwrap();
    write_track_patch(
        &dir.path().join("dbl.flac"),
        &TagPatch {
            title: FieldPatch::Set("  I Like  It   Like That ".to_string()),
            artist: FieldPatch::Set("Pete  Rodriguez".to_string()),
            ..TagPatch::default()
        },
        &TagWriteOptions::default(),
    )
    .unwrap();

    scan_library(&mut db, &cfg, &ScanOptions::default(), None::<fn(ScanProgress)>).unwrap();
    let dirty_ids = db.list_double_space_track_ids(true).unwrap();
    assert_eq!(dirty_ids.len(), 1);

    let plan = plan_clean_whitespace_batch(
        &db,
        &cfg,
        &dirty_ids,
        true,
        "Clean double spaces",
    )
    .unwrap();
    assert_eq!(plan.operations.len(), 1);

    let commit = commit_plan(&mut db, &cfg, &plan, &TagWriteOptions::default()).unwrap();
    assert_eq!(commit.applied, 1);
    assert_eq!(commit.in_place_flac_writes, 1);

    let cleaned = read_track(&dir.path().join("dbl.flac")).unwrap().0;
    assert_eq!(cleaned.title.as_deref(), Some("I Like It Like That"));
    assert_eq!(cleaned.artist.as_deref(), Some("Pete Rodriguez"));
    assert!(db.list_double_space_track_ids(true).unwrap().is_empty());

    let rb = rollback_batch(&mut db, &cfg, &plan.id, &TagWriteOptions::default()).unwrap();
    assert_eq!(rb.rolled_back, 1);
    let restored = read_track(&dir.path().join("dbl.flac")).unwrap().0;
    assert_eq!(restored.title.as_deref(), Some("  I Like  It   Like That "));
    assert_eq!(restored.artist.as_deref(), Some("Pete  Rodriguez"));

    // Verify missing file is skipped as a warning instead of aborting the batch
    fs::copy(fixture_path("padded.flac"), dir.path().join("vanished.flac")).unwrap();
    write_track_patch(
        &dir.path().join("vanished.flac"),
        &TagPatch {
            artist: FieldPatch::Set(" Ghost".to_string()),
            ..TagPatch::default()
        },
        &TagWriteOptions::default(),
    )
    .unwrap();
    scan_library(&mut db, &cfg, &ScanOptions::default(), None::<fn(ScanProgress)>).unwrap();
    let dbl_track = db.get_track_by_rel_path("dbl.flac").unwrap().unwrap();
    let vanished_track = db.get_track_by_rel_path("vanished.flac").unwrap().unwrap();
    fs::remove_file(dir.path().join("vanished.flac")).unwrap();

    let partial_plan = plan_clean_whitespace_batch(
        &db,
        &cfg,
        &[vanished_track.id, dbl_track.id],
        true,
        "Partial missing file tolerance",
    )
    .unwrap();
    assert_eq!(partial_plan.operations.len(), 1);
    assert!(partial_plan
        .warnings
        .iter()
        .any(|w| w.contains("vanished.flac")));
}
