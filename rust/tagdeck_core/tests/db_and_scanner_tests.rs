use std::fs;
use std::path::{Path, PathBuf};

use tempfile::TempDir;

use tagdeck_core::db::LibraryDb;
use tagdeck_core::model::{
    BrowserDimension, BrowserFilter, FieldPatch, HygieneIssueKind, SortDirection, TagPatch,
    TrackQuery, TrackSortField,
};
use tagdeck_core::path_engine::LibraryConfig;
use tagdeck_core::scanner::{scan_library, ScanOptions, ScanProgress};
use tagdeck_core::tagging::{write_track_patch, TagWriteOptions};

fn fixture_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn seed_track(
    root: &Path,
    rel: &str,
    fixture: &str,
    patch: TagPatch,
) {
    let abs = root.join(rel);
    if let Some(parent) = abs.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::copy(fixture_path(fixture), &abs).unwrap();
    write_track_patch(&abs, &patch, &TagWriteOptions::default()).unwrap();
}

#[test]
fn incremental_scanner_and_cascading_browser_and_fts5() {
    let dir = TempDir::new().unwrap();
    let cfg = LibraryConfig::new(dir.path());
    let mut db = LibraryDb::open(&dir.path().join("index.sqlite")).unwrap();

    seed_track(
        dir.path(),
        "Debussy/Preludes/01.flac",
        "padded.flac",
        TagPatch {
            title: FieldPatch::Set("Préludes, Book I: La fille aux cheveux de lin".to_string()),
            artist: FieldPatch::Set("Krystian Zimerman".to_string()),
            album_artist: FieldPatch::Set("Krystian Zimerman".to_string()),
            album: FieldPatch::Set("Debussy: Préludes".to_string()),
            genre: FieldPatch::Set("Classical".to_string()),
            composer: FieldPatch::Set("Claude Debussy".to_string()),
            disc_subtitle: FieldPatch::Set("Book I".to_string()),
            year: FieldPatch::Set(1994),
            track_number: FieldPatch::Set(1),
            ..TagPatch::default()
        },
    );
    seed_track(
        dir.path(),
        "Vivaldi/Seasons/01.mp3",
        "sample.mp3",
        TagPatch {
            title: FieldPatch::Set("Vivaldi: Four Seasons - Spring".to_string()),
            artist: FieldPatch::Set("Il Giardino Armonico".to_string()),
            album_artist: FieldPatch::Set("Giovanni Antonini".to_string()),
            album: FieldPatch::Set("The Four Seasons".to_string()),
            genre: FieldPatch::Set("Classical".to_string()),
            composer: FieldPatch::Set("Antonio Vivaldi".to_string()),
            disc_subtitle: FieldPatch::Set("Disc 1".to_string()),
            year: FieldPatch::Set(1994),
            track_number: FieldPatch::Set(1),
            ..TagPatch::default()
        },
    );
    seed_track(
        dir.path(),
        "Miles/KindOfBlue/01.m4a",
        "sample.m4a",
        TagPatch {
            title: FieldPatch::Set("So What".to_string()),
            artist: FieldPatch::Set("Miles Davis".to_string()),
            album: FieldPatch::Set("Kind of Blue".to_string()),
            genre: FieldPatch::Set("Jazz".to_string()),
            year: FieldPatch::Set(1959),
            ..TagPatch::default()
        },
    );
    seed_track(
        dir.path(),
        ".tagdeck_staging/incoming/01.opus",
        "sample.opus",
        TagPatch {
            title: FieldPatch::Set("Staged Track".to_string()),
            artist: FieldPatch::Set("Unknown".to_string()),
            genre: FieldPatch::Set("Electronic".to_string()),
            ..TagPatch::default()
        },
    );

    let report1 = scan_library(&mut db, &cfg, &ScanOptions::default(), None::<fn(ScanProgress)>).unwrap();
    assert_eq!(report1.scanned_files, 4);
    assert_eq!(report1.added, 4);
    assert_eq!(report1.files_opened, 4);
    assert!(report1.errors.is_empty());

    // Immediate rescan must open ZERO files
    let report2 = scan_library(&mut db, &cfg, &ScanOptions::default(), None::<fn(ScanProgress)>).unwrap();
    assert_eq!(report2.unchanged, 4);
    assert_eq!(report2.files_opened, 0);

    // Modify 1, add 1, delete 1
    write_track_patch(
        &dir.path().join("Miles/KindOfBlue/01.m4a"),
        &TagPatch {
            label: FieldPatch::Set("Columbia".to_string()),
            ..TagPatch::default()
        },
        &TagWriteOptions::default(),
    )
    .unwrap();
    seed_track(
        dir.path(),
        "Vivaldi/Seasons/02.flac",
        "padded.flac",
        TagPatch {
            title: FieldPatch::Set("Summer".to_string()),
            genre: FieldPatch::Set("Classical".to_string()),
            composer: FieldPatch::Set("Antonio Vivaldi".to_string()),
            album: FieldPatch::Set("The Four Seasons".to_string()),
            disc_subtitle: FieldPatch::Set("Disc 1".to_string()),
            ..TagPatch::default()
        },
    );
    fs::remove_file(dir.path().join(".tagdeck_staging/incoming/01.opus")).unwrap();

    let report3 = scan_library(&mut db, &cfg, &ScanOptions::default(), None::<fn(ScanProgress)>).unwrap();
    assert_eq!(report3.added, 1);
    assert_eq!(report3.updated, 1);
    assert_eq!(report3.removed, 1);
    assert_eq!(report3.unchanged, 2);
    assert_eq!(report3.files_opened, 2);

    // Cascading Column Browser: Genre -> Composer -> Album -> DiscSubtitle
    let genres = db
        .query_browser_pane(BrowserDimension::Genre, &[], None, None, false, None)
        .unwrap();
    assert_eq!(genres.len(), 2); // Classical (3), Jazz (1)

    let classical_filter = vec![BrowserFilter {
        dimension: BrowserDimension::Genre,
        values: vec!["Classical".to_string()],
    }];
    let composers = db
        .query_browser_pane(
            BrowserDimension::Composer,
            &classical_filter,
            None,
            None,
            false,
            None,
        )
        .unwrap();
    assert_eq!(composers.len(), 2);
    assert_eq!(composers[0].value, "Antonio Vivaldi");
    assert_eq!(composers[0].track_count, 2);

    let vivaldi_filter = vec![
        classical_filter[0].clone(),
        BrowserFilter {
            dimension: BrowserDimension::Composer,
            values: vec!["Antonio Vivaldi".to_string()],
        },
    ];
    let discs = db
        .query_browser_pane(
            BrowserDimension::DiscSubtitle,
            &vivaldi_filter,
            None,
            None,
            false,
            None,
        )
        .unwrap();
    assert_eq!(discs.len(), 1);
    assert_eq!(discs[0].value, "Disc 1");
    assert_eq!(discs[0].track_count, 2);

    // FTS5 diacritic-insensitive search + punctuation safety
    let fts_hits = db
        .query_tracks(&TrackQuery {
            search_fts: Some("Preludes".to_string()),
            ..TrackQuery::default()
        })
        .unwrap();
    assert_eq!(fts_hits.len(), 1);
    assert_eq!(
        fts_hits[0].metadata.composer.as_deref(),
        Some("Claude Debussy")
    );

    let punct_hits = db
        .query_tracks(&TrackQuery {
            search_fts: Some("Vivaldi: Four -".to_string()),
            sort_by: TrackSortField::Title,
            sort_dir: SortDirection::Asc,
            ..TrackQuery::default()
        })
        .unwrap();
    assert_eq!(punct_hits.len(), 2);

    let spring_hits = db
        .query_tracks(&TrackQuery {
            search_fts: Some("Vivaldi: Spring -".to_string()),
            sort_by: TrackSortField::Title,
            sort_dir: SortDirection::Asc,
            ..TrackQuery::default()
        })
        .unwrap();
    assert_eq!(spring_hits.len(), 1);

    // Staging playlist deletion must leave tracks intact
    let pid = db.create_playlist("Untitled Playlist", true).unwrap();
    db.add_tracks_to_playlist(pid, &[fts_hits[0].id]).unwrap();
    db.delete_playlist(pid).unwrap();
    assert!(db.get_track_by_id(fts_hits[0].id).unwrap().is_some());
}

#[test]
fn new_browser_dimensions_ltrim_sorting_and_hygiene_queries() {
    let dir = TempDir::new().unwrap();
    let cfg = LibraryConfig::new(dir.path());
    let mut db = LibraryDb::open(&dir.path().join("index.sqlite")).unwrap();

    seed_track(
        dir.path(),
        "Compilations/Chef/01.flac",
        "padded.flac",
        TagPatch {
            title: FieldPatch::Set("I Like It  Like That".to_string()),
            artist: FieldPatch::Set(" Pete Rodriguez".to_string()),
            album: FieldPatch::Set("Chef".to_string()),
            genre: FieldPatch::Set("Soundtrack".to_string()),
            performer: FieldPatch::Set("Pete Rodriguez Band".to_string()),
            orchestra: FieldPatch::Set("All-Stars".to_string()),
            work: FieldPatch::Set("Boogaloo Suite".to_string()),
            catalog_number: FieldPatch::Set("CAT-001".to_string()),
            ..TagPatch::default()
        },
    );
    seed_track(
        dir.path(),
        "Jazz/Rodriguez/01.flac",
        "padded.flac",
        TagPatch {
            title: FieldPatch::Set("Mambo".to_string()),
            artist: FieldPatch::Set("Pete Rodriguez".to_string()),
            album: FieldPatch::Set("Hot".to_string()),
            genre: FieldPatch::Set("Jazz".to_string()),
            year: FieldPatch::Set(1967),
            track_number: FieldPatch::Set(1),
            ..TagPatch::default()
        },
    );
    seed_track(
        dir.path(),
        "Rock/10cc/01.mp3",
        "sample.mp3",
        TagPatch {
            title: FieldPatch::Set("I'm Not in Love".to_string()),
            artist: FieldPatch::Set("10cc".to_string()),
            album: FieldPatch::Set("The Original Soundtrack".to_string()),
            genre: FieldPatch::Set("Rock".to_string()),
            year: FieldPatch::Set(1975),
            track_number: FieldPatch::Set(2),
            ..TagPatch::default()
        },
    );
    seed_track(
        dir.path(),
        "Jazz/Miles/01.m4a",
        "sample.m4a",
        TagPatch {
            title: FieldPatch::Set("So What".to_string()),
            artist: FieldPatch::Set("Miles Davis".to_string()),
            album: FieldPatch::Set("Kind of Blue".to_string()),
            genre: FieldPatch::Set("Jazz".to_string()),
            year: FieldPatch::Set(1959),
            track_number: FieldPatch::Set(1),
            ..TagPatch::default()
        },
    );

    scan_library(
        &mut db,
        &cfg,
        &ScanOptions::default(),
        None::<fn(ScanProgress)>,
    )
    .unwrap();

    // ltrim sorting: "10cc", "Miles Davis", " Pete Rodriguez", "Pete Rodriguez"
    let artists = db
        .query_browser_pane(BrowserDimension::Artist, &[], None, None, false, None)
        .unwrap();
    let names: Vec<&str> = artists.iter().map(|b| b.value.as_str()).collect();
    assert_eq!(
        names,
        vec!["10cc", "Miles Davis", " Pete Rodriguez", "Pete Rodriguez"]
    );

    // 6 new dimensions
    assert_eq!(
        db.query_browser_pane(BrowserDimension::TopFolder, &[], None, None, false, None)
            .unwrap()
            .into_iter()
            .map(|b| b.value)
            .collect::<Vec<_>>(),
        vec!["Compilations", "Jazz", "Rock"]
    );
    assert!(db
        .query_browser_pane(BrowserDimension::Performer, &[], None, None, false, None)
        .unwrap()
        .iter()
        .any(|b| b.value == "Pete Rodriguez Band"));
    assert!(db
        .query_browser_pane(BrowserDimension::Orchestra, &[], None, None, false, None)
        .unwrap()
        .iter()
        .any(|b| b.value == "All-Stars"));
    assert!(db
        .query_browser_pane(BrowserDimension::Work, &[], None, None, false, None)
        .unwrap()
        .iter()
        .any(|b| b.value == "Boogaloo Suite"));
    assert!(db
        .query_browser_pane(
            BrowserDimension::CatalogNumber,
            &[],
            None,
            None,
            false,
            None
        )
        .unwrap()
        .iter()
        .any(|b| b.value == "CAT-001"));
    let specs = db
        .query_browser_pane(BrowserDimension::AudioSpec, &[], None, None, false, None)
        .unwrap();
    assert!(!specs.is_empty());

    // Hygiene summary + filtering
    let summary = db.query_hygiene_summary(false).unwrap();
    assert_eq!(summary.leading_trailing_whitespace, 1);
    assert_eq!(summary.double_spaces, 1);
    assert_eq!(summary.duplicate_artist_variants, 2);
    assert_eq!(summary.missing_year, 1);
    assert_eq!(summary.missing_track_number, 1);

    let ws_tracks = db
        .query_tracks(&TrackQuery {
            hygiene_filter: Some(HygieneIssueKind::LeadingTrailingWhitespace),
            ..TrackQuery::default()
        })
        .unwrap();
    assert_eq!(ws_tracks.len(), 1);
    assert_eq!(ws_tracks[0].metadata.artist.as_deref(), Some(" Pete Rodriguez"));

    let dup_panes = db
        .query_browser_pane(
            BrowserDimension::Artist,
            &[],
            None,
            None,
            false,
            Some(HygieneIssueKind::DuplicateArtistVariants),
        )
        .unwrap();
    assert_eq!(dup_panes.len(), 2);
}

#[test]
fn compilation_v2_backfill_and_swinsian_browser_grouping() {
    use rusqlite::Connection;
    use tagdeck_core::db::UpsertTrackInput;
    use tagdeck_core::model::{
        AudioFormat, AudioProperties, TrackMetadata, COMPILATIONS_BUCKET_SENTINEL,
    };

    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("legacy_v2.sqlite");

    // 1. Create a genuine v2 database (tracks table WITHOUT the compilation column)
    {
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            r#"
            CREATE TABLE tracks (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                rel_path TEXT NOT NULL UNIQUE,
                file_size INTEGER NOT NULL,
                mtime_secs INTEGER NOT NULL,
                mtime_nanos INTEGER NOT NULL,
                in_staging INTEGER NOT NULL DEFAULT 0,
                format TEXT NOT NULL,
                duration_ms INTEGER NOT NULL DEFAULT 0,
                bitrate_kbps INTEGER,
                sample_rate_hz INTEGER,
                bit_depth INTEGER,
                channels INTEGER,
                title TEXT,
                artist TEXT,
                album_artist TEXT,
                album TEXT,
                genre TEXT,
                year INTEGER,
                date TEXT,
                track_number INTEGER,
                total_tracks INTEGER,
                disc_number INTEGER,
                total_discs INTEGER,
                composer TEXT,
                conductor TEXT,
                performer TEXT,
                orchestra TEXT,
                work TEXT,
                movement TEXT,
                disc_subtitle TEXT,
                grouping TEXT,
                label TEXT,
                catalog_number TEXT,
                comment TEXT,
                has_artwork INTEGER NOT NULL DEFAULT 0,
                artwork_count INTEGER NOT NULL DEFAULT 0,
                extra_tags_json TEXT NOT NULL DEFAULT '{}',
                date_added INTEGER NOT NULL
            );
            CREATE VIRTUAL TABLE tracks_fts USING fts5(
                title, artist, album_artist, album, composer, conductor,
                genre, disc_subtitle, grouping, work, label, rel_path,
                content='tracks', content_rowid='id',
                tokenize='unicode61 remove_diacritics 2'
            );
            CREATE TRIGGER tracks_ai AFTER INSERT ON tracks BEGIN
                INSERT INTO tracks_fts(
                    rowid, title, artist, album_artist, album, composer, conductor,
                    genre, disc_subtitle, grouping, work, label, rel_path
                ) VALUES (
                    new.id, new.title, new.artist, new.album_artist, new.album,
                    new.composer, new.conductor, new.genre, new.disc_subtitle,
                    new.grouping, new.work, new.label, new.rel_path
                );
            END;
            PRAGMA user_version = 2;
            "#,
        )
        .unwrap();
        conn.execute(
            "INSERT INTO tracks (
                rel_path, file_size, mtime_secs, mtime_nanos, in_staging,
                format, duration_ms, title, artist, album_artist, album,
                has_artwork, artwork_count, extra_tags_json, date_added
            ) VALUES (
                'Compilations/100 Best Adagios/01.flac', 1000, 1, 0, 0,
                'FLAC', 120000, 'Adagio', 'Sviatoslav Richter', 'Various Artists', '100 Best Adagios',
                0, 0, '{\"COMPILATION\":[\"1\"],\"REPLAYGAIN_TRACK_GAIN\":[\"-5 dB\"]}', 1000
            )",
            [],
        )
        .unwrap();
    }

    // 2. Reopen with LibraryDb::open -> v2->v3 migration must backfill compilation=1 and strip COMPILATION from extra_tags
    let mut db = LibraryDb::open(&db_path).unwrap();
    let migrated = db
        .get_track_by_rel_path("Compilations/100 Best Adagios/01.flac")
        .unwrap()
        .unwrap();
    assert!(migrated.metadata.compilation);
    assert!(!migrated.metadata.extra_tags.contains_key("COMPILATION"));
    assert_eq!(
        migrated.metadata.extra_tags.get("REPLAYGAIN_TRACK_GAIN"),
        Some(&vec!["-5 dB".to_string()])
    );

    // 3. Add a normal artist and a literal "Compilations" non-compilation artist to verify non-collision & pinning
    db.upsert_track(&UpsertTrackInput {
        rel_path: "8 mm/Songs/01.flac".to_string(),
        file_size: 1000,
        mtime_secs: 1,
        mtime_nanos: 0,
        in_staging: false,
        metadata: TrackMetadata {
            title: Some("Track".to_string()),
            artist: Some("8 mm".to_string()),
            album_artist: Some("8 mm".to_string()),
            album: Some("Songs".to_string()),
            compilation: false,
            ..TrackMetadata::default()
        },
        properties: AudioProperties {
            format: AudioFormat::Flac,
            duration_ms: 1000,
            ..AudioProperties::default()
        },
    })
    .unwrap();
    db.upsert_track(&UpsertTrackInput {
        rel_path: "Compilations Band/Debut/01.flac".to_string(),
        file_size: 1000,
        mtime_secs: 1,
        mtime_nanos: 0,
        in_staging: false,
        metadata: TrackMetadata {
            title: Some("Band Track".to_string()),
            artist: Some("Compilations".to_string()),
            album_artist: Some("Compilations".to_string()),
            album: Some("Debut".to_string()),
            compilation: false,
            ..TrackMetadata::default()
        },
        properties: AudioProperties {
            format: AudioFormat::Flac,
            duration_ms: 1000,
            ..AudioProperties::default()
        },
    })
    .unwrap();

    // Artist & AlbumArtist panes must pin COMPILATIONS_BUCKET_SENTINEL at index 0 and hide compilation artists
    for dim in [BrowserDimension::Artist, BrowserDimension::AlbumArtist] {
        let buckets = db
            .query_browser_pane(dim, &[], None, None, false, None)
            .unwrap();
        let vals: Vec<&str> = buckets.iter().map(|b| b.value.as_str()).collect();
        assert_eq!(vals[0], COMPILATIONS_BUCKET_SENTINEL);
        assert!(vals.contains(&"8 mm"));
        assert!(vals.contains(&"Compilations"));
        assert!(!vals.contains(&"Sviatoslav Richter"));
        assert!(!vals.contains(&"Various Artists"));
    }

    // Filtering by COMPILATIONS_BUCKET_SENTINEL cascades to Album pane and query_tracks without matching literal artist
    let comp_filter = vec![BrowserFilter {
        dimension: BrowserDimension::Artist,
        values: vec![COMPILATIONS_BUCKET_SENTINEL.to_string()],
    }];
    let comp_albums = db
        .query_browser_pane(BrowserDimension::Album, &comp_filter, None, None, false, None)
        .unwrap();
    assert_eq!(comp_albums.len(), 1);
    assert_eq!(comp_albums[0].value, "100 Best Adagios");

    let comp_tracks = db
        .query_tracks(&TrackQuery {
            filters: comp_filter,
            ..TrackQuery::default()
        })
        .unwrap();
    assert_eq!(comp_tracks.len(), 1);
    assert_eq!(comp_tracks[0].rel_path, "Compilations/100 Best Adagios/01.flac");
}

#[test]
fn multi_playlist_query_unions_and_deduplicates_tracks_and_browser_buckets() {
    use tagdeck_core::db::UpsertTrackInput;
    use tagdeck_core::model::{AudioFormat, AudioProperties, TrackMetadata};

    let mut db = LibraryDb::open_in_memory().unwrap();
    let mut ids = Vec::new();
    for (idx, album) in ["CD 1", "CD 2", "CD 3"].iter().enumerate() {
        let id = db
            .upsert_track(&UpsertTrackInput {
                rel_path: format!("Box/{album}/01.flac"),
                file_size: 1000,
                mtime_secs: 1,
                mtime_nanos: 0,
                in_staging: true,
                metadata: TrackMetadata {
                    title: Some(format!("Track {}", idx + 1)),
                    artist: Some("Berlin Phil".to_string()),
                    album: Some((*album).to_string()),
                    ..TrackMetadata::default()
                },
                properties: AudioProperties {
                    format: AudioFormat::Flac,
                    duration_ms: 1000,
                    ..AudioProperties::default()
                },
            })
            .unwrap();
        ids.push(id);
    }

    let pl1 = db.create_playlist("CD 1", true).unwrap();
    let pl2 = db.create_playlist("CD 2", true).unwrap();
    let pl3 = db.create_playlist("CD 3", true).unwrap();
    // Put track 0 in both pl1 and pl2 to verify deduplication
    db.add_tracks_to_playlist(pl1, &[ids[0]]).unwrap();
    db.add_tracks_to_playlist(pl2, &[ids[0], ids[1]]).unwrap();
    db.add_tracks_to_playlist(pl3, &[ids[2]]).unwrap();

    let tracks = db
        .query_tracks(&TrackQuery {
            playlist_ids: vec![pl1, pl2],
            include_staging: true,
            ..TrackQuery::default()
        })
        .unwrap();
    assert_eq!(tracks.len(), 2);

    let count = db
        .count_tracks(&TrackQuery {
            playlist_ids: vec![pl1, pl2],
            include_staging: true,
            ..TrackQuery::default()
        })
        .unwrap();
    assert_eq!(count, 2);

    let albums = db
        .query_browser_pane_for_playlists(
            BrowserDimension::Album,
            &[],
            None,
            &[pl1, pl2],
            true,
            None,
        )
        .unwrap();
    let album_names: Vec<&str> = albums.iter().map(|b| b.value.as_str()).collect();
    assert_eq!(album_names, vec!["CD 1", "CD 2"]);
}
