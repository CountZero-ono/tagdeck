# TagDeck Implementation Plan: Volumio Integration & CUE + Lossless Image Splitting

> **For Neon (Planner) + Hydrogen (Executor):** Execute Feature 1 and Feature 2 sequentially. Never test against live `/mnt/music`; all tests must run against synthetic offline fixtures and local `TcpListener` mocks. Update `.antigravity.md` upon completion.

**Goal:** Add (1) Volumio server integration (connection test, incremental update/full rescan, optional auto-update, and Volumio JSON playlist export) and (2) automatic CUE + single-file lossless image splitting on Staging ingest (preserving original source/torrent folders untouched).

**Architecture:** Both features extend `rust/tagdeck_core`, expose typed DTOs through `rust/src/api/library.rs` + `flutter_rust_bridge`, and integrate cleanly into the existing Flutter UI (`IntegrationsDialog`, `LibraryController`, `ui_prefs.json`, and Staging ingest).

**Locked Invariants (from `.antigravity.md`):**
- Pure synchronous Rust in `tagdeck_core` using existing `ureq` (`rustls`) — do NOT pull in Tokio or heavy async runtimes.
- Local SQLite on SSD only; same-mount `<library_root>/.tagdeck_staging/` for atomic moves.
- Cross-platform Windows-safe filename sanitization + NFC Unicode normalization.
- `ui_prefs.json` written with `0600` permissions on POSIX.

---

## Feature 1: Volumio Integration

### Scope
1. **Rust Core (`rust/tagdeck_core/src/volumio.rs`):**
   - `VolumioConfig { base_url: String, uri_prefix: Option<String>, timeout_secs: u64 }`
   - `VolumioRescanMode { UpdateDb, RescanDb }`
   - `VolumioSystemInfo { name: Option<String>, system_version: Option<String>, artists: Option<u64>, albums: Option<u64>, songs: Option<u64> }`
   - `VolumioPlaylistExportReport { output_path: String, track_count: usize, pushed_to_server: bool }`
   - **Ping (`volumio_ping`):**
     - Normalize `base_url` (`http://` or `https://`, strip trailing `/`).
     - `GET <base_url>/api/v1/getSystemInfo` (extract `name`, `systemversion`/`version`).
     - Best-effort `GET <base_url>/api/v1/collectionstats` (extract `artists`, `albums`, `songs`; tolerate missing/404 gracefully).
   - **Library Update / Rescan (`volumio_trigger_rescan`):**
     - Volumio's `updateDb` / `rescanDb` are Socket.IO events (Engine.IO v3/v4 on port 3000 or same base URL).
     - Implement a minimal synchronous Engine.IO HTTP-polling emitter over `ureq`:
       1. `GET <base_url>/socket.io/?EIO=3&transport=polling` → parse `sid` from handshake JSON.
       2. `POST <base_url>/socket.io/?EIO=3&transport=polling&sid=<sid>` with body `42["updateDb"]` (or `42["rescanDb"]`).
     - Return a clear human-readable confirmation string or structured error.
   - **Volumio Playlist Export (`export_tracks_to_volumio_playlist`):**
     - Write atomic JSON array (`.tmp` + rename) matching Volumio's `/data/playlist/<name>` schema:
       ```json
       [
         {
           "service": "mpd",
           "uri": "mnt/NAS/Music/Artist/Album/01 - Track.flac",
           "title": "Track",
           "artist": "Artist",
           "album": "Album"
         }
       ]
       ```
     - Map each track's `rel_path` (POSIX forward slashes) onto `uri_prefix` (trimmed of leading/trailing slashes; e.g. `mnt/NAS/Music`).
     - Optional direct push helper (`volumio_push_playlist`): emit `createPlaylist` + `addToPlaylist` via the same Engine.IO polling helper when requested.
   - Export module from `rust/tagdeck_core/src/lib.rs`.

2. **FRB Bindings & Dart State:**
   - Expose DTOs and functions in `rust/src/api/library.rs`:
     - `volumio_ping(cfg)`
     - `volumio_trigger_rescan(cfg, mode)`
     - `export_playlist_volumio(playlist_id, dest_path, uri_prefix)`
     - `export_tracks_volumio(track_ids, dest_path, uri_prefix)`
   - Regenerate `flutter_rust_bridge` bindings (`flutter_rust_bridge_codegen generate`).
   - Extend `lib/state/ui_prefs.dart` & `lib/state/library_controller.dart`:
     - Persist `volumioUrl`, `volumioUriPrefix`, `volumioAutoRescan` (default `false`).
     - Trigger non-blocking `volumioTriggerRescan(..., UpdateDb)` post-commit when `volumioAutoRescan` is enabled and `volumioUrl` is set (matching LMS behavior).

3. **Flutter UI:**
   - **`lib/widgets/integrations_dialog.dart`:** Add a **Volumio** section mirroring LMS:
     - Volumio URL field (hint: `http://volumio.local`)
     - Volumio URI Prefix field (hint: `mnt/NAS/Music`)
     - Buttons: **Test Connection**, **Update Library**, **Full Rescan**
     - Toggle: **Auto-update Volumio after saving tags**
   - **Playlist / Selection Export (`lib/main.dart` / `sidebar_pane.dart`):** Add **Export Volumio Playlist (.json)** alongside existing `.m3u8` export.

4. **Verification:**
   - Offline `TcpListener` mock tests in `rust/tagdeck_core/tests/` covering `getSystemInfo`, `collectionstats`, Engine.IO polling handshake (`updateDb` / `rescanDb`), and atomic Volumio JSON playlist export.
   - `cargo test --workspace`, `cargo clippy --workspace -- -D warnings`, `flutter analyze`, `flutter test`.

---

## Feature 2: Automatic CUE + Lossless Image Splitting on Staging Ingest

### Scope
1. **Pure-Rust CUE Parser (`rust/tagdeck_core/src/cue.rs`):**
   - Parse standard CUE directives:
     - Disc-level: `PERFORMER`, `TITLE`, `CATALOG`, `REM GENRE`, `REM DATE`, `REM DISCID`, `REM COMMENT`, `FILE "..." <TYPE>`.
     - Track-level: `TRACK <nn> AUDIO`, `TITLE`, `PERFORMER`, `ISRC`, `INDEX 00 <MM:SS:FF>`, `INDEX 01 <MM:SS:FF>`.
   - Encoding resilience: strip UTF-8 BOM; if not valid UTF-8, decode gracefully as Windows-1252 / Latin-1 (common in older EAC rips).
   - **EAC Extension Mismatch Resolver:**
     - If the referenced `FILE` does not exist on disk (e.g. `FILE "Album.wav" WAVE` when only `Album.flac` exists), search the same directory for a file sharing the same stem with a supported lossless extension (`.flac`, `.wv`, `.ape`, `.wav`, `.tta`, `.m4a`).
     - Fallback: if there is exactly one lossless image file in that directory and one `FILE` entry in the `.cue`, match it.
   - Frame-accurate timestamps: convert `MM:SS:FF` (75 CD frames/sec) into exact seconds/nanoseconds (`mm*60 + ss + ff/75.0`).

2. **`ffmpeg` Discovery & Lossless Splitter (`rust/tagdeck_core/src/cue_split.rs`):**
   - Cross-platform `detect_ffmpeg(custom_path: Option<&str>)` mirroring `detect_fpcalc` (check custom path → `PATH` → standard macOS/Linux/Windows install paths, run `ffmpeg -version`).
   - For each track in the parsed CUE sheet:
     - Compute start (`INDEX 01`) and end (next track's `INDEX 01`, or EOF for the last track).
     - Run `ffmpeg -nostdin -hide_banner -loglevel error -i <src_image> -ss <start> [-to <end>] -map 0:a:0 -c:a flac -compression_level 5 <tmp_out.flac>`.
     - Atomically rename `<tmp_out.flac>` into `<library_root>/.tagdeck_staging/<batch_dir>/<subfolders>/<NN> - <sanitized_title>.flac`.
     - Stamp CUE metadata (`title`, `artist`, `album_artist`, `album`, `genre`, `year`, `track_number`, `total_tracks`, `catalog_number`) using TagDeck's own FLAC writer (`flac_inplace.rs`) so tags + padding are 100% LMS/Volumio-compliant.
   - **Cover Art Sidecar Carryover:**
     - If the source folder contains `Cover.jpg`, `cover.jpg`, `front.jpg`, `folder.jpg` (case-insensitive, `.jpg`/`.jpeg`/`.png`), copy it atomically into the target staging folder as `front.jpg` (or `front.png`).
   - **Non-Destructive Guarantee:**
     - Source torrent/download folder is **never modified or deleted** (seeding stays intact).

3. **Staging Ingest Integration (`rust/tagdeck_core/src/ingest.rs`):**
   - Before collecting raw audio files, detect `.cue` files in dropped/picked/watch folders.
   - When a `.cue` resolves to a companion lossless image:
     - Mark that image file as handled-by-CUE so it is NOT also copied as a giant unsplit single track.
     - Preserve relative subfolder paths (e.g. `CD 1/`, `CD 2/`) so multi-disc CUE box sets still trigger Box Set Wizard disc auto-detection.
     - If `ffmpeg` is missing, return a clear actionable error (or UI banner pointing to Integrations → `ffmpeg` path) rather than silently copying an unsplit image.
   - Add optional `ffmpegPath` setting to `ui_prefs.json` and `IntegrationsDialog` (right next to `fpcalc`).

4. **Verification:**
   - Unit tests for `cue.rs`: UTF-8 + Latin-1 parsing, MSF timestamp math, EAC `.wav`→`.flac` mismatch resolution (using the exact structure of `/mnt/RAID5/Torrents/2011-Schumann-Kinderszenen/*.cue` as a synthetic fixture, never touching the real folder).
   - Integration test (skip cleanly if `ffmpeg` unavailable, run on Linux CI/dev where `ffmpeg` is present): generate a 3-second synthetic FLAC + 2-track `.cue` + `Cover.jpg`, ingest to Staging, assert 2 tagged FLACs + `front.jpg` in `.tagdeck_staging/`, assert source folder untouched, then Auto-File into library.
   - Full suite: `cargo test --workspace`, `cargo clippy --workspace -- -D warnings`, `flutter analyze`, `flutter test`.
