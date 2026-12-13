use std::fs;
use tempfile::TempDir;

use tagdeck_core::error::TagDeckError;
use tagdeck_core::model::TrackMetadata;
use tagdeck_core::path_engine::{
    normalize_nfc, render_auto_file_rel_path, safe_rename, sanitize_component,
    to_server_m3u8_path, CollisionPolicy, LibraryConfig, SanitizeOptions,
};

#[test]
fn unicode_nfc_normalization_merges_decomposed_accents() {
    let nfd = "Cafe\u{0301} Zimmermann";
    let nfc = "Caf\u{00e9} Zimmermann";
    assert_eq!(normalize_nfc(nfd), nfc);
}

#[test]
fn windows_safe_sanitization_handles_colons_reserved_and_utf8() {
    let opts = SanitizeOptions::default();

    assert_eq!(
        sanitize_component("Vivaldi: The Four Seasons?", &opts),
        "Vivaldi - The Four Seasons"
    );
    assert_eq!(sanitize_component("Op. 8...", &opts), "Op. 8");
    assert_eq!(sanitize_component("   ", &opts), "_");
    assert_eq!(sanitize_component("CON", &opts), "CON_");
    assert_eq!(sanitize_component("nul.flac", &opts), "nul_.flac");

    // Multi-byte UTF-8 truncation must never exceed max_component_bytes or split chars
    let long_title = "é".repeat(150); // 300 bytes
    let truncated = sanitize_component(&long_title, &opts);
    assert!(truncated.len() <= opts.max_component_bytes);
    assert!(std::str::from_utf8(truncated.as_bytes()).is_ok());
}

#[test]
fn auto_filer_renders_single_and_multi_disc_paths() {
    let opts = SanitizeOptions::default();

    let single = TrackMetadata {
        album_artist: Some("Glenn Gould".to_string()),
        album: Some("Bach: The Goldberg Variations".to_string()),
        title: Some("Aria".to_string()),
        track_number: Some(1),
        ..TrackMetadata::default()
    };
    assert_eq!(
        render_auto_file_rel_path(&single, "flac", &opts),
        "Glenn Gould/Bach - The Goldberg Variations/01 - Aria.flac"
    );

    let multi = TrackMetadata {
        album_artist: Some("Claudio Abbado".to_string()),
        album: Some("Mahler: Complete Symphonies".to_string()),
        title: Some("IV. Adagio".to_string()),
        track_number: Some(4),
        disc_number: Some(9),
        total_discs: Some(12),
        ..TrackMetadata::default()
    };
    assert_eq!(
        render_auto_file_rel_path(&multi, ".FLAC", &opts),
        "Claudio Abbado/Mahler - Complete Symphonies/09-04 - IV. Adagio.flac"
    );

    let two_disc = TrackMetadata {
        album_artist: Some("Glenn Gould".to_string()),
        album: Some("Well-Tempered Clavier".to_string()),
        title: Some("Prelude I".to_string()),
        track_number: Some(1),
        disc_number: Some(2),
        total_discs: Some(2),
        ..TrackMetadata::default()
    };
    assert_eq!(
        render_auto_file_rel_path(&two_disc, ".flac", &opts),
        "Glenn Gould/Well-Tempered Clavier/2-01 - Prelude I.flac"
    );
}

#[test]
fn safe_rename_handles_normal_case_only_collision_and_traversal() {
    let dir = TempDir::new().unwrap();
    let cfg = LibraryConfig::new(dir.path());

    fs::create_dir_all(dir.path().join("Album")).unwrap();
    let src = dir.path().join("Album/Track.flac");
    fs::write(&src, b"audio").unwrap();

    // Traversal rejected
    let err = safe_rename(&cfg, "Album/Track.flac", "../escape.flac", CollisionPolicy::Error)
        .unwrap_err();
    assert!(matches!(err, TagDeckError::PathSafety(_)));

    // Case-only two-step rename
    let outcome = safe_rename(
        &cfg,
        "Album/Track.flac",
        "Album/track.flac",
        CollisionPolicy::Error,
    )
    .unwrap();
    assert!(outcome.moved);
    assert!(outcome.two_step);
    assert!(dir.path().join("Album/track.flac").exists());

    // Normal cross-directory move
    let outcome2 = safe_rename(
        &cfg,
        "Album/track.flac",
        "Artist/Album/01 - Track.flac",
        CollisionPolicy::Error,
    )
    .unwrap();
    assert!(outcome2.moved);
    assert!(!outcome2.two_step);
    assert!(dir.path().join("Artist/Album/01 - Track.flac").exists());

    // Collision rejected
    fs::write(dir.path().join("Album/other.flac"), b"other").unwrap();
    let err_col = safe_rename(
        &cfg,
        "Artist/Album/01 - Track.flac",
        "Album/other.flac",
        CollisionPolicy::Error,
    )
    .unwrap_err();
    assert!(matches!(err_col, TagDeckError::Collision { .. }));
}

#[test]
fn m3u8_server_path_mapping_uses_configurable_roots() {
    let cfg = LibraryConfig::new("/Volumes/Music")
        .with_server_root("/mnt/Music/");

    let mapped = to_server_m3u8_path(&cfg, "Vivaldi\\Cafe\u{0301}/01 - Spring.flac").unwrap();
    assert_eq!(mapped, "/mnt/Music/Vivaldi/Caf\u{00e9}/01 - Spring.flac");
}

#[test]
fn case_only_rename_rejects_distinct_existing_file_on_case_sensitive_fs() {
    let dir = TempDir::new().unwrap();
    let cfg = LibraryConfig::new(dir.path());

    fs::create_dir_all(dir.path().join("Album")).unwrap();
    let upper = dir.path().join("Album/Track.flac");
    let lower = dir.path().join("Album/track.flac");
    fs::write(&upper, b"upper").unwrap();
    fs::write(&lower, b"lower").unwrap();

    // Only assert collision on case-sensitive filesystems where both files are distinct inodes
    if !same_file::is_same_file(&upper, &lower).unwrap_or(true) {
        let err = safe_rename(
            &cfg,
            "Album/Track.flac",
            "Album/track.flac",
            CollisionPolicy::Error,
        )
        .unwrap_err();
        assert!(matches!(err, TagDeckError::Collision { .. }));
        assert_eq!(fs::read(&upper).unwrap(), b"upper");
        assert_eq!(fs::read(&lower).unwrap(), b"lower");
    }
}

#[test]
fn auto_file_routes_compilations_to_compilations_folder() {
    let opts = SanitizeOptions::default();
    let mut meta = TrackMetadata {
        artist: Some("Sviatoslav Richter".to_string()),
        album_artist: Some("Sviatoslav Richter".to_string()),
        album: Some("100 Best Adagios".to_string()),
        title: Some("Adagio for Strings".to_string()),
        track_number: Some(3),
        compilation: true,
        ..TrackMetadata::default()
    };

    assert_eq!(
        render_auto_file_rel_path(&meta, "flac", &opts),
        "Compilations/100 Best Adagios/03 - Adagio for Strings.flac"
    );

    meta.compilation = false;
    assert_eq!(
        render_auto_file_rel_path(&meta, "flac", &opts),
        "Sviatoslav Richter/100 Best Adagios/03 - Adagio for Strings.flac"
    );
}
