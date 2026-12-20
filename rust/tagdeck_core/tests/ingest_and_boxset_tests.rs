use std::fs;
use std::path::{Path, PathBuf};

use tempfile::TempDir;

use tagdeck_core::db::LibraryDb;
use tagdeck_core::error::TagDeckError;
use tagdeck_core::ingest::{ingest_paths_to_staging, scan_watch_folder_to_staging};
use tagdeck_core::journal::{
    commit_plan, plan_auto_file_batch, plan_box_set_batch, rollback_batch, BatchOperation,
    BoxSetBatchSpec, BoxSetDiscSpec,
};
use tagdeck_core::model::{FieldPatch, TagPatch};
use tagdeck_core::path_engine::{LibraryConfig, SanitizeOptions};
use tagdeck_core::tagging::{read_track, write_track_patch, TagWriteOptions};

fn fixture_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn seed_external(root: &Path, rel: &str, fixture: &str, patch: TagPatch) {
    let abs = root.join(rel);
    if let Some(parent) = abs.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::copy(fixture_path(fixture), &abs).unwrap();
    write_track_patch(&abs, &patch, &TagWriteOptions::default()).unwrap();
}

#[test]
fn staging_ingest_preserves_hierarchy_rejects_self_and_deletes_playlist_safely() {
    let lib_dir = TempDir::new().unwrap();
    let drop_dir = TempDir::new().unwrap();
    let cfg = LibraryConfig::new(lib_dir.path());
    let mut db = LibraryDb::open(&lib_dir.path().join("index.sqlite")).unwrap();

    let album_src = drop_dir.path().join("Karajan: Mahler Box");
    seed_external(
        &album_src,
        "CD 1 - Symphony No. 5/01.flac",
        "padded.flac",
        TagPatch {
            title: FieldPatch::Set("Trauermarsch".to_string()),
            artist: FieldPatch::Set("Berliner Philharmoniker".to_string()),
            composer: FieldPatch::Set("Gustav Mahler".to_string()),
            track_number: FieldPatch::Set(1),
            ..TagPatch::default()
        },
    );
    seed_external(
        &album_src,
        "CD 2 - Symphony No. 6/01.flac",
        "padded.flac",
        TagPatch {
            title: FieldPatch::Set("Allegro energico".to_string()),
            artist: FieldPatch::Set("Berliner Philharmoniker".to_string()),
            composer: FieldPatch::Set("Gustav Mahler".to_string()),
            track_number: FieldPatch::Set(1),
            ..TagPatch::default()
        },
    );

    let report =
        ingest_paths_to_staging(&mut db, &cfg, std::slice::from_ref(&album_src), None).unwrap();
    assert_eq!(report.imported_count, 2);
    assert!(report.errors.is_empty());
    let pid = report.playlist_id.expect("staging playlist created");
    assert_eq!(
        report.playlist_name.as_deref(),
        Some("Karajan: Mahler Box")
    );

    let track_ids = db.get_playlist_track_ids(pid).unwrap();
    assert_eq!(track_ids.len(), 2);

    let t1 = db.get_track_by_id(track_ids[0]).unwrap().unwrap();
    let t2 = db.get_track_by_id(track_ids[1]).unwrap().unwrap();
    assert!(t1.in_staging);
    assert!(t2.in_staging);
    assert!(t1.rel_path.starts_with(".tagdeck_staging/"));
    assert!(t1.rel_path.contains("CD 1 - Symphony No. 5/01.flac"));
    assert!(t2.rel_path.contains("CD 2 - Symphony No. 6/01.flac"));

    // Reject self-ingest from inside library root / .tagdeck_staging
    let self_err =
        ingest_paths_to_staging(&mut db, &cfg, &[cfg.staging_root()], None).unwrap_err();
    assert!(matches!(self_err, TagDeckError::PathSafety(_)));

    // Deleting staging playlist removes only playlist row, keeping staged tracks & files
    db.delete_playlist(pid).unwrap();
    assert!(db.get_track_by_id(t1.id).unwrap().is_some());
    assert!(cfg.resolve_rel_path(&t1.rel_path).unwrap().exists());
}

#[test]
fn watch_folder_imports_delta_only_and_never_deletes_sources() {
    let lib_dir = TempDir::new().unwrap();
    let watch_dir = TempDir::new().unwrap();
    let cfg = LibraryConfig::new(lib_dir.path());
    let mut db = LibraryDb::open(&lib_dir.path().join("index.sqlite")).unwrap();

    seed_external(
        watch_dir.path(),
        "NewArrival/01.flac",
        "padded.flac",
        TagPatch {
            title: FieldPatch::Set("Watch Track 1".to_string()),
            ..TagPatch::default()
        },
    );

    let rep1 = scan_watch_folder_to_staging(&mut db, &cfg, watch_dir.path()).unwrap();
    assert_eq!(rep1.imported_count, 1);
    assert_eq!(rep1.skipped_count, 0);
    assert_eq!(rep1.playlist_name.as_deref(), Some("NewArrival"));
    assert!(watch_dir.path().join("NewArrival/01.flac").exists());

    // Immediate re-scan skips already-imported file
    let rep2 = scan_watch_folder_to_staging(&mut db, &cfg, watch_dir.path()).unwrap();
    assert_eq!(rep2.imported_count, 0);
    assert_eq!(rep2.skipped_count, 1);
    assert!(rep2.playlist_id.is_none());

    // Adding a second file imports only the new delta
    seed_external(
        watch_dir.path(),
        "NewArrival/02.mp3",
        "sample.mp3",
        TagPatch {
            title: FieldPatch::Set("Watch Track 2".to_string()),
            ..TagPatch::default()
        },
    );
    let rep3 = scan_watch_folder_to_staging(&mut db, &cfg, watch_dir.path()).unwrap();
    assert_eq!(rep3.imported_count, 1);
    assert_eq!(rep3.skipped_count, 1);
    assert!(watch_dir.path().join("NewArrival/02.mp3").exists());
}

#[test]
fn box_set_and_auto_file_move_out_of_staging_and_rollback_cleanly() {
    let lib_dir = TempDir::new().unwrap();
    let drop_dir = TempDir::new().unwrap();
    let cfg = LibraryConfig::new(lib_dir.path());
    let mut db = LibraryDb::open(&lib_dir.path().join("index.sqlite")).unwrap();

    let src = drop_dir.path().join("Gould Bach Box");
    seed_external(
        &src,
        "CD 1/01.flac",
        "padded.flac",
        TagPatch {
            title: FieldPatch::Set("Aria".to_string()),
            artist: FieldPatch::Set("Glenn Gould".to_string()),
            composer: FieldPatch::Set("J.S. Bach".to_string()),
            track_number: FieldPatch::Set(1),
            ..TagPatch::default()
        },
    );
    seed_external(
        &src,
        "CD 2/01.flac",
        "padded.flac",
        TagPatch {
            title: FieldPatch::Set("Partita No. 1: Praeludium".to_string()),
            artist: FieldPatch::Set("Glenn Gould".to_string()),
            composer: FieldPatch::Set("Johann Sebastian Bach".to_string()),
            track_number: FieldPatch::Set(1),
            ..TagPatch::default()
        },
    );

    let ingest = ingest_paths_to_staging(&mut db, &cfg, &[src], None).unwrap();
    let pid = ingest.playlist_id.unwrap();
    let ids = db.get_playlist_track_ids(pid).unwrap();

    // Box Set batch: leaves composer untouched (None -> Keep) while setting box fields + discs
    let box_plan = plan_box_set_batch(
        &db,
        &cfg,
        &BoxSetBatchSpec {
            box_title: "Glenn Gould: The Complete Bach".to_string(),
            grouping: Some("Sony Classical Box".to_string()),
            album_artist: Some("Glenn Gould".to_string()),
            composer: None,
            conductor: None,
            orchestra: None,
            genre: Some("Classical".to_string()),
            label: Some("Sony Classical".to_string()),
            catalog_number: Some("88697".to_string()),
            year: Some(2012),
            total_discs: 2,
            discs: vec![
                BoxSetDiscSpec {
                    disc_number: 1,
                    disc_subtitle: Some("Goldberg Variations".to_string()),
                    track_ids: vec![ids[0]],
                    set_total_tracks: true,
                },
                BoxSetDiscSpec {
                    disc_number: 2,
                    disc_subtitle: Some("Partitas".to_string()),
                    track_ids: vec![ids[1]],
                    set_total_tracks: true,
                },
            ],
            description: "Box Set Wizard".to_string(),
        },
    )
    .unwrap();
    assert_eq!(box_plan.operations.len(), 2);

    let box_commit = commit_plan(&mut db, &cfg, &box_plan, &TagWriteOptions::default()).unwrap();
    assert_eq!(box_commit.applied, 2);

    let d1 = db.get_track_by_id(ids[0]).unwrap().unwrap();
    let d2 = db.get_track_by_id(ids[1]).unwrap().unwrap();
    assert_eq!(
        d1.metadata.composer.as_deref(),
        Some("J.S. Bach"),
        "blank optional box fields must Keep existing per-track composer"
    );
    assert_eq!(
        d2.metadata.composer.as_deref(),
        Some("Johann Sebastian Bach")
    );
    assert_eq!(d1.metadata.disc_subtitle.as_deref(), Some("Goldberg Variations"));
    assert_eq!(d2.metadata.disc_number, Some(2));
    assert_eq!(d2.metadata.total_discs, Some(2));
    assert_eq!(d2.metadata.grouping.as_deref(), Some("Sony Classical Box"));

    // Auto-file moves both tracks atomically out of .tagdeck_staging
    let move_plan = plan_auto_file_batch(
        &db,
        &cfg,
        &ids,
        &SanitizeOptions::default(),
        "Auto-file Box Set",
    )
    .unwrap();
    assert!(move_plan.blocking_issues.is_empty());
    assert_eq!(move_plan.operations.len(), 2);
    if let BatchOperation::Move(ref m) = move_plan.operations[0] {
        assert_eq!(
            m.to_rel_path,
            "Glenn Gould/Glenn Gould - The Complete Bach/1-01 - Aria.flac"
        );
    } else {
        panic!("expected move op");
    }

    let move_commit = commit_plan(&mut db, &cfg, &move_plan, &TagWriteOptions::default()).unwrap();
    assert_eq!(move_commit.applied, 2);

    let filed_1 = db.get_track_by_id(ids[0]).unwrap().unwrap();
    assert!(!filed_1.in_staging);
    assert!(cfg.resolve_rel_path(&filed_1.rel_path).unwrap().exists());
    assert_eq!(
        read_track(&cfg.resolve_rel_path(&filed_1.rel_path).unwrap())
            .unwrap()
            .0
            .grouping
            .as_deref(),
        Some("Sony Classical Box")
    );

    // Rollback auto-file restores path + in_staging = true; rollback box set restores tags
    let rb_move = rollback_batch(&mut db, &cfg, &move_plan.id, &TagWriteOptions::default()).unwrap();
    assert_eq!(rb_move.rolled_back, 2);
    let back_1 = db.get_track_by_id(ids[0]).unwrap().unwrap();
    assert!(back_1.in_staging);
    assert!(back_1.rel_path.starts_with(".tagdeck_staging/"));

    let rb_box = rollback_batch(&mut db, &cfg, &box_plan.id, &TagWriteOptions::default()).unwrap();
    assert_eq!(rb_box.rolled_back, 2);
    let untagged_1 = db.get_track_by_id(ids[0]).unwrap().unwrap();
    assert_eq!(untagged_1.metadata.album.as_deref(), Some("Sample Album"));
    assert_eq!(untagged_1.metadata.disc_subtitle, None);
}

#[test]
fn auto_file_collects_all_collisions_and_refuses_blocked_commit() {
    let lib_dir = TempDir::new().unwrap();
    let drop_dir = TempDir::new().unwrap();
    let cfg = LibraryConfig::new(lib_dir.path());
    let mut db = LibraryDb::open(&lib_dir.path().join("index.sqlite")).unwrap();

    // Existing filed track at target destination
    let pre_existing = lib_dir.path().join("Artist/Album/01 - Track.flac");
    fs::create_dir_all(pre_existing.parent().unwrap()).unwrap();
    fs::copy(fixture_path("padded.flac"), &pre_existing).unwrap();

    let src = drop_dir.path().join("Dupes");
    for name in ["a.flac", "b.flac", "c.flac"] {
        seed_external(
            &src,
            name,
            "padded.flac",
            TagPatch {
                title: FieldPatch::Set(if name == "a.flac" {
                    "Track".to_string()
                } else {
                    "Duplicate".to_string()
                }),
                artist: FieldPatch::Set("Artist".to_string()),
                album: FieldPatch::Set("Album".to_string()),
                track_number: FieldPatch::Set(1),
                ..TagPatch::default()
            },
        );
    }

    let ingest = ingest_paths_to_staging(&mut db, &cfg, &[src], None).unwrap();
    let ids = db.get_playlist_track_ids(ingest.playlist_id.unwrap()).unwrap();

    let plan = plan_auto_file_batch(
        &db,
        &cfg,
        &ids,
        &SanitizeOptions::default(),
        "Colliding batch",
    )
    .unwrap();
    assert_eq!(
        plan.blocking_issues.len(),
        2,
        "should collect both on-disk collision (a) and intra-batch collision (c): {:?}",
        plan.blocking_issues
    );
    assert_eq!(plan.operations.len(), 1);

    let err = commit_plan(&mut db, &cfg, &plan, &TagWriteOptions::default()).unwrap_err();
    assert!(matches!(err, TagDeckError::Journal(_)));
}

#[test]
fn precheck_detects_duplicate_album_folder_and_tracks() {
    let lib_dir = TempDir::new().unwrap();
    let drop_dir = TempDir::new().unwrap();
    let cfg = LibraryConfig::new(lib_dir.path());
    let mut db = LibraryDb::open(&lib_dir.path().join("index.sqlite")).unwrap();

    // Seed 2 existing tracks in library under Miles Davis/Kind of Blue
    seed_external(
        lib_dir.path(),
        "Miles Davis/Kind of Blue/01 - So What.flac",
        "padded.flac",
        TagPatch {
            artist: FieldPatch::Set("Miles Davis".to_string()),
            album: FieldPatch::Set("Kind of Blue".to_string()),
            title: FieldPatch::Set("So What".to_string()),
            ..TagPatch::default()
        },
    );
    seed_external(
        lib_dir.path(),
        "Miles Davis/Kind of Blue/02 - Freddie Freeloader.flac",
        "padded.flac",
        TagPatch {
            artist: FieldPatch::Set("Miles Davis".to_string()),
            album: FieldPatch::Set("Kind of Blue".to_string()),
            title: FieldPatch::Set("Freddie Freeloader".to_string()),
            ..TagPatch::default()
        },
    );
    tagdeck_core::scanner::scan_library(
        &mut db,
        &cfg,
        &tagdeck_core::scanner::ScanOptions::default(),
        None::<fn(tagdeck_core::scanner::ScanProgress)>,
    )
    .unwrap();

    // Drop folder containing the 2 duplicates + 1 new track
    let incoming = drop_dir.path().join("Kind of Blue");
    seed_external(
        &incoming,
        "01 - So What.flac",
        "padded.flac",
        TagPatch {
            artist: FieldPatch::Set("Miles Davis".to_string()),
            album: FieldPatch::Set("Kind of Blue".to_string()),
            title: FieldPatch::Set("So What".to_string()),
            ..TagPatch::default()
        },
    );
    seed_external(
        &incoming,
        "02 - Freddie Freeloader.flac",
        "padded.flac",
        TagPatch {
            artist: FieldPatch::Set("Miles Davis".to_string()),
            album: FieldPatch::Set("Kind of Blue".to_string()),
            title: FieldPatch::Set("Freddie Freeloader".to_string()),
            ..TagPatch::default()
        },
    );
    seed_external(
        &incoming,
        "03 - Blue in Green.flac",
        "padded.flac",
        TagPatch {
            artist: FieldPatch::Set("Miles Davis".to_string()),
            album: FieldPatch::Set("Kind of Blue".to_string()),
            title: FieldPatch::Set("Blue in Green".to_string()),
            ..TagPatch::default()
        },
    );

    let report = tagdeck_core::ingest::inspect_ingest_candidates(
        &db,
        &cfg,
        std::slice::from_ref(&incoming),
        &tagdeck_core::ingest::IngestOptions::default(),
    )
    .unwrap();
    assert_eq!(report.total_candidates, 3);
    assert_eq!(report.duplicate_matches.len(), 2);
    assert_eq!(report.new_candidates, 1);
    assert!(!report.matching_folders.is_empty());

    // Skip Existing imports only the 1 new track
    let skip_set: std::collections::HashSet<PathBuf> = report
        .duplicate_matches
        .iter()
        .map(|m| PathBuf::from(&m.source_path))
        .collect();
    let ingest_rep = tagdeck_core::ingest::ingest_paths_to_staging_with_options(
        &mut db,
        &cfg,
        std::slice::from_ref(&incoming),
        None,
        &tagdeck_core::ingest::IngestOptions {
            skip_source_paths: skip_set,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(ingest_rep.imported_count, 1);
    assert_eq!(ingest_rep.skipped_count, 2);
}

#[test]
fn ingest_move_sources_removes_audio_and_keeps_non_audio() {
    let lib_dir = TempDir::new().unwrap();
    let drop_dir = TempDir::new().unwrap();
    let cfg = LibraryConfig::new(lib_dir.path());
    let mut db = LibraryDb::open(&lib_dir.path().join("index.sqlite")).unwrap();

    let album_src = drop_dir.path().join("Move Album");
    seed_external(
        &album_src,
        "01.flac",
        "padded.flac",
        TagPatch {
            title: FieldPatch::Set("Track 1".to_string()),
            ..TagPatch::default()
        },
    );
    seed_external(
        &album_src,
        "02.flac",
        "padded.flac",
        TagPatch {
            title: FieldPatch::Set("Track 2".to_string()),
            ..TagPatch::default()
        },
    );
    let log_file = album_src.join("riplog.log");
    fs::write(&log_file, b"EAC extraction log").unwrap();

    let rep = tagdeck_core::ingest::ingest_paths_to_staging_with_options(
        &mut db,
        &cfg,
        std::slice::from_ref(&album_src),
        None,
        &tagdeck_core::ingest::IngestOptions {
            move_sources: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(rep.imported_count, 2);
    assert!(!album_src.join("01.flac").exists());
    assert!(!album_src.join("02.flac").exists());
    assert!(log_file.exists(), "non-audio file must be preserved");
    assert!(album_src.exists(), "non-empty source dir must be preserved");
}

#[test]
fn ingest_move_sources_prunes_completely_empty_source_dir() {
    let lib_dir = TempDir::new().unwrap();
    let drop_dir = TempDir::new().unwrap();
    let cfg = LibraryConfig::new(lib_dir.path());
    let mut db = LibraryDb::open(&lib_dir.path().join("index.sqlite")).unwrap();

    let album_src = drop_dir.path().join("Clean Move Album");
    seed_external(
        &album_src,
        "CD 1/01.flac",
        "padded.flac",
        TagPatch {
            title: FieldPatch::Set("Track 1".to_string()),
            ..TagPatch::default()
        },
    );

    let rep = tagdeck_core::ingest::ingest_paths_to_staging_with_options(
        &mut db,
        &cfg,
        std::slice::from_ref(&album_src),
        None,
        &tagdeck_core::ingest::IngestOptions {
            move_sources: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(rep.imported_count, 1);
    assert!(!album_src.exists(), "empty source dir should be removed after move");
}

#[test]
fn precheck_flags_flac_replacing_mp3_as_quality_upgrade_with_track_id() {
    let lib_dir = TempDir::new().unwrap();
    let drop_dir = TempDir::new().unwrap();
    let cfg = LibraryConfig::new(lib_dir.path());
    let mut db = LibraryDb::open(&lib_dir.path().join("index.sqlite")).unwrap();

    // Existing MP3 in library
    seed_external(
        lib_dir.path(),
        "Miles Davis/Kind of Blue/01 - So What.mp3",
        "sample.mp3",
        TagPatch {
            artist: FieldPatch::Set("Miles Davis".to_string()),
            album: FieldPatch::Set("Kind of Blue".to_string()),
            title: FieldPatch::Set("So What".to_string()),
            ..TagPatch::default()
        },
    );
    tagdeck_core::scanner::scan_library(
        &mut db,
        &cfg,
        &tagdeck_core::scanner::ScanOptions::default(),
        None::<fn(tagdeck_core::scanner::ScanProgress)>,
    )
    .unwrap();
    let mp3_track = db
        .get_track_by_rel_path("Miles Davis/Kind of Blue/01 - So What.mp3")
        .unwrap()
        .unwrap();

    // Incoming FLAC rip
    let incoming = drop_dir.path().join("Kind of Blue [FLAC]");
    seed_external(
        &incoming,
        "01 - So What.flac",
        "padded.flac",
        TagPatch {
            artist: FieldPatch::Set("Miles Davis".to_string()),
            album: FieldPatch::Set("Kind of Blue".to_string()),
            title: FieldPatch::Set("So What".to_string()),
            ..TagPatch::default()
        },
    );

    let rep = tagdeck_core::ingest::inspect_ingest_candidates(
        &db,
        &cfg,
        std::slice::from_ref(&incoming),
        &tagdeck_core::ingest::IngestOptions::default(),
    )
    .unwrap();
    assert_eq!(rep.duplicate_matches.len(), 1);
    let m = &rep.duplicate_matches[0];
    assert_eq!(m.matched_library_track_id, mp3_track.id);
    assert!(m.is_quality_upgrade, "FLAC replacing MP3 must be flagged as upgrade");
    assert!(m.incoming_spec.starts_with("FLAC"));
    assert!(m.existing_spec.starts_with("MP3"));
}

#[test]
fn box_set_batch_with_auto_organize_moves_filed_tracks_and_keeps_staged_tracks_in_staging() {
    let lib_dir = TempDir::new().unwrap();
    let cfg = LibraryConfig::new(lib_dir.path());
    let mut db = LibraryDb::open(&lib_dir.path().join("index.sqlite")).unwrap();

    // Two scattered filed discs in separate composer folders
    seed_external(
        &lib_dir.path().join("Bach/The Complete Sony Recordings - Bach"),
        "01.flac",
        "padded.flac",
        TagPatch {
            artist: FieldPatch::Set("Tafelmusik".to_string()),
            album_artist: FieldPatch::Set("Tafelmusik".to_string()),
            album: FieldPatch::Set("The Complete Sony Recordings - Bach".to_string()),
            title: FieldPatch::Set("Allegro".to_string()),
            track_number: FieldPatch::Set(1),
            disc_number: FieldPatch::Set(1),
            ..TagPatch::default()
        },
    );
    seed_external(
        &lib_dir.path().join("Handel/The Complete Sony Recordings - Handel"),
        "01.flac",
        "padded.flac",
        TagPatch {
            artist: FieldPatch::Set("Tafelmusik".to_string()),
            album_artist: FieldPatch::Set("Tafelmusik".to_string()),
            album: FieldPatch::Set("The Complete Sony Recordings - Handel".to_string()),
            title: FieldPatch::Set("Overture".to_string()),
            track_number: FieldPatch::Set(1),
            disc_number: FieldPatch::Set(2),
            ..TagPatch::default()
        },
    );
    tagdeck_core::scanner::scan_library(
        &mut db,
        &cfg,
        &tagdeck_core::scanner::ScanOptions::default(),
        None::<fn(tagdeck_core::scanner::ScanProgress)>,
    )
    .unwrap();

    let t1 = db
        .get_track_by_rel_path("Bach/The Complete Sony Recordings - Bach/01.flac")
        .unwrap()
        .unwrap();
    let t2 = db
        .get_track_by_rel_path("Handel/The Complete Sony Recordings - Handel/01.flac")
        .unwrap()
        .unwrap();

    let mut plan = plan_box_set_batch(
        &db,
        &cfg,
        &BoxSetBatchSpec {
            box_title: "The Complete Sony Recordings".to_string(),
            grouping: None,
            album_artist: Some("Tafelmusik Baroque Orchestra".to_string()),
            composer: None,
            conductor: None,
            orchestra: None,
            genre: None,
            label: Some("Sony Classical".to_string()),
            catalog_number: None,
            year: None,
            total_discs: 2,
            discs: vec![
                BoxSetDiscSpec {
                    disc_number: 1,
                    disc_subtitle: Some("Bach".to_string()),
                    track_ids: vec![t1.id],
                    set_total_tracks: true,
                },
                BoxSetDiscSpec {
                    disc_number: 2,
                    disc_subtitle: Some("Handel".to_string()),
                    track_ids: vec![t2.id],
                    set_total_tracks: true,
                },
            ],
            description: "Box Set + Auto-Organize".to_string(),
        },
    )
    .unwrap();

    tagdeck_core::append_auto_organize_moves(&db, &cfg, &mut plan, &SanitizeOptions::default())
        .unwrap();

    let move_count = plan
        .operations
        .iter()
        .filter(|op| matches!(op, BatchOperation::Move(_)))
        .count();
    assert_eq!(move_count, 2, "both filed discs should be auto-organized");

    let rep = commit_plan(&mut db, &cfg, &plan, &TagWriteOptions::default()).unwrap();
    assert_eq!(rep.applied, 4);

    let after1 = db.get_track_by_id(t1.id).unwrap().unwrap();
    let after2 = db.get_track_by_id(t2.id).unwrap().unwrap();
    assert_eq!(
        after1.rel_path,
        "Tafelmusik Baroque Orchestra/The Complete Sony Recordings/1-01 - Allegro.flac"
    );
    assert_eq!(
        after2.rel_path,
        "Tafelmusik Baroque Orchestra/The Complete Sony Recordings/2-01 - Overture.flac"
    );
    assert!(cfg.resolve_rel_path(&after1.rel_path).unwrap().exists());
    assert!(cfg.resolve_rel_path(&after2.rel_path).unwrap().exists());
}
