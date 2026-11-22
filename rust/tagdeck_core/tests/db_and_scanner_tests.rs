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
