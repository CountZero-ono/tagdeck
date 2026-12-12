use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use tempfile::TempDir;

use tagdeck_core::model::{AudioFormat, AudioProperties, TrackMetadata, TrackRecord};
use tagdeck_core::volumio::{
    export_tracks_to_volumio_playlist, format_volumio_uri, normalize_volumio_base_url,
    volumio_ping, volumio_push_playlist, volumio_trigger_rescan, VolumioConfig, VolumioRescanMode,
};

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

    fn text(status: u16, body: &str) -> Self {
        Self {
            status,
            content_type: "text/plain; charset=utf-8",
            body: body.as_bytes().to_vec(),
        }
    }
}

#[derive(Clone, Debug)]
struct RecordedRequest {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: String,
}

fn spawn_mock_server<F>(
    max_requests: usize,
    handler: F,
) -> (
    String,
    Arc<Mutex<Vec<RecordedRequest>>>,
    thread::JoinHandle<()>,
)
where
    F: Fn(&str, &str, &HashMap<String, String>, &str) -> MockResponse + Send + Sync + 'static,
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
            let mut parts = req_line.split_whitespace();
            let method = parts.next().unwrap_or("GET").to_string();
            let path = parts.next().unwrap_or("/").to_string();

            let mut headers = HashMap::new();
            for line in lines {
                if let Some((k, v)) = line.split_once(':') {
                    headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
                }
            }

            recorded_clone.lock().unwrap().push(RecordedRequest {
                method: method.clone(),
                path: path.clone(),
                headers: headers.clone(),
                body: body_str.clone(),
            });

            let resp = handler(&method, &path, &headers, &body_str);
            let reason = match resp.status {
                200 => "OK",
                400 => "Bad Request",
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

    (format!("http://127.0.0.1:{}", addr.port()), recorded, handle)
}

fn sample_track(
    id: i64,
    rel_path: &str,
    title: Option<&str>,
    artist: Option<&str>,
    album_artist: Option<&str>,
    album: Option<&str>,
) -> TrackRecord {
    TrackRecord {
        id,
        rel_path: rel_path.to_string(),
        file_size: 1024,
        mtime_secs: 0,
        mtime_nanos: 0,
        in_staging: false,
        metadata: TrackMetadata {
            title: title.map(ToOwned::to_owned),
            artist: artist.map(ToOwned::to_owned),
            album_artist: album_artist.map(ToOwned::to_owned),
            album: album.map(ToOwned::to_owned),
            ..TrackMetadata::default()
        },
        properties: AudioProperties {
            duration_ms: 180_000,
            format: AudioFormat::Flac,
            ..AudioProperties::default()
        },
    }
}

#[test]
fn volumio_url_and_uri_formatting_validate_inputs() {
    assert_eq!(
        normalize_volumio_base_url("  http://volumio.local:3000/ ").unwrap(),
        "http://volumio.local:3000"
    );
    assert_eq!(
        normalize_volumio_base_url("https://player.lan///").unwrap(),
        "https://player.lan"
    );
    assert!(normalize_volumio_base_url("volumio.local").is_err());
    assert!(normalize_volumio_base_url("http://").is_err());

    assert_eq!(
        format_volumio_uri(Some(" /mnt/NAS/Music/ "), "Bach\\Goldberg/01 - Aria.flac").unwrap(),
        "mnt/NAS/Music/Bach/Goldberg/01 - Aria.flac"
    );
    assert_eq!(
        format_volumio_uri(None, "Bach/01.flac").unwrap(),
        "Bach/01.flac"
    );
    assert!(format_volumio_uri(Some("mnt/NAS"), "../escape.flac").is_err());
}

#[test]
fn volumio_ping_parses_system_info_and_stats_with_404_fallback() {
    let (base_url, reqs, handle) = spawn_mock_server(4, |_method, path, _headers, _body| {
        if path == "/api/v1/getSystemInfo" {
            MockResponse::json(
                200,
                r#"{"id":"vol-1","name":"Living Room","systemversion":"3.749","hardware":"pi"}"#,
            )
        } else if path == "/api/v1/collectionstats" {
            MockResponse::json(200, r#"{"artists":312,"albums":"845","songs":9420}"#)
        } else {
            MockResponse::json(404, r#"{"error":"not found"}"#)
        }
    });

    let cfg = VolumioConfig {
        base_url: base_url.clone(),
        uri_prefix: None,
        timeout_secs: 3,
    };
    let info = volumio_ping(&cfg).unwrap();
    assert_eq!(info.name.as_deref(), Some("Living Room"));
    assert_eq!(info.system_version.as_deref(), Some("3.749"));
    assert_eq!(info.artists, Some(312));
    assert_eq!(info.albums, Some(845));
    assert_eq!(info.songs, Some(9420));

    // Second server where /collectionstats returns 404 -> ping still succeeds!
    let (base_404, _reqs2, handle2) = spawn_mock_server(2, |_method, path, _headers, _body| {
        if path == "/api/v1/getSystemInfo" {
            MockResponse::json(200, r#"{"name":"Study","version":"4.0.1"}"#)
        } else {
            MockResponse::json(404, r#"{"error":"missing"}"#)
        }
    });
    let info2 = volumio_ping(&VolumioConfig {
        base_url: base_404,
        ..VolumioConfig::default()
    })
    .unwrap();
    assert_eq!(info2.name.as_deref(), Some("Study"));
    assert_eq!(info2.system_version.as_deref(), Some("4.0.1"));
    assert_eq!(info2.artists, None);
    assert_eq!(info2.albums, None);
    assert_eq!(info2.songs, None);

    // Exhaust unused mock slots on first server cleanly? Only 2 requests were sent to server 1;
    // drop listener/join only if all slots consumed, so test server 2's 2 slots and let's hit server 1 twice more via error path check or spawn exact 2 requests.
    drop(reqs);
    handle2.join().unwrap();
    // Consume remaining 2 slots on first mock server so join() finishes immediately.
    let _ = volumio_ping(&cfg);
    handle.join().unwrap();
}

#[test]
fn volumio_socketio_eio3_update_and_rescan_db() {
    let (base_url, reqs, handle) = spawn_mock_server(4, |method, path, _headers, _body| {
        if method == "GET" && path.starts_with("/socket.io/?EIO=3") {
            MockResponse::text(
                200,
                r#"97:0{"sid":"abc123","upgrades":[],"pingInterval":25000,"pingTimeout":5000}2:40"#,
            )
        } else if method == "POST" && path == "/socket.io/?EIO=3&transport=polling&b64=1&sid=abc123"
        {
            MockResponse::text(200, "ok")
        } else {
            MockResponse::text(404, "unexpected")
        }
    });

    let cfg = VolumioConfig {
        base_url,
        uri_prefix: None,
        timeout_secs: 3,
    };

    let msg1 = volumio_trigger_rescan(&cfg, VolumioRescanMode::UpdateDb).unwrap();
    assert_eq!(msg1, "Triggered Volumio updateDb");

    let msg2 = volumio_trigger_rescan(&cfg, VolumioRescanMode::RescanDb).unwrap();
    assert_eq!(msg2, "Triggered Volumio rescanDb");

    handle.join().unwrap();
    let rec = reqs.lock().unwrap();
    assert_eq!(rec.len(), 4);
    assert_eq!(rec[0].method, "GET");
    assert_eq!(rec[0].path, "/socket.io/?EIO=3&transport=polling&b64=1");
    assert_eq!(rec[1].method, "POST");
    assert_eq!(
        rec[1].path,
        "/socket.io/?EIO=3&transport=polling&b64=1&sid=abc123"
    );
    assert_eq!(rec[1].body, r#"14:42["updateDb"]"#);
    assert_eq!(
        rec[1].headers.get("content-type").map(String::as_str),
        Some("text/plain;charset=UTF-8")
    );
    assert_eq!(rec[3].method, "POST");
    assert_eq!(rec[3].body, r#"14:42["rescanDb"]"#);
}

#[test]
fn volumio_socketio_eio4_fallback_sends_connect_then_event() {
    let (base_url, reqs, handle) = spawn_mock_server(4, |method, path, _headers, _body| {
        if method == "GET" && path.starts_with("/socket.io/?EIO=3") {
            MockResponse::json(400, r#"{"code":5,"message":"Unsupported protocol version"}"#)
        } else if method == "GET" && path == "/socket.io/?EIO=4&transport=polling" {
            MockResponse::text(
                200,
                r#"0{"sid":"v4sid99","upgrades":[],"pingInterval":25000,"pingTimeout":20000}"#,
            )
        } else if method == "POST" && path == "/socket.io/?EIO=4&transport=polling&sid=v4sid99" {
            MockResponse::text(200, "ok")
        } else {
            MockResponse::text(404, "unexpected")
        }
    });

    let cfg = VolumioConfig {
        base_url,
        uri_prefix: None,
        timeout_secs: 3,
    };
    let msg = volumio_trigger_rescan(&cfg, VolumioRescanMode::UpdateDb).unwrap();
    assert_eq!(msg, "Triggered Volumio updateDb");

    handle.join().unwrap();
    let rec = reqs.lock().unwrap();
    assert_eq!(rec.len(), 4);
    assert_eq!(rec[0].path, "/socket.io/?EIO=3&transport=polling&b64=1");
    assert_eq!(rec[1].path, "/socket.io/?EIO=4&transport=polling");
    assert_eq!(rec[2].method, "POST");
    assert_eq!(rec[2].body, "40");
    assert_eq!(rec[3].method, "POST");
    assert_eq!(rec[3].body, r#"42["updateDb"]"#);
}

#[test]
fn volumio_push_playlist_emits_create_and_add_packets() {
    let (base_url, reqs, handle) = spawn_mock_server(4, |method, path, _headers, _body| {
        if method == "GET" && path.starts_with("/socket.io/?EIO=3") {
            MockResponse::text(200, r#"97:0{"sid":"plsid","upgrades":[]}2:40"#)
        } else if method == "POST" && path == "/socket.io/?EIO=3&transport=polling&b64=1&sid=plsid"
        {
            MockResponse::text(200, "ok")
        } else {
            MockResponse::text(404, "unexpected")
        }
    });

    let cfg = VolumioConfig {
        base_url,
        uri_prefix: Some("/mnt/NAS/Music/".to_string()),
        timeout_secs: 3,
    };
    let tracks = vec![
        sample_track(
            1,
            "Vivaldi/Seasons/01 - Spring.flac",
            Some("Spring"),
            Some("Il Giardino Armonico"),
            None,
            Some("The Four Seasons"),
        ),
        sample_track(
            2,
            "Vivaldi/Seasons/02 - Summer.flac",
            Some("Summer"),
            Some("Il Giardino Armonico"),
            None,
            Some("The Four Seasons"),
        ),
    ];

    let rep = volumio_push_playlist(&cfg, "Baroque Favorites", &tracks).unwrap();
    assert!(rep.pushed_to_server);
    assert_eq!(rep.track_count, 2);
    assert_eq!(rep.output_path, "Baroque Favorites");

    handle.join().unwrap();
    let rec = reqs.lock().unwrap();
    assert_eq!(rec.len(), 4);
    assert!(rec[1].body.contains(r#"42["createPlaylist""#));
    assert!(rec[1].body.contains(r#""name":"Baroque Favorites""#));
    assert!(rec[2].body.contains(r#"42["addToPlaylist""#));
    assert!(rec[2]
        .body
        .contains(r#""uri":"mnt/NAS/Music/Vivaldi/Seasons/01 - Spring.flac""#));
    assert!(rec[3]
        .body
        .contains(r#""uri":"mnt/NAS/Music/Vivaldi/Seasons/02 - Summer.flac""#));
}

#[test]
fn volumio_playlist_json_export_writes_atomically_with_fallbacks() {
    let tmp = TempDir::new().unwrap();
    let dest = tmp.path().join("playlists/classical.json");

    let tracks = vec![
        sample_track(
            1,
            "Vivaldi/Four Seasons/01 - Spring.flac",
            Some("Spring: I. Allegro"),
            Some("Il Giardino Armonico"),
            None,
            Some("The Four Seasons"),
        ),
        sample_track(
            2,
            "Bach\\Goldberg/01 - Aria.flac",
            None,
            None,
            Some("Glenn Gould"),
            None,
        ),
    ];

    let rep =
        export_tracks_to_volumio_playlist(&tracks, &dest, Some(" /mnt/NAS/Music/ ")).unwrap();
    assert_eq!(rep.track_count, 2);
    assert!(!rep.pushed_to_server);
    assert_eq!(rep.output_path, dest.to_string_lossy());

    let raw = fs::read_to_string(&dest).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let arr = parsed.as_array().unwrap();
    assert_eq!(arr.len(), 2);

    assert_eq!(arr[0]["service"], "mpd");
    assert_eq!(
        arr[0]["uri"],
        "mnt/NAS/Music/Vivaldi/Four Seasons/01 - Spring.flac"
    );
    assert_eq!(arr[0]["title"], "Spring: I. Allegro");
    assert_eq!(arr[0]["artist"], "Il Giardino Armonico");
    assert_eq!(arr[0]["album"], "The Four Seasons");

    assert_eq!(arr[1]["service"], "mpd");
    assert_eq!(arr[1]["uri"], "mnt/NAS/Music/Bach/Goldberg/01 - Aria.flac");
    assert_eq!(arr[1]["title"], "01 - Aria");
    assert_eq!(arr[1]["artist"], "Glenn Gould");
    assert_eq!(arr[1]["album"], "");

    // Ensure no leftover temp files remain
    let entries: Vec<_> = fs::read_dir(dest.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(entries, vec!["classical.json".to_string()]);
}
