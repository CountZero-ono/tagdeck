use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, UNIX_EPOCH};

use tempfile::TempDir;

use tagdeck_core::cloud::{
    acoustid::{detect_fpcalc, identify_track_acoustid},
    artwork::{
        apply_cover_art, download_cover_art, fetch_cover_art_candidates, is_trusted_discogs_url,
        read_track_cover_art,
    },
    discogs, musicbrainz, CloudConfig, CloudProvider, CloudSearchQuery, CoverArtMode,
};
use tagdeck_core::db::{LibraryDb, UpsertTrackInput};
use tagdeck_core::journal::{commit_plan, plan_per_track_tag_batch, rollback_batch};
use tagdeck_core::lms::{export_tracks_to_m3u8, lms_ping, lms_trigger_rescan, LmsConfig, LmsRescanMode};
use tagdeck_core::model::{FieldPatch, TagPatch};
use tagdeck_core::path_engine::LibraryConfig;
use tagdeck_core::tagging::{read_track, TagWriteOptions};

#[derive(Clone)]
struct MockResponse {
    status: u16,
    content_type: &'static str,
    body: Vec<u8>,
}

impl MockResponse {
    fn json(status: u16, body: &str) -> Self {
        Self {
            status,
            content_type: "application/json",
            body: body.as_bytes().to_vec(),
        }
    }

    fn bytes(status: u16, content_type: &'static str, body: Vec<u8>) -> Self {
        Self {
            status,
            content_type,
            body,
        }
    }
}

#[derive(Clone, Debug)]
struct RecordedRequest {
    path: String,
    headers: HashMap<String, String>,
    body: String,
}

fn spawn_mock_server<F>(max_requests: usize, handler: F) -> (String, Arc<Mutex<Vec<RecordedRequest>>>, thread::JoinHandle<()>)
where
    F: Fn(&str, &HashMap<String, String>, &str) -> MockResponse + Send + Sync + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock server");
    let addr = listener.local_addr().unwrap();
    let recorded = Arc::new(Mutex::new(Vec::new()));
    let recorded_clone = Arc::clone(&recorded);

    let handle = thread::spawn(move || {
        for _ in 0..max_requests {
            let (mut stream, _) = match listener.accept() {
                Ok(s) => s,
                Err(_) => break,
            };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
            let mut raw = Vec::new();
            let mut buf = [0u8; 4096];
            let mut header_end = None;
            let mut content_len = 0usize;

            loop {
                let n = stream.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    break;
                }
                raw.extend_from_slice(&buf[..n]);
                if header_end.is_none() {
                    if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                        header_end = Some(pos + 4);
                        let hdr_str = String::from_utf8_lossy(&raw[..pos]);
                        for line in hdr_str.lines().skip(1) {
                            if let Some((k, v)) = line.split_once(':') {
                                if k.trim().eq_ignore_ascii_case("content-length") {
                                    content_len = v.trim().parse::<usize>().unwrap_or(0);
                                }
                            }
                        }
                    }
                }
                if let Some(hend) = header_end {
                    if raw.len() >= hend + content_len {
                        break;
                    }
                }
            }

            let hend = header_end.unwrap_or(raw.len());
            let head_str = String::from_utf8_lossy(&raw[..hend]).into_owned();
            let body_str = String::from_utf8_lossy(&raw[hend..]).into_owned();

            let mut lines = head_str.lines();
            let req_line = lines.next().unwrap_or("");
            let path = req_line.split_whitespace().nth(1).unwrap_or("/").to_string();
            let mut headers = HashMap::new();
            for line in lines {
                if let Some((k, v)) = line.split_once(':') {
                    headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
                }
            }

            recorded_clone.lock().unwrap().push(RecordedRequest {
                path: path.clone(),
                headers: headers.clone(),
                body: body_str.clone(),
            });

            let resp = handler(&path, &headers, &body_str);
            let reason = match resp.status {
                200 => "OK",
                404 => "Not Found",
                _ => "Error",
            };
            let header = format!(
                "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                resp.status,
                reason,
                resp.content_type,
                resp.body.len()
            );
            let _ = stream.write_all(header.as_bytes());
            let _ = stream.write_all(&resp.body);
            let _ = stream.flush();
        }
    });

    (format!("http://{addr}"), recorded, handle)
}

fn copy_fixture(name: &str, dest: &Path) {
    let src = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    if let Some(p) = dest.parent() {
        fs::create_dir_all(p).unwrap();
    }
    fs::copy(src, dest).unwrap();
}

fn minimal_jpeg(size: usize) -> Vec<u8> {
    let mut out = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F'];
    out.resize(size.max(32), 0x42);
    out[size.max(32) - 2] = 0xFF;
    out[size.max(32) - 1] = 0xD9;
    out
}

fn seed_track(db: &mut LibraryDb, root: &Path, rel_path: &str) -> i64 {
    let abs = root.join(rel_path);
    let (meta, props) = read_track(&abs).unwrap();
    let fs_meta = fs::metadata(&abs).unwrap();
    let file_size = fs_meta.len();
    let dur = fs_meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .unwrap_or_default();
    db.upsert_track(&UpsertTrackInput {
        rel_path: rel_path.to_string(),
        file_size,
        mtime_secs: dur.as_secs() as i64,
        mtime_nanos: dur.subsec_nanos(),
        in_staging: false,
        metadata: meta,
        properties: props,
    })
    .unwrap()
}

#[test]
fn musicbrainz_search_and_classical_release_detail_with_rate_limit() {
    let (base_url, reqs, handle) = spawn_mock_server(2, |path, _, _| {
        if path.starts_with("/ws/2/release?") {
            MockResponse::json(
                200,
                r#"{
                    "releases": [{
                        "id": "mb-rel-1",
                        "score": 98,
                        "title": "The Four Seasons",
                        "date": "1994",
                        "country": "DE",
                        "track-count": 12,
                        "artist-credit": [{"name": "Il Giardino Armonico", "artist": {"id": "mb-art-1", "name": "Il Giardino Armonico"}}],
                        "label-info": [{"catalog-number": "4509-97671-2", "label": {"name": "Teldec"}}],
                        "media": [{"position": 1, "track-count": 12}]
                    }]
                }"#,
            )
        } else {
            MockResponse::json(
                200,
                r#"{
                    "id": "mb-rel-1",
                    "title": "The Four Seasons",
                    "date": "1994-05-01",
                    "country": "DE",
                    "genres": [{"name": "Classical"}],
                    "artist-credit": [{"name": "Il Giardino Armonico", "artist": {"id": "mb-art-1", "name": "Il Giardino Armonico"}}],
                    "label-info": [{"catalog-number": "4509-97671-2", "label": {"name": "Teldec"}}],
                    "media": [{
                        "position": 1,
                        "title": "Concerti Op. 8",
                        "track-count": 1,
                        "tracks": [{
                            "position": 1,
                            "title": "Concerto No. 1 in E major 'Spring': I. Allegro",
                            "length": 205000,
                            "recording": {
                                "id": "mb-rec-1",
                                "title": "Spring: I. Allegro",
                                "relations": [
                                    {"type": "conductor", "target-type": "artist", "artist": {"name": "Giovanni Antonini"}},
                                    {"type": "instrument", "attributes": ["orchestra"], "target-type": "artist", "artist": {"name": "Il Giardino Armonico"}},
                                    {"type": "performance", "target-type": "work", "work": {
                                        "title": "Le quattro stagioni, op. 8",
                                        "relations": [
                                            {"type": "composer", "target-type": "artist", "artist": {"name": "Antonio Vivaldi"}}
                                        ]
                                    }}
                                ]
                            }
                        }]
                    }]
                }"#,
            )
        }
    });

    let cfg = CloudConfig {
        musicbrainz_base_url: base_url,
        min_request_spacing_ms: 120,
        ..CloudConfig::default()
    };

    let t0 = Instant::now();
    let summaries = musicbrainz::search_releases(
        &cfg,
        &CloudSearchQuery {
            artist: Some("Il Giardino Armonico".to_string()),
            album: Some("Four Seasons".to_string()),
            limit: 5,
            ..CloudSearchQuery::default()
        },
    )
    .unwrap();
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].release_id, "mb-rel-1");
    assert_eq!(summaries[0].catalog_number.as_deref(), Some("4509-97671-2"));

    let detail = musicbrainz::fetch_release_detail(&cfg, "mb-rel-1").unwrap();
    let elapsed = t0.elapsed();
    assert!(elapsed >= Duration::from_millis(100));

    assert_eq!(detail.album_artist, "Il Giardino Armonico");
    assert_eq!(detail.genre.as_deref(), Some("Classical"));
    assert_eq!(detail.label.as_deref(), Some("Teldec"));
    assert_eq!(detail.release_mbid.as_deref(), Some("mb-rel-1"));
    assert_eq!(detail.artist_mbid.as_deref(), Some("mb-art-1"));
    assert_eq!(detail.tracks.len(), 1);
    let tr = &detail.tracks[0];
    assert_eq!(tr.composer.as_deref(), Some("Antonio Vivaldi"));
    assert_eq!(tr.conductor.as_deref(), Some("Giovanni Antonini"));
    assert_eq!(tr.orchestra.as_deref(), Some("Il Giardino Armonico"));
    assert_eq!(tr.work.as_deref(), Some("Le quattro stagioni, op. 8"));
    assert_eq!(tr.disc_subtitle.as_deref(), Some("Concerti Op. 8"));
    assert_eq!(tr.recording_mbid.as_deref(), Some("mb-rec-1"));

    handle.join().unwrap();
    let rec = reqs.lock().unwrap();
    assert_eq!(rec.len(), 2);
    assert!(rec[0].path.starts_with("/ws/2/release"));
    assert!(rec[0].headers.get("user-agent").unwrap().contains("TagDeck"));
}

#[test]
fn discogs_requires_token_and_parses_classical_extraartists_and_positions() {
    let mut cfg = CloudConfig {
        min_request_spacing_ms: 0,
        ..CloudConfig::default()
    };
    let err = discogs::search_releases(
        &cfg,
        &CloudSearchQuery {
            album: Some("Mahler 9".to_string()),
            ..CloudSearchQuery::default()
        },
    )
    .unwrap_err();
    assert!(err.to_string().contains("Token"));

    let (base_url, reqs, handle) = spawn_mock_server(2, |path, _, _| {
        if path.starts_with("/database/search") {
            MockResponse::json(
                200,
                r#"{
                    "results": [{
                        "id": 998877,
                        "title": "Herbert von Karajan (2) - Mahler: Symphony No. 9",
                        "year": "1982",
                        "country": "Germany",
                        "label": ["Deutsche Grammophon"],
                        "catno": "410 726-2"
                    }]
                }"#,
            )
        } else {
            MockResponse::json(
                200,
                r#"{
                    "id": 998877,
                    "title": "Symphony No. 9",
                    "year": 1982,
                    "country": "Germany",
                    "genres": ["Classical"],
                    "artists": [{"name": "Berliner Philharmoniker (2)"}],
                    "labels": [{"name": "Deutsche Grammophon", "catno": "410 726-2"}],
                    "extraartists": [
                        {"name": "Gustav Mahler", "role": "Composed By"},
                        {"name": "Herbert von Karajan", "role": "Conductor"}
                    ],
                    "tracklist": [
                        {"type_": "heading", "title": "Symphony No. 9 in D major"},
                        {"type_": "track", "position": "CD2-03", "title": "III. Rondo-Burleske", "duration": "12:15"}
                    ],
                    "images": [
                        {"type": "primary", "uri": "https://img.example.org/front.jpg", "uri150": "https://img.example.org/t.jpg", "width": 600, "height": 600}
                    ]
                }"#,
            )
        }
    });

    cfg.discogs_base_url = base_url;
    cfg.discogs_token = Some("secret-token".to_string());

    let summaries = discogs::search_releases(
        &cfg,
        &CloudSearchQuery {
            album: Some("Symphony No. 9".to_string()),
            limit: 5,
            ..CloudSearchQuery::default()
        },
    )
    .unwrap();
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].artist, "Herbert von Karajan");

    let detail = discogs::fetch_release_detail(&cfg, "998877").unwrap();
    assert_eq!(detail.album_artist, "Berliner Philharmoniker");
    assert_eq!(detail.total_discs, 2);
    assert_eq!(detail.tracks[0].disc_number, 2);
    assert_eq!(detail.tracks[0].track_number, 3);
    assert_eq!(detail.tracks[0].composer.as_deref(), Some("Gustav Mahler"));
    assert_eq!(detail.tracks[0].conductor.as_deref(), Some("Herbert von Karajan"));
    assert_eq!(detail.tracks[0].work.as_deref(), Some("Symphony No. 9 in D major"));
    assert_eq!(detail.tracks[0].duration_ms, Some(735_000));
    assert_eq!(detail.cover_art_urls.len(), 1);
    assert!(detail.cover_art_urls[0].is_front);

    handle.join().unwrap();
    let rec = reqs.lock().unwrap();
    assert_eq!(
        rec[0].headers.get("authorization").map(String::as_str),
        Some("Discogs token=secret-token")
    );
}

#[test]
fn acoustid_graceful_missing_fpcalc_and_mock_lookup() {
    let missing = detect_fpcalc(Some("/nonexistent/fpcalc_binary_missing"));
    assert!(!missing.available);
    assert!(missing.resolved_path.is_none());

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        let tmp = TempDir::new().unwrap();
        let fake_fpcalc = tmp.path().join("fpcalc");
        fs::write(
            &fake_fpcalc,
            "#!/bin/sh\nif [ \"$1\" = \"-version\" ]; then echo 'fpcalc version 1.5.1'; exit 0; fi\necho '{\"duration\": 205, \"fingerprint\": \"AQAA_MOCK_FP\"}'\n",
        )
        .unwrap();
        let mut perms = fs::metadata(&fake_fpcalc).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&fake_fpcalc, perms).unwrap();

        let audio = tmp.path().join("track.flac");
        copy_fixture("padded.flac", &audio);

        let (base_url, _, handle) = spawn_mock_server(1, |_, _, _| {
            MockResponse::json(
                200,
                r#"{
                    "status": "ok",
                    "results": [{
                        "score": 0.94,
                        "recordings": [{
                            "artists": [{"name": "Antonio Vivaldi"}],
                            "releasegroups": [{
                                "title": "The Four Seasons",
                                "releases": [{
                                    "id": "mb-acoustid-rel-1",
                                    "title": "The Four Seasons",
                                    "country": "GB",
                                    "date": {"year": 1994},
                                    "medium_count": 1,
                                    "track_count": 12
                                }]
                            }]
                        }]
                    }]
                }"#,
            )
        });

        let cfg = CloudConfig {
            acoustid_base_url: base_url,
            acoustid_api_key: Some("test-key".to_string()),
            fpcalc_path: Some(fake_fpcalc.to_string_lossy().into_owned()),
            min_request_spacing_ms: 0,
            ..CloudConfig::default()
        };

        let st = detect_fpcalc(cfg.fpcalc_path.as_deref());
        assert!(st.available);
        let matches = identify_track_acoustid(&cfg, &audio).unwrap();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].provider, CloudProvider::MusicBrainz);
        assert_eq!(matches[0].release_id, "mb-acoustid-rel-1");
        assert_eq!(matches[0].score, 94);

        handle.join().unwrap();
    }
}

#[test]
fn cover_art_sidecar_and_flac_inplace_vs_overflow_and_mp3_roundtrip() {
    let tmp = TempDir::new().unwrap();
    let lib_root = tmp.path().join("lib");
    fs::create_dir_all(&lib_root).unwrap();

    copy_fixture("padded.flac", &lib_root.join("AlbumA/01.flac"));
    copy_fixture("unpadded.flac", &lib_root.join("AlbumB/01.flac"));
    copy_fixture("sample.mp3", &lib_root.join("AlbumC/01.mp3"));

    let config = LibraryConfig::new(&lib_root);
    let mut db = LibraryDb::open_in_memory().unwrap();
    let id_padded = seed_track(&mut db, &lib_root, "AlbumA/01.flac");
    let id_unpadded = seed_track(&mut db, &lib_root, "AlbumB/01.flac");
    let id_mp3 = seed_track(&mut db, &lib_root, "AlbumC/01.mp3");

    let small_jpg = minimal_jpeg(256);
    let large_jpg = minimal_jpeg(8192);
    let small_clone = small_jpg.clone();

    let (base_url, _, handle) = spawn_mock_server(4, move |path, _, _| {
        if path == "/release/mb-404" {
            MockResponse::json(404, "{}")
        } else if path == "/release/mb-ok" {
            MockResponse::json(
                200,
                r#"{"images":[{"front":true,"types":["Front"],"image":"http://example/front.jpg"}]}"#,
            )
        } else if path == "/bad.html" {
            MockResponse::bytes(200, "text/html", b"<html>not an image</html>".to_vec())
        } else {
            MockResponse::bytes(200, "image/jpeg", small_clone.clone())
        }
    });

    let cfg = CloudConfig {
        cover_art_base_url: base_url.clone(),
        min_request_spacing_ms: 0,
        ..CloudConfig::default()
    };

    assert!(fetch_cover_art_candidates(&cfg, CloudProvider::MusicBrainz, "mb-404")
        .unwrap()
        .is_empty());
    let cands = fetch_cover_art_candidates(&cfg, CloudProvider::MusicBrainz, "mb-ok").unwrap();
    assert_eq!(cands.len(), 1);
    assert!(cands[0].is_front);

    // Reject HTML payload
    assert!(download_cover_art(&cfg, &format!("{base_url}/bad.html")).is_err());

    let (mime, downloaded) =
        download_cover_art(&cfg, &format!("{base_url}/front.jpg")).unwrap();
    assert_eq!(mime, "image/jpeg");
    assert_eq!(downloaded, small_jpg);
    handle.join().unwrap();

    // 1) Sidecar front.jpg
    let sidecar_rep = apply_cover_art(
        &db,
        &config,
        &[id_padded],
        &mime,
        &downloaded,
        CoverArtMode::SidecarFrontFile,
        &TagWriteOptions::default(),
    )
    .unwrap();
    assert_eq!(sidecar_rep.files_written, 1);
    assert!(lib_root.join("AlbumA/front.jpg").is_file());
    let art_sidecar = read_track_cover_art(&db, &config, id_padded)
        .unwrap()
        .unwrap();
    assert_eq!(art_sidecar.source, "front.jpg");
    assert_eq!(art_sidecar.bytes, small_jpg);

    // 2) Embedded in padded FLAC (should fit in-place!)
    let flac_in_rep = apply_cover_art(
        &db,
        &config,
        &[id_padded],
        &mime,
        &small_jpg,
        CoverArtMode::EmbedInAudio,
        &TagWriteOptions::default(),
    )
    .unwrap();
    assert_eq!(flac_in_rep.tracks_updated, 1);
    assert_eq!(flac_in_rep.in_place_flac_writes, 1);
    let art_emb = read_track_cover_art(&db, &config, id_padded)
        .unwrap()
        .unwrap();
    assert_eq!(art_emb.source, "embedded");
    assert_eq!(art_emb.bytes, small_jpg);

    // 3) Embedded in unpadded FLAC with 8KB image (overflow -> atomic rewrite + fresh padding)
    let flac_ov_rep = apply_cover_art(
        &db,
        &config,
        &[id_unpadded],
        &mime,
        &large_jpg,
        CoverArtMode::EmbedInAudio,
        &TagWriteOptions::default(),
    )
    .unwrap();
    assert_eq!(flac_ov_rep.tracks_updated, 1);
    assert_eq!(flac_ov_rep.in_place_flac_writes, 0);
    let art_ov = read_track_cover_art(&db, &config, id_unpadded)
        .unwrap()
        .unwrap();
    assert_eq!(art_ov.bytes, large_jpg);

    // 4) Embedded in MP3 via lofty_io
    let mp3_rep = apply_cover_art(
        &db,
        &config,
        &[id_mp3],
        &mime,
        &small_jpg,
        CoverArtMode::EmbedInAudio,
        &TagWriteOptions::default(),
    )
    .unwrap();
    assert_eq!(mp3_rep.tracks_updated, 1);
    let art_mp3 = read_track_cover_art(&db, &config, id_mp3)
        .unwrap()
        .unwrap();
    assert_eq!(art_mp3.bytes, small_jpg);
}

#[test]
fn per_track_cloud_merge_commits_and_rolls_back_atomically() {
    let tmp = TempDir::new().unwrap();
    let lib_root = tmp.path().join("lib");
    copy_fixture("padded.flac", &lib_root.join("01.flac"));
    copy_fixture("padded.flac", &lib_root.join("02.flac"));

    let config = LibraryConfig::new(&lib_root);
    let mut db = LibraryDb::open_in_memory().unwrap();
    let id1 = seed_track(&mut db, &lib_root, "01.flac");
    let id2 = seed_track(&mut db, &lib_root, "02.flac");

    let mut p1 = TagPatch {
        title: FieldPatch::Set("Spring I".to_string()),
        track_number: FieldPatch::Set(1),
        ..TagPatch::default()
    };
    p1.extra_set
        .insert("MUSICBRAINZ_TRACKID".to_string(), vec!["rec-1".to_string()]);

    let mut p2 = TagPatch {
        title: FieldPatch::Set("Spring II".to_string()),
        track_number: FieldPatch::Set(2),
        ..TagPatch::default()
    };
    p2.extra_set
        .insert("MUSICBRAINZ_TRACKID".to_string(), vec!["rec-2".to_string()]);

    let plan = plan_per_track_tag_batch(
        &db,
        &config,
        &[(id1, p1), (id2, p2)],
        "Cloud Merge",
    )
    .unwrap();
    assert_eq!(plan.operations.len(), 2);

    let commit = commit_plan(&mut db, &config, &plan, &TagWriteOptions::default()).unwrap();
    assert_eq!(commit.applied, 2);
    assert_eq!(commit.in_place_flac_writes, 2);

    let t1 = db.get_track_by_id(id1).unwrap().unwrap();
    let t2 = db.get_track_by_id(id2).unwrap().unwrap();
    assert_eq!(t1.metadata.title.as_deref(), Some("Spring I"));
    assert_eq!(t2.metadata.title.as_deref(), Some("Spring II"));
    assert_eq!(
        t1.metadata.extra_tags.get("MUSICBRAINZ_TRACKID"),
        Some(&vec!["rec-1".to_string()])
    );

    let rb = rollback_batch(&mut db, &config, &commit.batch_id, &TagWriteOptions::default()).unwrap();
    assert_eq!(rb.rolled_back, 2);
    let t1_after = db.get_track_by_id(id1).unwrap().unwrap();
    assert!(!t1_after.metadata.extra_tags.contains_key("MUSICBRAINZ_TRACKID"));
}

#[test]
fn lms_jsonrpc_ping_rescan_and_m3u8_posix_export() {
    let (base_url, reqs, handle) = spawn_mock_server(2, |path, _, body| {
        assert_eq!(path, "/jsonrpc.js");
        if body.contains("serverstatus") {
            MockResponse::json(
                200,
                r#"{"id":1,"result":{"version":"9.0.1","info total songs":12345,"info total albums":980,"info total artists":410,"rescan":0}}"#,
            )
        } else {
            MockResponse::json(200, r#"{"id":1,"result":{}}"#)
        }
    });

    let cfg = LmsConfig {
        base_url,
        username: Some("admin".to_string()),
        password: Some("secret".to_string()),
        timeout_secs: 5,
    };

    let status = lms_ping(&cfg).unwrap();
    assert_eq!(status.version.as_deref(), Some("9.0.1"));
    assert_eq!(status.total_songs, Some(12345));
    assert_eq!(status.total_albums, Some(980));
    assert!(!status.rescanning);

    let rescan_msg = lms_trigger_rescan(&cfg, LmsRescanMode::Incremental).unwrap();
    assert!(rescan_msg.contains("rescan"));

    handle.join().unwrap();
    let rec = reqs.lock().unwrap();
    assert_eq!(rec.len(), 2);
    assert!(rec[0].body.contains("serverstatus"));
    assert!(rec[1].body.contains("rescan"));
    assert!(rec[0]
        .headers
        .get("authorization")
        .unwrap()
        .starts_with("Basic "));

    // M3U8 export with local -> server POSIX mapping
    let tmp = TempDir::new().unwrap();
    let lib_root = tmp.path().join("mnt_music");
    copy_fixture("padded.flac", &lib_root.join("Vivaldi/Four Seasons/01 - Spring.flac"));

    let lib_cfg = LibraryConfig::new(&lib_root).with_server_root("/srv/music");
    let mut db = LibraryDb::open_in_memory().unwrap();
    let id1 = seed_track(&mut db, &lib_root, "Vivaldi/Four Seasons/01 - Spring.flac");

    let patch = TagPatch {
        artist: FieldPatch::Set("Il Giardino Armonico".to_string()),
        title: FieldPatch::Set("Spring: I. Allegro".to_string()),
        ..TagPatch::default()
    };
    let plan = plan_per_track_tag_batch(&db, &lib_cfg, &[(id1, patch)], "Tag").unwrap();
    commit_plan(&mut db, &lib_cfg, &plan, &TagWriteOptions::default()).unwrap();

    let tracks = db.get_tracks_by_ids(&[id1]).unwrap();
    let m3u8_path = tmp.path().join("exports/classical.m3u8");
    let rep = export_tracks_to_m3u8(&lib_cfg, &tracks, &m3u8_path, true).unwrap();
    assert_eq!(rep.track_count, 1);
    assert!(rep.used_server_paths);

    let content = fs::read_to_string(&m3u8_path).unwrap();
    assert!(content.starts_with("#EXTM3U\n"));
    assert!(content.contains("Il Giardino Armonico - Spring: I. Allegro\n"));
    assert!(content.contains("/srv/music/Vivaldi/Four Seasons/01 - Spring.flac\n"));
}

#[test]
fn muse_audit_hardening_discogs_token_guard_and_mp3_multi_extra() {
    let api_base = "https://api.discogs.com";
    assert!(is_trusted_discogs_url("https://i.discogs.com/abc/front.jpg", api_base));
    assert!(is_trusted_discogs_url("https://discogs.com/img.jpg", api_base));
    assert!(is_trusted_discogs_url("https://api.discogs.com/releases/1", api_base));
    // Must reject query-string spoofing, prefix spoofing, and plain HTTP on public discogs domains
    assert!(!is_trusted_discogs_url(
        "https://evil.example/img.jpg?ref=discogs.com",
        api_base
    ));
    assert!(!is_trusted_discogs_url(
        "https://api.discogs.com.evil.example/releases/1",
        api_base
    ));
    assert!(!is_trusted_discogs_url("http://i.discogs.com/img.jpg", api_base));

    // Verify download_cover_art does NOT leak discogs_token to untrusted host containing "discogs.com" in query
    let jpg_bytes = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F'];
    let jpg_resp = jpg_bytes.clone();
    let (mock_url, reqs, handle) = spawn_mock_server(1, move |_, _, _| {
        MockResponse::bytes(200, "image/jpeg", jpg_resp.clone())
    });
    let cfg = CloudConfig {
        discogs_token: Some("SUPER_SECRET_PAT".to_string()),
        min_request_spacing_ms: 0,
        ..CloudConfig::default()
    };
    let (_, got) = download_cover_art(&cfg, &format!("{mock_url}/art.jpg?from=discogs.com")).unwrap();
    assert_eq!(got, jpg_bytes);
    handle.join().unwrap();
    let recorded = reqs.lock().unwrap();
    assert!(!recorded[0].headers.contains_key("authorization"));

    // Verify MP3 multi-value extra_set preserves all values joined with "; "
    let tmp = TempDir::new().unwrap();
    let lib_root = tmp.path().join("lib");
    copy_fixture("sample.mp3", &lib_root.join("01.mp3"));
    let config = LibraryConfig::new(&lib_root);
    let mut db = LibraryDb::open_in_memory().unwrap();
    let mp3_id = seed_track(&mut db, &lib_root, "01.mp3");

    let mut mp3_patch = TagPatch::default();
    mp3_patch.extra_set.insert(
        "SOLOISTS".to_string(),
        vec!["Martha Argerich".to_string(), "Claudio Abbado".to_string()],
    );
    let plan = plan_per_track_tag_batch(&db, &config, &[(mp3_id, mp3_patch)], "MP3 Extra").unwrap();
    let commit = commit_plan(&mut db, &config, &plan, &TagWriteOptions::default()).unwrap();
    assert_eq!(commit.applied, 1);

    let (re_read, _) = read_track(&lib_root.join("01.mp3")).unwrap();
    assert_eq!(
        re_read.extra_tags.get("SOLOISTS"),
        Some(&vec!["Martha Argerich; Claudio Abbado".to_string()])
    );
}

#[test]
fn lrclib_get_synced_search_fallback_instrumental_and_404() {
    use tagdeck_core::cloud::lyrics::{
        fetch_lyrics_for_tracks, write_lrc_sidecar, LyricsMatchStatus,
    };

    let tmp = TempDir::new().unwrap();
    let lib_root = tmp.path().join("lib");
    fs::create_dir_all(&lib_root).unwrap();
    copy_fixture("padded.flac", &lib_root.join("01.flac"));
    copy_fixture("padded.flac", &lib_root.join("02.flac"));
    copy_fixture("padded.flac", &lib_root.join("03.flac"));
    copy_fixture("padded.flac", &lib_root.join("04.flac"));

    let config = LibraryConfig::new(&lib_root);
    let mut db = LibraryDb::open_in_memory().unwrap();

    for (file, title, artist) in [
        ("01.flac", "Exact Synced", "Miles"),
        ("02.flac", "Search Fallback", "Coltrane"),
        ("03.flac", "Pure Instrumental", "Bach"),
        ("04.flac", "Missing Song", "Nobody"),
    ] {
        tagdeck_core::tagging::write_track_patch(
            &lib_root.join(file),
            &TagPatch {
                title: FieldPatch::Set(title.to_string()),
                artist: FieldPatch::Set(artist.to_string()),
                album: FieldPatch::Set("Test Album".to_string()),
                ..TagPatch::default()
            },
            &TagWriteOptions::default(),
        )
        .unwrap();
    }

    let id1 = seed_track(&mut db, &lib_root, "01.flac");
    let id2 = seed_track(&mut db, &lib_root, "02.flac");
    let id3 = seed_track(&mut db, &lib_root, "03.flac");
    let id4 = seed_track(&mut db, &lib_root, "04.flac");

    // 01: /api/get -> 200 synced
    // 02: /api/get -> 404, /api/search -> 200 plain
    // 03: /api/get -> 200 instrumental
    // 04: /api/get -> 404, /api/search -> 200 []
    let (mock_url, _reqs, handle) = spawn_mock_server(6, |path, _headers, _body| {
        if path.starts_with("/api/get") && path.contains("Exact") {
            MockResponse::json(
                200,
                r#"{"trackName":"Exact Synced","artistName":"Miles","albumName":"Test Album","duration":120.0,"instrumental":false,"plainLyrics":"Hello world","syncedLyrics":"[00:01.00] Hello world"}"#,
            )
        } else if path.starts_with("/api/get") && path.contains("Pure") {
            MockResponse::json(
                200,
                r#"{"trackName":"Pure Instrumental","artistName":"Bach","albumName":"Test Album","duration":120.0,"instrumental":true,"plainLyrics":null,"syncedLyrics":null}"#,
            )
        } else if path.starts_with("/api/get") {
            MockResponse::json(404, r#"{"message":"Not found"}"#)
        } else if path.starts_with("/api/search") && path.contains("Search") {
            MockResponse::json(
                200,
                r#"[{"trackName":"Search Fallback","artistName":"Coltrane","albumName":"Test Album","duration":120.0,"instrumental":false,"plainLyrics":"Fallback lyrics","syncedLyrics":null}]"#,
            )
        } else {
            MockResponse::json(200, "[]")
        }
    });

    let cloud_cfg = CloudConfig {
        lrclib_base_url: mock_url,
        min_request_spacing_ms: 0,
        ..CloudConfig::default()
    };

    let results =
        fetch_lyrics_for_tracks(&db, &config, &cloud_cfg, &[id1, id2, id3, id4]).unwrap();
    handle.join().unwrap();

    assert_eq!(results.len(), 4);
    assert_eq!(results[0].status, LyricsMatchStatus::Synced);
    assert_eq!(results[0].synced_lyrics.as_deref(), Some("[00:01.00] Hello world"));
    assert_eq!(results[1].status, LyricsMatchStatus::Plain);
    assert_eq!(results[1].plain_lyrics.as_deref(), Some("Fallback lyrics"));
    assert_eq!(results[2].status, LyricsMatchStatus::Instrumental);
    assert_eq!(results[3].status, LyricsMatchStatus::NotFound);

    // Sidecar .lrc atomic write
    let lrc_path = write_lrc_sidecar(&lib_root.join("01.flac"), "[00:01.00] Hello world").unwrap();
    assert_eq!(lrc_path, lib_root.join("01.lrc"));
    assert_eq!(fs::read_to_string(&lrc_path).unwrap(), "[00:01.00] Hello world");
}
