use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::UNIX_EPOCH;

use tempfile::TempDir;

use tagdeck_core::cue::{parse_cue_file, resolve_cue_audio_file, CueTimestamp};
use tagdeck_core::cue_split::detect_ffmpeg;
use tagdeck_core::db::LibraryDb;
use tagdeck_core::error::TagDeckError;
use tagdeck_core::ingest::{
    ingest_paths_to_staging, ingest_paths_to_staging_with_options,
    scan_watch_folder_to_staging, IngestOptions,
};
use tagdeck_core::journal::{commit_plan, plan_auto_file_batch};
use tagdeck_core::model::TrackQuery;
use tagdeck_core::path_engine::{LibraryConfig, SanitizeOptions};
use tagdeck_core::tagging::flac_inplace::inspect_flac_layout;
use tagdeck_core::tagging::{read_track, TagWriteOptions};

fn fixture_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn dir_snapshot(dir: &Path) -> BTreeMap<String, (u64, u128)> {
    let mut map = BTreeMap::new();
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let p = entry.path();
        if p.is_file() {
            let meta = fs::metadata(&p).unwrap();
            let mtime = meta
                .modified()
                .unwrap()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            map.insert(
                p.file_name().unwrap().to_string_lossy().into_owned(),
                (meta.len(), mtime),
            );
        }
    }
    map
}

#[test]
fn cue_parser_parses_schumann_eac_utf8_bom_msf_and_mismatch() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path().join("2011-Schumann-Kinderszenen");
    fs::create_dir_all(&dir).unwrap();

    let cue_text = concat!(
        "REM GENRE Jazz\r\n",
        "REM DATE 2011\r\n",
        "REM DISCID B10B990D\r\n",
        "REM COMMENT \"ExactAudioCopy v0.99pb5\"\r\n",
        "CATALOG 0888072322707\r\n",
        "PERFORMER \"Jacques Loussier Trio\"\r\n",
        "TITLE \"Schumann: Kinderszenen\"\r\n",
        "FILE \"Jacques Loussier Trio - Schumann  Kinderszenen.wav\" WAVE\r\n",
        "  TRACK 01 AUDIO\r\n",
        "    TITLE \"Von fremden landern und menschen\"\r\n",
        "    PERFORMER \"Jacques Loussier Trio\"\r\n",
        "    ISRC H2L?11100001\r\n",
        "    INDEX 01 00:00:00\r\n",
        "  TRACK 02 AUDIO\r\n",
        "    TITLE \"Kuriose geschichte\"\r\n",
        "    PERFORMER \"Jacques Loussier Trio\"\r\n",
        "    ISRC H2L?11100002\r\n",
        "    INDEX 01 02:52:53\r\n",
        "  TRACK 03 AUDIO\r\n",
        "    TITLE \"Haschemann\"\r\n",
        "    INDEX 01 04:34:02\r\n",
        "  TRACK 04 AUDIO\r\n",
        "    TITLE \"Bittendes kind\"\r\n",
        "    INDEX 01 07:51:23\r\n",
        "  TRACK 05 AUDIO\r\n",
        "    TITLE \"Gluckes genug\"\r\n",
        "    INDEX 01 10:47:55\r\n",
        "  TRACK 06 AUDIO\r\n",
        "    TITLE \"Wichtige begebenheit\"\r\n",
        "    INDEX 01 13:49:49\r\n",
        "  TRACK 07 AUDIO\r\n",
        "    TITLE \"Traumerei\"\r\n",
        "    INDEX 01 16:44:10\r\n",
        "  TRACK 08 AUDIO\r\n",
        "    TITLE \"Am kamin\"\r\n",
        "    INDEX 01 26:38:21\r\n",
        "  TRACK 09 AUDIO\r\n",
        "    TITLE \"Ritter vom steckenpferd\"\r\n",
        "    INDEX 01 29:54:66\r\n",
        "  TRACK 10 AUDIO\r\n",
        "    TITLE \"Fast zu ernst\"\r\n",
        "    INDEX 01 33:31:57\r\n",
        "  TRACK 11 AUDIO\r\n",
        "    TITLE \"Furchtemachen\"\r\n",
        "    INDEX 01 39:35:12\r\n",
        "  TRACK 12 AUDIO\r\n",
        "    TITLE \"Kind im einschlummern\"\r\n",
        "    INDEX 01 42:06:05\r\n",
        "  TRACK 13 AUDIO\r\n",
        "    TITLE \"Der dichter spricht\"\r\n",
        "    ISRC H2L?11100013\r\n",
        "    INDEX 01 46:25:16\r\n",
    );

    let mut bom_bytes = vec![0xEF, 0xBB, 0xBF];
    bom_bytes.extend_from_slice(cue_text.as_bytes());
    let cue_path = dir.join("Jacques Loussier Trio - Schumann  Kinderszenen.cue");
    fs::write(&cue_path, bom_bytes).unwrap();

    // Actual file on disk is .flac instead of .wav (EAC mismatch).
    let flac_path = dir.join("Jacques Loussier Trio - Schumann  Kinderszenen.flac");
    fs::write(&flac_path, b"dummy flac").unwrap();

    let sheet = parse_cue_file(&cue_path).unwrap();
    assert_eq!(sheet.genre.as_deref(), Some("Jazz"));
    assert_eq!(sheet.date.as_deref(), Some("2011"));
    assert_eq!(sheet.disc_id.as_deref(), Some("B10B990D"));
    assert_eq!(
        sheet.comment.as_deref(),
        Some("ExactAudioCopy v0.99pb5")
    );
    assert_eq!(sheet.catalog.as_deref(), Some("0888072322707"));
    assert_eq!(sheet.performer.as_deref(), Some("Jacques Loussier Trio"));
    assert_eq!(sheet.title.as_deref(), Some("Schumann: Kinderszenen"));
    assert_eq!(sheet.total_audio_tracks(), 13);

    let t2 = &sheet.files[0].tracks[1];
    assert_eq!(t2.number, 2);
    assert_eq!(t2.title.as_deref(), Some("Kuriose geschichte"));
    assert_eq!(t2.isrc.as_deref(), Some("H2L?11100002"));
    assert_eq!(
        t2.index_01,
        Some(CueTimestamp {
            minutes: 2,
            seconds: 52,
            frames: 53
        })
    );
    let expected_secs = 2.0 * 60.0 + 52.0 + 53.0 / 75.0;
    assert!((t2.index_01.unwrap().to_seconds_f64() - expected_secs).abs() < 1e-9);
    assert_eq!(
        t2.index_01.unwrap().to_ffmpeg_time(),
        format!("{expected_secs:.6}")
    );

    let resolved = resolve_cue_audio_file(&cue_path, &sheet.files[0].filename, sheet.files.len());
    assert_eq!(resolved, Some(flac_path));

    // Single-image fallback when filename stem differs completely
    let dir2 = tmp.path().join("SingleFallback");
    fs::create_dir_all(&dir2).unwrap();
    let cue2 = dir2.join("Album.cue");
    let wv_path = dir2.join("CompletelyDifferentRip.wv");
    fs::write(&wv_path, b"wv").unwrap();
    assert_eq!(
        resolve_cue_audio_file(&cue2, "C:\\Rips\\CDImage.wav", 1),
        Some(wv_path)
    );
}

#[test]
fn cue_parser_decodes_windows_1252_latin1_fallback() {
    let tmp = TempDir::new().unwrap();
    let cue_path = tmp.path().join("legacy.cue");
    // Windows-1252 bytes: 0xE4 ('ä'), 0xFC ('ü'), 0x96 ('–'), 0xE9 ('é')
    let mut raw = Vec::new();
    raw.extend_from_slice(b"PERFORMER \"F");
    raw.push(0xE9);
    raw.extend_from_slice(b"lix\"\r\nTITLE \"Tr");
    raw.push(0xE4);
    raw.extend_from_slice(b"umerei ");
    raw.push(0x96);
    raw.extend_from_slice(b" Gl");
    raw.push(0xFC);
    raw.extend_from_slice(b"ck\"\r\nFILE \"Album.flac\" WAVE\r\n  TRACK 01 AUDIO\r\n    TITLE \"St");
    raw.push(0xFC);
    raw.extend_from_slice(b"ck 1\"\r\n    INDEX 01 00:00:00\r\n");
    fs::write(&cue_path, raw).unwrap();

    let sheet = parse_cue_file(&cue_path).unwrap();
    assert_eq!(sheet.performer.as_deref(), Some("Félix"));
    assert_eq!(sheet.title.as_deref(), Some("Träumerei – Glück"));
    assert_eq!(sheet.files[0].tracks[0].title.as_deref(), Some("Stück 1"));
}

#[test]
fn multifile_already_split_cue_falls_back_to_normal_copy_ingest() {
    let lib_dir = TempDir::new().unwrap();
    let src_dir = TempDir::new().unwrap();
    let album_dir = src_dir.path().join("SplitAlbum");
    fs::create_dir_all(&album_dir).unwrap();

    fs::copy(fixture_path("padded.flac"), album_dir.join("01.flac")).unwrap();
    fs::copy(fixture_path("padded.flac"), album_dir.join("02.flac")).unwrap();
    fs::write(
        album_dir.join("SplitAlbum.cue"),
        concat!(
            "PERFORMER \"Ensemble\"\r\n",
            "TITLE \"Split Album\"\r\n",
            "FILE \"01.flac\" WAVE\r\n",
            "  TRACK 01 AUDIO\r\n",
            "    TITLE \"First\"\r\n",
            "    INDEX 01 00:00:00\r\n",
            "FILE \"02.flac\" WAVE\r\n",
            "  TRACK 02 AUDIO\r\n",
            "    TITLE \"Second\"\r\n",
            "    INDEX 01 00:00:00\r\n",
        ),
    )
    .unwrap();

    let cfg = LibraryConfig::new(lib_dir.path());
    let mut db = LibraryDb::open(&lib_dir.path().join("index.sqlite")).unwrap();

    let rep = ingest_paths_to_staging_with_options(
        &mut db,
        &cfg,
        &[album_dir],
        None,
        &IngestOptions {
            ffmpeg_path: Some("/nonexistent/ffmpeg-missing".to_string()),
            ..Default::default()
        },
    )
    .unwrap();

    assert_eq!(rep.imported_count, 2);
    assert!(rep.errors.is_empty());
}

#[test]
fn missing_ffmpeg_rejects_cue_split_without_copying_unsplit_image() {
    let lib_dir = TempDir::new().unwrap();
    let src_dir = TempDir::new().unwrap();
    let album_dir = src_dir.path().join("SingleImage");
    fs::create_dir_all(&album_dir).unwrap();

    fs::copy(fixture_path("padded.flac"), album_dir.join("Image.flac")).unwrap();
    fs::write(
        album_dir.join("Image.cue"),
        concat!(
            "PERFORMER \"Artist\"\r\n",
            "TITLE \"Album\"\r\n",
            "FILE \"Image.wav\" WAVE\r\n",
            "  TRACK 01 AUDIO\r\n",
            "    TITLE \"One\"\r\n",
            "    INDEX 01 00:00:00\r\n",
            "  TRACK 02 AUDIO\r\n",
            "    TITLE \"Two\"\r\n",
            "    INDEX 01 00:01:00\r\n",
        ),
    )
    .unwrap();

    let cfg = LibraryConfig::new(lib_dir.path());
    let mut db = LibraryDb::open(&lib_dir.path().join("index.sqlite")).unwrap();

    let err = ingest_paths_to_staging_with_options(
        &mut db,
        &cfg,
        &[album_dir],
        None,
        &IngestOptions {
            ffmpeg_path: Some("/nonexistent/ffmpeg-missing".to_string()),
            ..Default::default()
        },
    )
    .unwrap_err();
    assert!(matches!(err, TagDeckError::ExternalTool(_)));
    assert_eq!(
        db.count_tracks(&TrackQuery {
            include_staging: true,
            ..TrackQuery::default()
        })
        .unwrap(),
        0
    );
    assert!(!cfg.staging_root().exists());
}

fn generate_3s_flac(ffmpeg_bin: &str, out_path: &Path) {
    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let output = Command::new(ffmpeg_bin)
        .args([
            "-nostdin",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=44100:duration=3",
            "-c:a",
            "flac",
            "-y",
        ])
        .arg(out_path)
        .output()
        .expect("spawn ffmpeg for synthetic 3s flac");
    assert!(
        output.status.success(),
        "ffmpeg fixture generation failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn ffmpeg_cue_split_end_to_end_staging_autofile_and_watch_dedup() {
    let ff = detect_ffmpeg(None);
    if !ff.available {
        eprintln!("Skipping ffmpeg CUE integration test: {}", ff.message);
        return;
    }
    let ffmpeg_bin = ff.resolved_path.unwrap();

    let lib_dir = TempDir::new().unwrap();
    let drop_dir = TempDir::new().unwrap();
    let album_root = drop_dir.path().join("Schumann Box");
    let cd1_dir = album_root.join("CD 1");
    fs::create_dir_all(&cd1_dir).unwrap();

    let image_flac = cd1_dir.join("Live Concert.flac");
    generate_3s_flac(&ffmpeg_bin, &image_flac);

    let jpg_bytes = vec![
        0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00, 0x01, 0xFF, 0xD9,
    ];
    fs::write(cd1_dir.join("Cover.jpg"), &jpg_bytes).unwrap();

    let cue_path = cd1_dir.join("Live Concert.cue");
    fs::write(
        &cue_path,
        concat!(
            "REM GENRE Classical\r\n",
            "REM DATE 2011\r\n",
            "REM DISCID ABCD1234\r\n",
            "REM COMMENT \"ExactAudioCopy v0.99pb5\"\r\n",
            "CATALOG 0888072322707\r\n",
            "PERFORMER \"Trio Example\"\r\n",
            "TITLE \"Schumann: Kinderszenen\"\r\n",
            "FILE \"Live Concert.wav\" WAVE\r\n",
            "  TRACK 01 AUDIO\r\n",
            "    TITLE \"First: Movement\"\r\n",
            "    PERFORMER \"Trio Example\"\r\n",
            "    ISRC H2L011100001\r\n",
            "    INDEX 01 00:00:00\r\n",
            "  TRACK 02 AUDIO\r\n",
            "    TITLE \"Second Movement\"\r\n",
            "    PERFORMER \"Trio Example\"\r\n",
            "    ISRC H2L011100002\r\n",
            "    INDEX 01 00:01:37\r\n",
        ),
    )
    .unwrap();

    let before_snap = dir_snapshot(&cd1_dir);

    let cfg = LibraryConfig::new(lib_dir.path());
    let mut db = LibraryDb::open(&lib_dir.path().join("index.sqlite")).unwrap();

    let report = ingest_paths_to_staging(&mut db, &cfg, &[album_root], None).unwrap();
    assert_eq!(report.imported_count, 2);
    assert!(report.errors.is_empty());
    let pid = report.playlist_id.expect("staging playlist created");

    // Source folder must remain 100% untouched.
    assert_eq!(dir_snapshot(&cd1_dir), before_snap);

    let track_ids = db.get_playlist_track_ids(pid).unwrap();
    assert_eq!(track_ids.len(), 2);

    let t1 = db.get_track_by_id(track_ids[0]).unwrap().unwrap();
    let t2 = db.get_track_by_id(track_ids[1]).unwrap().unwrap();
    assert!(t1.in_staging);
    assert!(t2.in_staging);
    assert!(t1.rel_path.contains("/CD 1/01 - First - Movement.flac"));
    assert!(t2.rel_path.contains("/CD 1/02 - Second Movement.flac"));

    // Giant unsplit image must NOT be copied to staging.
    let staging_cd1 = cfg.resolve_rel_path(&t1.rel_path).unwrap().parent().unwrap().to_path_buf();
    assert!(!staging_cd1.join("Live Concert.flac").exists());
    assert_eq!(fs::read(staging_cd1.join("front.jpg")).unwrap(), jpg_bytes);

    let abs1 = cfg.resolve_rel_path(&t1.rel_path).unwrap();
    let (m1, p1) = read_track(&abs1).unwrap();
    assert_eq!(m1.title.as_deref(), Some("First: Movement"));
    assert_eq!(m1.artist.as_deref(), Some("Trio Example"));
    assert_eq!(m1.album_artist.as_deref(), Some("Trio Example"));
    assert_eq!(m1.album.as_deref(), Some("Schumann: Kinderszenen"));
    assert_eq!(m1.genre.as_deref(), Some("Classical"));
    assert_eq!(m1.year, Some(2011));
    assert_eq!(m1.track_number, Some(1));
    assert_eq!(m1.total_tracks, Some(2));
    assert_eq!(m1.catalog_number.as_deref(), Some("0888072322707"));
    assert_eq!(
        m1.extra_tags.get("ISRC"),
        Some(&vec!["H2L011100001".to_string()])
    );
    assert_eq!(
        m1.extra_tags.get("DISCID"),
        Some(&vec!["ABCD1234".to_string()])
    );
    assert!(p1.duration_ms >= 1300 && p1.duration_ms <= 1700);
    assert!(inspect_flac_layout(&abs1).unwrap().padding_bytes >= 4096);

    // Auto-file split tracks out of staging into main library
    let plan = plan_auto_file_batch(
        &db,
        &cfg,
        &track_ids,
        &SanitizeOptions::default(),
        "Auto-File CUE Split",
    )
    .unwrap();
    assert!(plan.blocking_issues.is_empty());
    let commit = commit_plan(&mut db, &cfg, &plan, &TagWriteOptions::default()).unwrap();
    assert_eq!(commit.applied, 2);
    assert_eq!(
        db.count_tracks(&TrackQuery {
            staging_only: true,
            ..TrackQuery::default()
        })
        .unwrap(),
        0
    );
    assert_eq!(
        db.count_tracks(&TrackQuery {
            include_staging: false,
            ..TrackQuery::default()
        })
        .unwrap(),
        2
    );

    // Watch-folder delta dedup for CUE packages
    let watch_dir = TempDir::new().unwrap();
    let watch_album = watch_dir.path().join("NewCueArrival");
    fs::create_dir_all(&watch_album).unwrap();
    generate_3s_flac(&ffmpeg_bin, &watch_album.join("Arrival.flac"));
    fs::write(
        watch_album.join("Arrival.cue"),
        concat!(
            "PERFORMER \"Watch Artist\"\r\n",
            "TITLE \"Watch Album\"\r\n",
            "FILE \"Arrival.wav\" WAVE\r\n",
            "  TRACK 01 AUDIO\r\n",
            "    TITLE \"Part I\"\r\n",
            "    INDEX 01 00:00:00\r\n",
            "  TRACK 02 AUDIO\r\n",
            "    TITLE \"Part II\"\r\n",
            "    INDEX 01 00:01:37\r\n",
        ),
    )
    .unwrap();

    let w1 = scan_watch_folder_to_staging(&mut db, &cfg, watch_dir.path()).unwrap();
    assert_eq!(w1.imported_count, 2);
    assert_eq!(w1.skipped_count, 0);
    assert_eq!(w1.playlist_name.as_deref(), Some("NewCueArrival"));

    let w2 = scan_watch_folder_to_staging(&mut db, &cfg, watch_dir.path()).unwrap();
    assert_eq!(w2.imported_count, 0);
    assert_eq!(w2.skipped_count, 1);
    assert!(w2.errors.is_empty());
}
