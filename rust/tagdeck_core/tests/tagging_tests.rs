use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use lofty::file::TaggedFileExt;
use tempfile::TempDir;

use tagdeck_core::model::{AudioFormat, FieldPatch, TagPatch};
use tagdeck_core::tagging::flac_inplace::{inspect_flac_layout, read_flac_track_fast};
use tagdeck_core::tagging::{read_track, write_track_patch, TagWriteOptions};

fn fixture_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn copy_fixture(dir: &TempDir, fixture_name: &str, dest_name: &str) -> PathBuf {
    let dst = dir.path().join(dest_name);
    fs::copy(fixture_path(fixture_name), &dst).expect("copy fixture");
    dst
}

#[test]
fn flac_in_place_preserves_file_size_audio_offset_and_audio_bytes() {
    let dir = TempDir::new().unwrap();
    let flac_path = copy_fixture(&dir, "padded.flac", "vivaldi.flac");

    let before_bytes = fs::read(&flac_path).unwrap();
    let before_layout = inspect_flac_layout(&flac_path).unwrap();
    assert!(before_layout.padding_bytes >= 4096);
    let before_audio = &before_bytes[before_layout.audio_offset as usize..];

    let mut extra_set = BTreeMap::new();
    extra_set.insert(
        "MUSICBRAINZ_WORKID".to_string(),
        vec!["abc-123".to_string()],
    );

    let patch = TagPatch {
        title: FieldPatch::Set("Vivaldi: The Four Seasons — Spring: I. Allegro".to_string()),
        artist: FieldPatch::Set("Il Giardino Armonico".to_string()),
        album_artist: FieldPatch::Set("Giovanni Antonini".to_string()),
        album: FieldPatch::Set("Vivaldi: Il Cimento".to_string()),
        genre: FieldPatch::Set("Classical".to_string()),
        year: FieldPatch::Set(1994),
        track_number: FieldPatch::Set(1),
        total_tracks: FieldPatch::Set(12),
        disc_number: FieldPatch::Set(1),
        total_discs: FieldPatch::Set(2),
        composer: FieldPatch::Set("Antonio Vivaldi".to_string()),
        conductor: FieldPatch::Set("Giovanni Antonini".to_string()),
        orchestra: FieldPatch::Set("Il Giardino Armonico".to_string()),
        work: FieldPatch::Set("The Four Seasons, Op. 8".to_string()),
        movement: FieldPatch::Set("I. Allegro".to_string()),
        disc_subtitle: FieldPatch::Set("Concertos Nos. 1–6".to_string()),
        grouping: FieldPatch::Set("Baroque Box".to_string()),
        label: FieldPatch::Set("Teldec".to_string()),
        catalog_number: FieldPatch::Set("4509-96158-2".to_string()),
        extra_set,
        ..TagPatch::default()
    };

    let outcome = write_track_patch(&flac_path, &patch, &TagWriteOptions::default()).unwrap();
    assert!(outcome.in_place, "expected in-place FLAC write");
    assert_eq!(outcome.audio_offset, Some(before_layout.audio_offset));
    assert!(outcome.padding_remaining.unwrap() > 0);

    let after_bytes = fs::read(&flac_path).unwrap();
    let after_layout = inspect_flac_layout(&flac_path).unwrap();
    assert_eq!(after_bytes.len(), before_bytes.len());
    assert_eq!(after_layout.audio_offset, before_layout.audio_offset);
    assert_eq!(
        &after_bytes[after_layout.audio_offset as usize..],
        before_audio,
        "audio payload bytes must be bit-for-bit identical"
    );

    let (meta, props) = read_track(&flac_path).unwrap();
    assert_eq!(props.format, AudioFormat::Flac);
    assert_eq!(
        meta.title.as_deref(),
        Some("Vivaldi: The Four Seasons — Spring: I. Allegro")
    );
    assert_eq!(meta.composer.as_deref(), Some("Antonio Vivaldi"));
    assert_eq!(meta.conductor.as_deref(), Some("Giovanni Antonini"));
    assert_eq!(meta.orchestra.as_deref(), Some("Il Giardino Armonico"));
    assert_eq!(meta.disc_subtitle.as_deref(), Some("Concertos Nos. 1–6"));
    assert_eq!(meta.grouping.as_deref(), Some("Baroque Box"));
    assert_eq!(meta.label.as_deref(), Some("Teldec"));
    assert_eq!(meta.catalog_number.as_deref(), Some("4509-96158-2"));
    assert_eq!(meta.work.as_deref(), Some("The Four Seasons, Op. 8"));
    assert_eq!(meta.movement.as_deref(), Some("I. Allegro"));
    assert_eq!(meta.year, Some(1994));
    assert_eq!(meta.track_number, Some(1));
    assert_eq!(meta.total_tracks, Some(12));
    assert_eq!(meta.disc_number, Some(1));
    assert_eq!(meta.total_discs, Some(2));
    assert_eq!(
        meta.extra_tags.get("MUSICBRAINZ_WORKID"),
        Some(&vec!["abc-123".to_string()])
    );

    // Cross-check with lofty parser
    let lofty_file = lofty::read_from_path(&flac_path).unwrap();
    assert!(lofty_file.primary_tag().is_some());

    // Cross-check with external metaflac CLI if installed on host
    if let Ok(output) = std::process::Command::new("metaflac")
        .arg("--list")
        .arg(&flac_path)
        .output()
    {
        assert!(output.status.success(), "metaflac --list failed");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains("type: 1 (PADDING)"), "missing PADDING block");
        assert!(
            stdout.contains("COMPOSER=Antonio Vivaldi"),
            "missing COMPOSER in metaflac output"
        );
    }
}

#[test]
fn flac_overflow_falls_back_atomically_and_adds_padding_for_next_edit() {
    let dir = TempDir::new().unwrap();
    let flac_path = copy_fixture(&dir, "unpadded.flac", "unpadded.flac");

    let before_bytes = fs::read(&flac_path).unwrap();
    let before_layout = inspect_flac_layout(&flac_path).unwrap();
    assert_eq!(before_layout.padding_bytes, 0);
    let before_audio = before_bytes[before_layout.audio_offset as usize..].to_vec();

    let patch1 = TagPatch {
        title: FieldPatch::Set("A Very Long Classical Movement Title Exceeding Initial Block".to_string()),
        composer: FieldPatch::Set("Gustav Mahler".to_string()),
        conductor: FieldPatch::Set("Claudio Abbado".to_string()),
        disc_subtitle: FieldPatch::Set("Symphony No. 9 in D Major".to_string()),
        ..TagPatch::default()
    };

    let outcome1 = write_track_patch(&flac_path, &patch1, &TagWriteOptions::default()).unwrap();
    assert!(!outcome1.in_place);
    assert_eq!(outcome1.padding_remaining, Some(4096));

    let after_bytes = fs::read(&flac_path).unwrap();
    let after_layout = inspect_flac_layout(&flac_path).unwrap();
    assert_eq!(after_layout.padding_bytes, 4096);
    assert_eq!(
        &after_bytes[after_layout.audio_offset as usize..],
        &before_audio[..],
        "audio payload must remain identical across atomic rewrite"
    );

    // Second edit must now fit in-place
    let patch2 = TagPatch {
        grouping: FieldPatch::Set("Abbado Complete".to_string()),
        ..TagPatch::default()
    };
    let outcome2 = write_track_patch(&flac_path, &patch2, &TagWriteOptions::default()).unwrap();
    assert!(outcome2.in_place);

    let (meta, _) = read_track(&flac_path).unwrap();
    assert_eq!(meta.composer.as_deref(), Some("Gustav Mahler"));
    assert_eq!(meta.grouping.as_deref(), Some("Abbado Complete"));
}

#[test]
fn multi_format_round_trip_and_keep_various_preservation() {
    let dir = TempDir::new().unwrap();
    let cases = [
        ("sample.mp3", "track.mp3", AudioFormat::Mp3),
        ("sample.m4a", "track.m4a", AudioFormat::Alac),
        ("sample.opus", "track.opus", AudioFormat::Opus),
    ];

    for (fixture, dest, expected_fmt) in cases {
        let path = copy_fixture(&dir, fixture, dest);

        let mut extra_set = BTreeMap::new();
        extra_set.insert("CUSTOM_TAG".to_string(), vec!["preserve-me".to_string()]);

        let patch1 = TagPatch {
            title: FieldPatch::Set("Goldberg Variations: Aria".to_string()),
            artist: FieldPatch::Set("Glenn Gould".to_string()),
            album_artist: FieldPatch::Set("Glenn Gould".to_string()),
            album: FieldPatch::Set("Bach: Goldberg Variations".to_string()),
            genre: FieldPatch::Set("Classical".to_string()),
            year: FieldPatch::Set(1981),
            track_number: FieldPatch::Set(1),
            total_tracks: FieldPatch::Set(32),
            disc_number: FieldPatch::Set(1),
            total_discs: FieldPatch::Set(2),
            composer: FieldPatch::Set("Johann Sebastian Bach".to_string()),
            conductor: FieldPatch::Set("None".to_string()),
            disc_subtitle: FieldPatch::Set("1981 Studio Recording".to_string()),
            grouping: FieldPatch::Set("Sony Classical".to_string()),
            label: FieldPatch::Set("CBS Masterworks".to_string()),
            extra_set,
            ..TagPatch::default()
        };

        write_track_patch(&path, &patch1, &TagWriteOptions::default()).unwrap();

        let (meta1, props1) = read_track(&path).unwrap();
        assert_eq!(props1.format, expected_fmt, "format mismatch for {dest}");
        assert_eq!(meta1.title.as_deref(), Some("Goldberg Variations: Aria"));
        assert_eq!(meta1.composer.as_deref(), Some("Johann Sebastian Bach"));
        assert_eq!(meta1.conductor.as_deref(), Some("None"));
        assert_eq!(meta1.disc_subtitle.as_deref(), Some("1981 Studio Recording"));
        assert_eq!(meta1.grouping.as_deref(), Some("Sony Classical"));
        assert_eq!(meta1.label.as_deref(), Some("CBS Masterworks"));
        assert_eq!(meta1.track_number, Some(1));
        assert_eq!(meta1.total_tracks, Some(32));
        assert_eq!(
            meta1.extra_tags.get("CUSTOM_TAG"),
            Some(&vec!["preserve-me".to_string()])
        );

        // Partial patch: FieldPatch::Keep must preserve untouched fields and extra_tags
        let patch2 = TagPatch {
            genre: FieldPatch::Set("Classical / Keyboard".to_string()),
            ..TagPatch::default()
        };
        write_track_patch(&path, &patch2, &TagWriteOptions::default()).unwrap();

        let (meta2, _) = read_track(&path).unwrap();
        assert_eq!(meta2.genre.as_deref(), Some("Classical / Keyboard"));
        assert_eq!(meta2.composer.as_deref(), Some("Johann Sebastian Bach"));
        assert_eq!(meta2.disc_subtitle.as_deref(), Some("1981 Studio Recording"));
        assert_eq!(
            meta2.extra_tags.get("CUSTOM_TAG"),
            Some(&vec!["preserve-me".to_string()])
        );
    }
}

#[test]
fn fast_flac_reader_extracts_streaminfo_properties_without_reading_padding_or_artwork() {
    let dir = TempDir::new().unwrap();
    let flac_path = copy_fixture(&dir, "padded.flac", "fast.flac");

    let (meta, props) = read_flac_track_fast(&flac_path).unwrap();
    assert_eq!(props.format, AudioFormat::Flac);
    assert_eq!(props.sample_rate_hz, Some(44100));
    assert_eq!(props.channels, Some(2));
    assert_eq!(props.bit_depth, Some(16));
    assert!(props.duration_ms >= 90, "duration_ms was {}", props.duration_ms);
    assert_eq!(meta.title.as_deref(), Some("Sample Track"));
}

#[test]
fn fast_flac_reader_rejects_corrupt_oversized_block_and_bad_streaminfo() {
    let dir = TempDir::new().unwrap();

    // 1. Truncated FLAC claiming a 16MB VORBIS_COMMENT block (OOM / EOF guard)
    let oom_path = dir.path().join("corrupt_oom.flac");
    let mut oom_bytes = Vec::new();
    oom_bytes.extend_from_slice(b"fLaC");
    // Last=0, type=0 (STREAMINFO), len=34
    oom_bytes.extend_from_slice(&[0x00, 0x00, 0x00, 34]);
    oom_bytes.extend_from_slice(&[0u8; 34]);
    // Last=1, type=4 (VORBIS_COMMENT), len=0xFFFFFF (16MB) on a 50-byte file
    oom_bytes.extend_from_slice(&[0x84, 0xFF, 0xFF, 0xFF]);
    fs::write(&oom_path, &oom_bytes).unwrap();
    assert!(read_flac_track_fast(&oom_path).is_err());

    // 2. Malformed STREAMINFO with len != 34
    let bad_si_path = dir.path().join("bad_streaminfo.flac");
    let mut bad_si_bytes = Vec::new();
    bad_si_bytes.extend_from_slice(b"fLaC");
    // Last=1, type=0 (STREAMINFO), len=10
    bad_si_bytes.extend_from_slice(&[0x80, 0x00, 0x00, 10]);
    bad_si_bytes.extend_from_slice(&[0u8; 10]);
    fs::write(&bad_si_path, &bad_si_bytes).unwrap();
    assert!(read_flac_track_fast(&bad_si_path).is_err());
}

#[test]
fn mp3_with_corrupt_comm_language_code_saves_cleanly_and_preserves_comment() {
    let dir = TempDir::new().unwrap();
    let sample_path = copy_fixture(&dir, "sample.mp3", "sample_src.mp3");
    let raw = fs::read(&sample_path).unwrap();

    // Strip any existing ID3v2 header so we can prepend a crafted legacy ID3v2.3 tag
    let audio_start = if raw.len() >= 10 && &raw[..3] == b"ID3" {
        let size = (((raw[6] as usize) & 0x7f) << 21)
            | (((raw[7] as usize) & 0x7f) << 14)
            | (((raw[8] as usize) & 0x7f) << 7)
            | ((raw[9] as usize) & 0x7f);
        10 + size
    } else {
        0
    };

    let mut frames = Vec::new();
    // TPE1 with trailing space
    let tpe1_body = b"\x00Test Artist ";
    frames.extend_from_slice(b"TPE1");
    frames.extend_from_slice(&(tpe1_body.len() as u32).to_be_bytes());
    frames.extend_from_slice(&[0, 0]);
    frames.extend_from_slice(tpe1_body);

    // COMM with corrupt 3-byte language [0x00, 0x0d, 0x00] (common in early-2000s taggers)
    let mut comm_body = Vec::new();
    comm_body.push(0x00); // Latin-1 encoding
    comm_body.extend_from_slice(&[0x00, 0x0d, 0x00]); // corrupt language
    comm_body.push(0x00); // empty short description
    comm_body.extend_from_slice(b"Legacy comment text");
    frames.extend_from_slice(b"COMM");
    frames.extend_from_slice(&(comm_body.len() as u32).to_be_bytes());
    frames.extend_from_slice(&[0, 0]);
    frames.extend_from_slice(&comm_body);

    let sz = frames.len();
    let syncsafe = [
        ((sz >> 21) & 0x7f) as u8,
        ((sz >> 14) & 0x7f) as u8,
        ((sz >> 7) & 0x7f) as u8,
        (sz & 0x7f) as u8,
    ];

    let mp3_path = dir.path().join("legacy_comm.mp3");
    let mut out = Vec::new();
    out.extend_from_slice(b"ID3");
    out.extend_from_slice(&[3, 0, 0]); // ID3v2.3.0, flags=0
    out.extend_from_slice(&syncsafe);
    out.extend_from_slice(&frames);
    out.extend_from_slice(&raw[audio_start..]);
    fs::write(&mp3_path, &out).unwrap();

    let patch = TagPatch {
        artist: FieldPatch::Set("Test Artist".to_string()),
        ..TagPatch::default()
    };
    write_track_patch(&mp3_path, &patch, &TagWriteOptions::default()).unwrap();

    let (meta, _) = read_track(&mp3_path).unwrap();
    assert_eq!(meta.artist.as_deref(), Some("Test Artist"));
    assert_eq!(meta.comment.as_deref(), Some("Legacy comment text"));
}

#[test]
fn flac_and_opus_write_and_read_repeated_multivalue_artist_vorbis_tags() {
    use lofty::file::TaggedFileExt;
    use lofty::probe::Probe;
    use lofty::tag::ItemKey;

    let dir = TempDir::new().unwrap();
    for (fixture, dest) in [("padded.flac", "multi.flac"), ("sample.opus", "multi.opus")] {
        let path = copy_fixture(&dir, fixture, dest);

        let patch = TagPatch {
            artist: FieldPatch::Set("Astrud Gilberto; Walter Wanderley".to_string()),
            album_artist: FieldPatch::Set("Astrud Gilberto & Walter Wanderley".to_string()),
            ..TagPatch::default()
        };
        write_track_patch(&path, &patch, &TagWriteOptions::default()).unwrap();

        // 1. Verify raw file actually contains two discrete ARTIST Vorbis comments
        let tagged = Probe::open(&path).unwrap().read().unwrap();
        let primary = tagged.primary_tag().unwrap();
        let raw_artists: Vec<&str> = primary.get_strings(ItemKey::TrackArtist).collect();
        assert_eq!(
            raw_artists,
            vec!["Astrud Gilberto", "Walter Wanderley"],
            "expected discrete multi-value ARTIST tags in {dest}"
        );
        let raw_album_artists: Vec<&str> = primary.get_strings(ItemKey::AlbumArtist).collect();
        assert_eq!(
            raw_album_artists,
            vec!["Astrud Gilberto & Walter Wanderley"],
            "ALBUMARTIST must remain a single string in {dest}"
        );

        // 2. Verify TagDeck reads both back joined with '; '
        let (meta, _) = read_track(&path).unwrap();
        assert_eq!(
            meta.artist.as_deref(),
            Some("Astrud Gilberto; Walter Wanderley")
        );
        assert_eq!(
            meta.album_artist.as_deref(),
            Some("Astrud Gilberto & Walter Wanderley")
        );
    }
}

#[test]
fn compilation_flag_roundtrip_across_all_formats() {
    let dir = TempDir::new().unwrap();
    for name in ["padded.flac", "sample.mp3", "sample.m4a", "sample.opus"] {
        let p = dir.path().join(name);
        fs::copy(fixture_path(name), &p).unwrap();

        let (initial, _) = read_track(&p).unwrap();
        assert!(!initial.compilation, "{name} should default to compilation=false");

        write_track_patch(
            &p,
            &TagPatch {
                compilation: FieldPatch::Set(true),
                ..TagPatch::default()
            },
            &TagWriteOptions::default(),
        )
        .unwrap();

        let (after_set, _) = read_track(&p).unwrap();
        assert!(after_set.compilation, "{name} should read back compilation=true");
        assert!(
            !after_set
                .extra_tags
                .keys()
                .any(|k| k.eq_ignore_ascii_case("COMPILATION")),
            "{name} should not duplicate COMPILATION in extra_tags"
        );

        write_track_patch(
            &p,
            &TagPatch {
                compilation: FieldPatch::Set(false),
                ..TagPatch::default()
            },
            &TagWriteOptions::default(),
        )
        .unwrap();

        let (after_clear, _) = read_track(&p).unwrap();
        assert!(
            !after_clear.compilation,
            "{name} should read back compilation=false after clearing"
        );
        assert!(
            !after_clear
                .extra_tags
                .keys()
                .any(|k| k.eq_ignore_ascii_case("COMPILATION")),
            "{name} should not leave COMPILATION in extra_tags after clearing"
        );
    }
}
