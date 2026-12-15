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

#[test]
fn duplicate_detection_and_quarantine_commit_and_rollback() {
    use tagdeck_core::{
        plan_quarantine_duplicates_batch, HygieneIssueKind, TrackQuery,
    };

    let dir = TempDir::new().unwrap();
    let flac_a = dir.path().join("Artist/Album/01 Song.flac");
    let mp3_a = dir.path().join("Artist/Album/01 Song.mp3");
    let flac_comp = dir.path().join("Compilations/Best Of/05 Song.flac");
    fs::create_dir_all(flac_a.parent().unwrap()).unwrap();
    fs::create_dir_all(flac_comp.parent().unwrap()).unwrap();
    fs::copy(fixture_path("padded.flac"), &flac_a).unwrap();
    fs::copy(fixture_path("sample.mp3"), &mp3_a).unwrap();
    fs::copy(fixture_path("padded.flac"), &flac_comp).unwrap();

    for (p, album) in [
        (&flac_a, "Original Album"),
        (&mp3_a, "Original Album"),
        (&flac_comp, "Best Of"),
    ] {
        write_track_patch(
            p,
            &TagPatch {
                artist: FieldPatch::Set("Same Artist".to_string()),
                album: FieldPatch::Set(album.to_string()),
                title: FieldPatch::Set("Same Song".to_string()),
                ..TagPatch::default()
            },
            &TagWriteOptions::default(),
        )
        .unwrap();
    }

    let mut db = LibraryDb::open_in_memory().unwrap();
    let cfg = LibraryConfig::new(dir.path());
    scan_library(&mut db, &cfg, &ScanOptions::default(), None::<fn(ScanProgress)>).unwrap();

    let summary = db.query_hygiene_summary(false).unwrap();
    assert_eq!(summary.same_album_duplicates, 2);
    assert_eq!(summary.cross_album_duplicates, 3);

    let same_album_tracks = db
        .query_tracks(&TrackQuery {
            hygiene_filter: Some(HygieneIssueKind::SameAlbumDuplicates),
            ..TrackQuery::default()
        })
        .unwrap();
    assert_eq!(same_album_tracks.len(), 2);

    let mp3_row = db
        .get_track_by_rel_path("Artist/Album/01 Song.mp3")
        .unwrap()
        .unwrap();
    let plan = plan_quarantine_duplicates_batch(
        &db,
        &cfg,
        &[mp3_row.id],
        "Quarantine duplicate MP3",
    )
    .unwrap();
    assert_eq!(plan.operations.len(), 1);
    assert!(plan.blocking_issues.is_empty());

    let commit_rep = commit_plan(&mut db, &cfg, &plan, &TagWriteOptions::default()).unwrap();
    assert_eq!(commit_rep.applied, 1);
    assert!(!mp3_a.exists());
    assert!(dir
        .path()
        .join(".tagdeck_duplicates/Artist/Album/01 Song.mp3")
        .exists());

    // Quarantined duplicate leaves both All Tracks and Staging Quarantine
    let summary_after = db.query_hygiene_summary(false).unwrap();
    assert_eq!(summary_after.same_album_duplicates, 0);
    assert_eq!(summary_after.cross_album_duplicates, 2);
    let staging_tracks = db
        .query_tracks(&TrackQuery {
            staging_only: true,
            ..TrackQuery::default()
        })
        .unwrap();
    assert!(staging_tracks.is_empty());

    // Rollback restores the file and counts cleanly
    let rb = rollback_batch(&mut db, &cfg, &plan.id, &TagWriteOptions::default()).unwrap();
    assert_eq!(rb.rolled_back, 1);
    assert!(mp3_a.exists());
    assert_eq!(
        db.query_hygiene_summary(false).unwrap().same_album_duplicates,
        2
    );
}

#[test]
fn keep_library_organized_appends_folder_move_and_rolls_back_atomically() {
    use tagdeck_core::{append_auto_organize_moves, SanitizeOptions};

    let dir = TempDir::new().unwrap();
    let bad_dir = dir.path().join(" Leading Artist/Album");
    fs::create_dir_all(&bad_dir).unwrap();
    let track_path = bad_dir.join("01 Prelude.flac");
    fs::copy(fixture_path("padded.flac"), &track_path).unwrap();

    write_track_patch(
        &track_path,
        &TagPatch {
            artist: FieldPatch::Set(" Leading Artist".to_string()),
            album_artist: FieldPatch::Set(" Leading Artist".to_string()),
            album: FieldPatch::Set("Album".to_string()),
            title: FieldPatch::Set("Prelude".to_string()),
            track_number: FieldPatch::Set(1),
            ..TagPatch::default()
        },
        &TagWriteOptions::default(),
    )
    .unwrap();

    let mut db = LibraryDb::open_in_memory().unwrap();
    let cfg = LibraryConfig::new(dir.path());
    scan_library(&mut db, &cfg, &ScanOptions::default(), None::<fn(ScanProgress)>).unwrap();

    let row = db
        .get_track_by_rel_path(" Leading Artist/Album/01 Prelude.flac")
        .unwrap()
        .unwrap();
    let mut plan = plan_clean_whitespace_batch(
        &db,
        &cfg,
        &[row.id],
        false,
        "Clean whitespace + organize",
    )
    .unwrap();
    append_auto_organize_moves(&db, &cfg, &mut plan, &SanitizeOptions::default()).unwrap();

    // Must contain both the Tag edit AND the Move to the clean folder
    assert_eq!(plan.operations.len(), 2);

    let commit_rep = commit_plan(&mut db, &cfg, &plan, &TagWriteOptions::default()).unwrap();
    assert_eq!(commit_rep.applied, 2);
    let clean_path = dir.path().join("Leading Artist/Album/01 - Prelude.flac");
    assert!(clean_path.exists(), "expected moved file at {}", clean_path.display());
    assert!(!track_path.exists());
    let (meta_after, _) = read_track(&clean_path).unwrap();
    assert_eq!(meta_after.artist.as_deref(), Some("Leading Artist"));

    // LIFO rollback moves file back first, then restores original leading-space tag
    let rb = rollback_batch(&mut db, &cfg, &plan.id, &TagWriteOptions::default()).unwrap();
    assert_eq!(rb.rolled_back, 2);
    assert!(track_path.exists());
    assert!(!clean_path.exists());
    let (meta_rb, _) = read_track(&track_path).unwrap();
    assert_eq!(meta_rb.artist.as_deref(), Some(" Leading Artist"));
}

#[test]
fn compilation_toggle_diffs_auto_organizes_and_rolls_back() {
    use tagdeck_core::journal::append_auto_organize_moves;
    use tagdeck_core::path_engine::SanitizeOptions;

    let dir = TempDir::new().unwrap();
    let orig_dir = dir.path().join("Sviatoslav Richter/100 Best Adagios");
    fs::create_dir_all(&orig_dir).unwrap();
    let orig_path = orig_dir.join("01 - Adagio.flac");
    fs::copy(fixture_path("padded.flac"), &orig_path).unwrap();

    write_track_patch(
        &orig_path,
        &TagPatch {
            artist: FieldPatch::Set("Sviatoslav Richter".to_string()),
            album_artist: FieldPatch::Set("Sviatoslav Richter".to_string()),
            album: FieldPatch::Set("100 Best Adagios".to_string()),
            title: FieldPatch::Set("Adagio".to_string()),
            track_number: FieldPatch::Set(1),
            ..TagPatch::default()
        },
        &TagWriteOptions::default(),
    )
    .unwrap();

    let mut db = LibraryDb::open_in_memory().unwrap();
    let cfg = LibraryConfig::new(dir.path());
    scan_library(&mut db, &cfg, &ScanOptions::default(), None::<fn(ScanProgress)>).unwrap();

    let row = db
        .get_track_by_rel_path("Sviatoslav Richter/100 Best Adagios/01 - Adagio.flac")
        .unwrap()
        .unwrap();
    assert!(!row.metadata.compilation);

    let mut plan = plan_tag_batch(
        &db,
        &cfg,
        &[row.id],
        &TagPatch {
            compilation: FieldPatch::Set(true),
            ..TagPatch::default()
        },
        "Mark as compilation",
    )
    .unwrap();
    append_auto_organize_moves(&db, &cfg, &mut plan, &SanitizeOptions::default()).unwrap();

    assert_eq!(plan.operations.len(), 2);
    let commit_rep = commit_plan(&mut db, &cfg, &plan, &TagWriteOptions::default()).unwrap();
    assert_eq!(commit_rep.applied, 2);

    let comp_path = dir.path().join("Compilations/100 Best Adagios/01 - Adagio.flac");
    assert!(comp_path.exists(), "expected file at {}", comp_path.display());
    assert!(!orig_path.exists());
    let (meta_after, _) = read_track(&comp_path).unwrap();
    assert!(meta_after.compilation);

    let rb = rollback_batch(&mut db, &cfg, &plan.id, &TagWriteOptions::default()).unwrap();
    assert_eq!(rb.rolled_back, 2);
    assert!(orig_path.exists());
    assert!(!comp_path.exists());
    let (meta_rb, _) = read_track(&orig_path).unwrap();
    assert!(!meta_rb.compilation);
}

#[test]
fn permanent_delete_refuses_main_library_track() {
    let dir = TempDir::new().unwrap();
    let cfg = LibraryConfig::new(dir.path());
    let mut db = LibraryDb::open(&dir.path().join("index.sqlite")).unwrap();

    let main_rel = "Artist/Album/01.flac";
    let main_abs = dir.path().join(main_rel);
    fs::create_dir_all(main_abs.parent().unwrap()).unwrap();
    fs::copy(fixture_path("padded.flac"), &main_abs).unwrap();

    scan_library(&mut db, &cfg, &ScanOptions::default(), None::<fn(ScanProgress)>).unwrap();
    let track = db.get_track_by_rel_path(main_rel).unwrap().unwrap();

    let err = tagdeck_core::journal::permanently_delete_staged_or_quarantined_tracks(
        &mut db,
        &cfg,
        &[track.id],
    )
    .unwrap_err();
    assert!(
        matches!(err, tagdeck_core::error::TagDeckError::PathSafety(_)),
        "expected PathSafety error, got {err:?}"
    );
    assert!(main_abs.exists());
    assert!(db.get_track_by_id(track.id).unwrap().is_some());
}

#[test]
fn permanent_delete_staging_prunes_empty_dirs_and_playlist() {
    let dir = TempDir::new().unwrap();
    let cfg = LibraryConfig::new(dir.path());
    let mut db = LibraryDb::open(&dir.path().join("index.sqlite")).unwrap();

    let batch_dir = dir.path().join(".tagdeck_staging/batch_01/CD 1");
    fs::create_dir_all(&batch_dir).unwrap();
    let f1 = batch_dir.join("01.flac");
    let f2 = batch_dir.join("02.flac");
    fs::copy(fixture_path("padded.flac"), &f1).unwrap();
    fs::copy(fixture_path("padded.flac"), &f2).unwrap();

    scan_library(&mut db, &cfg, &ScanOptions::default(), None::<fn(ScanProgress)>).unwrap();
    let t1 = db.get_track_by_rel_path(".tagdeck_staging/batch_01/CD 1/01.flac").unwrap().unwrap();
    let t2 = db.get_track_by_rel_path(".tagdeck_staging/batch_01/CD 1/02.flac").unwrap().unwrap();
    let pl_id = db.create_playlist("Staging Batch", true).unwrap();
    db.add_tracks_to_playlist(pl_id, &[t1.id, t2.id]).unwrap();

    let report = tagdeck_core::journal::permanently_delete_staged_or_quarantined_tracks(
        &mut db,
        &cfg,
        &[t1.id, t2.id],
    )
    .unwrap();
    assert_eq!(report.deleted_count, 2);
    assert_eq!(report.missing_on_disk, 0);
    assert_eq!(report.pruned_playlists, 1);
    assert!(!f1.exists());
    assert!(!f2.exists());
    assert!(!dir.path().join(".tagdeck_staging/batch_01").exists());
    assert!(dir.path().join(".tagdeck_staging").exists());
    assert!(db.list_playlists().unwrap().is_empty());
}

#[test]
fn permanent_delete_quarantine_removes_selected_only() {
    let dir = TempDir::new().unwrap();
    let cfg = LibraryConfig::new(dir.path());
    let mut db = LibraryDb::open(&dir.path().join("index.sqlite")).unwrap();

    let album_dir = dir.path().join("Artist/Album");
    fs::create_dir_all(&album_dir).unwrap();
    fs::copy(fixture_path("padded.flac"), album_dir.join("01.flac")).unwrap();
    fs::copy(fixture_path("padded.flac"), album_dir.join("02.flac")).unwrap();

    scan_library(&mut db, &cfg, &ScanOptions::default(), None::<fn(ScanProgress)>).unwrap();
    let t1 = db.get_track_by_rel_path("Artist/Album/01.flac").unwrap().unwrap();
    let t2 = db.get_track_by_rel_path("Artist/Album/02.flac").unwrap().unwrap();

    let q_plan = tagdeck_core::journal::plan_quarantine_duplicates_batch(
        &db,
        &cfg,
        &[t1.id, t2.id],
        "Quarantine two tracks",
    )
    .unwrap();
    commit_plan(&mut db, &cfg, &q_plan, &TagWriteOptions::default()).unwrap();

    let q1 = dir.path().join(".tagdeck_duplicates/Artist/Album/01.flac");
    let q2 = dir.path().join(".tagdeck_duplicates/Artist/Album/02.flac");
    assert!(q1.exists());
    assert!(q2.exists());

    let report = tagdeck_core::journal::permanently_delete_staged_or_quarantined_tracks(
        &mut db,
        &cfg,
        &[t1.id],
    )
    .unwrap();
    assert_eq!(report.deleted_count, 1);
    assert!(!q1.exists());
    assert!(q2.exists());
    assert!(db.get_track_by_id(t1.id).unwrap().is_none());
    assert!(db.get_track_by_id(t2.id).unwrap().is_some());
}

#[test]
fn lyrics_roundtrip_flac_and_mp3_with_undo() {
    let dir = TempDir::new().unwrap();
    let cfg = LibraryConfig::new(dir.path());
    let mut db = LibraryDb::open(&dir.path().join("index.sqlite")).unwrap();

    let flac_rel = "Artist/Album/01.flac";
    let mp3_rel = "Artist/Album/02.mp3";
    fs::create_dir_all(dir.path().join("Artist/Album")).unwrap();
    fs::copy(fixture_path("padded.flac"), dir.path().join(flac_rel)).unwrap();
    fs::copy(fixture_path("sample.mp3"), dir.path().join(mp3_rel)).unwrap();

    scan_library(&mut db, &cfg, &ScanOptions::default(), None::<fn(ScanProgress)>).unwrap();
    let t_flac = db.get_track_by_rel_path(flac_rel).unwrap().unwrap();
    let t_mp3 = db.get_track_by_rel_path(mp3_rel).unwrap().unwrap();

    let synced = "[00:01.00] First line\n[00:05.50] Second line";
    let patch = TagPatch {
        lyrics: FieldPatch::Set(synced.to_string()),
        ..TagPatch::default()
    };
    let plan = plan_tag_batch(&db, &cfg, &[t_flac.id, t_mp3.id], &patch, "Apply lyrics").unwrap();
    assert_eq!(plan.operations.len(), 2);

    let commit = commit_plan(&mut db, &cfg, &plan, &TagWriteOptions::default()).unwrap();
    assert_eq!(commit.applied, 2);

    assert_eq!(
        tagdeck_core::tagging::read_track_lyrics(&dir.path().join(flac_rel)).unwrap().as_deref(),
        Some(synced)
    );
    assert_eq!(
        tagdeck_core::tagging::read_track_lyrics(&dir.path().join(mp3_rel)).unwrap().as_deref(),
        Some(synced)
    );

    let rb = rollback_batch(&mut db, &cfg, &plan.id, &TagWriteOptions::default()).unwrap();
    assert_eq!(rb.rolled_back, 2);
    assert_eq!(
        tagdeck_core::tagging::read_track_lyrics(&dir.path().join(flac_rel)).unwrap(),
        None
    );
    assert_eq!(
        tagdeck_core::tagging::read_track_lyrics(&dir.path().join(mp3_rel)).unwrap(),
        None
    );
}
