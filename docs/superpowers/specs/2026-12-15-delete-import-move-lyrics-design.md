# TagDeck Design: Quarantine-First Delete, Import Duplicate-Check & Move, and Online Lyrics

**Date:** 2026-12-15  
**Status:** Approved  
**Mode:** Direct Execution Mode

---

## 1. Intent & Why

Real-world library curation on TagDeck revealed four recurring friction points:
1. **Deleting unwanted tracks** currently requires either finding them in the Duplicates alert view or deleting them manually outside TagDeck. Users need a first-class **Delete** action that stays safe in the main library (reversible via Quarantine + Undo) while allowing direct cleanup inside Staging and Quarantine.
2. **Importing duplicate folders** blindly copies every dropped or picked folder into `.tagdeck_staging/`, forcing users to clean up `Staging Quarantine` when an album is already in their collection.
3. **Copy-only staging import** leaves duplicate copies sitting in download/source folders; users want an opt-in **Move** mode that safely transfers files across filesystems (e.g., local SSD Downloads → NAS SMB `/mnt/Music`) without risking data loss.
4. **Online lyrics lookup** lets collectors enrich FLAC/MP3/MP4 tracks with standard embedded lyrics (and optional synced `.lrc` sidecars for LMS and Volumio) without bloating the local SQLite database.

---

## 2. Approaches Considered

- **Approach A (Selected): Smart Pre-Check + Persistent Copy/Move Toggle**
  - Clean drops/picks import immediately using the active mode (`Copy` default, `Move` opt-in via a visible segmented toggle in the `Staging Quarantine` banner).
  - Duplicate drops/picks pause *before* copying/moving anything and open an **Import Check** dialog (`Cancel`, `Skip Existing`, `Import Anyway`, plus per-import `Copy`/`Move` override).
  - *Why chosen:* Zero extra clicks on clean imports while stopping duplicate imports cold before touching `.tagdeck_staging/`.
- **Approach B (Rejected): Always-Show Import Dialog**
  - Opens a confirmation modal on every drag-and-drop or folder pick.
  - *Why rejected:* Adds friction to every clean album drop.

---

## 3. Feature Specifications

### 3.1 Quarantine-First Delete
- **UI Entry Points:**
  - Toolbar **Delete** button (trash icon) enabled when tracks are selected (or active staging selection).
  - `Delete` / `Backspace` keyboard shortcut on `TrackTable` (when no text field has focus).
  - Sidebar label `Duplicates Quarantine` renamed to **`Quarantine`** (still backed by `<library_root>/.tagdeck_duplicates/`).
- **Behavior by View:**
  - **Main Library / Playlists / Alerts:** Plans a reversible move of selected tracks into `<library_root>/.tagdeck_duplicates/<rel_path>` via `plan_quarantine_duplicates_batch()`, flowing through `DryRunPreviewDialog` and the LIFO Undo Journal.
  - **Staging Quarantine or Quarantine:** Opens a confirmation dialog showing the exact file count and list of relative paths, then permanently deletes only the selected tracks via a new Rust function `permanently_delete_staged_or_quarantined_tracks(db, config, track_ids)`:
    - **Path-Safety Invariant:** Refuses any track whose `rel_path` is not strictly inside `.tagdeck_staging/` or `.tagdeck_duplicates/`.
    - Deletes the file on disk (ignoring `NotFound` if already gone) and removes its row from SQLite (`tracks` + `playlist_tracks` + FTS5).
    - Prunes empty parent directories up to (but never including) `.tagdeck_staging/` or `.tagdeck_duplicates/`.
    - Deletes any staging playlist (`is_staging = 1`) that now has 0 tracks.

### 3.2 Duplicate Pre-Check Before Staging Import
- **Rust Pre-Flight API:** `inspect_ingest_candidates(db, config, source_paths, options) -> Result<IngestPrecheckReport>`
  - Validates source paths (`exists`, `reject_overlapping_root`).
  - Enumerates audio candidates and CUE jobs without copying or splitting anything.
  - Checks each candidate against non-staging, non-quarantined library tracks using two signals:
    1. **Folder match:** Normalized leaf folder name (or `Parent/Folder`) matches an existing library album folder.
    2. **Track match:** Same normalized `(artist, album, title)` with duration within `±2s`, or identical filename inside a matching album folder.
  - Returns `total_candidates`, `duplicate_candidates` (with source path, display label, and matched library `rel_path`), `new_candidates`, and `matching_folders`.
- **Flutter Flow:**
  - On drag-and-drop or `Import to Staging`, call `inspectIngestCandidates` first.
  - If `duplicate_candidates` is empty and `matching_folders` is empty → proceed straight to `ingestPathsToStaging` using the persisted `importMoveFiles` preference.
  - If duplicates exist → open `IngestPrecheckDialog` listing matched folders/tracks with:
    - **Cancel** (abort; nothing copied or moved)
    - **Skip Existing** (pass `skip_source_paths` to `ingest_paths_to_staging_with_options` so only new files are imported)
    - **Import Anyway** (import all candidates)
    - Per-import **Copy / Move** toggle initialized from `ui_prefs.json`.

### 3.3 Copy vs. Move Mode on Import
- **Configuration & UI:**
  - `IngestOptions` gains `move_sources: bool` (default `false`) and `skip_source_paths: HashSet<PathBuf>`.
  - `UiPrefs` persists `importMoveFiles: bool` (default `false`).
  - `Staging Quarantine` banner displays a compact `Copy | Move` segmented toggle so the active mode is always visible.
  - **Watch Folder** remains **Copy-only** (`move_sources: false`) to prevent unattended background scans from deleting files in external download folders.
- **Safe Cross-Filesystem Move Semantics:**
  - Regular audio files (and carried-over cover art):
    1. Try `fs::rename(src, dst)` first if same mount; on cross-device error (`EXDEV`) or fallback, perform `fs::copy(src, dst)`.
    2. Verify `dst` exists and `dst.metadata().len() == src_size`.
    3. Only after verification succeeds, `fs::remove_file(src)`.
  - CUE + lossless image splits:
    1. Run the full `ffmpeg` split + FLAC tagging + cover art carryover into `.tagdeck_staging/`.
    2. Verify every split track exists and is non-empty, and zero errors occurred for that CUE job.
    3. Only then remove the source `.cue`, lossless image file, and carried-over cover art file.
  - Empty directory cleanup:
    - After a successful `move_sources` batch, walk source directories deepest-first and call `fs::remove_dir` (which fails safely if any non-audio file like `.log`/`.pdf` remains). Never calls `remove_dir_all` on user source directories.

### 3.4 Online Lyrics Fetch (LRCLIB)
- **Rust Cloud Provider (`rust/tagdeck_core/src/cloud/lyrics.rs`):**
  - Uses TagDeck's synchronous `ureq` (`rustls`) client with a polite `User-Agent` (`TagDeck/<version>`).
  - Queries `https://lrclib.net/api/get?track_name=...&artist_name=...&album_name=...&duration=...` (duration in seconds).
  - Falls back to `https://lrclib.net/api/search?track_name=...&artist_name=...` if `/api/get` returns 404, scoring candidates by artist/title similarity and duration delta (`±5s` preferred).
  - Returns `LyricsLookupResult { track_id, status (Synced | Plain | Instrumental | NotFound | Error), synced_lyrics, plain_lyrics, matched_artist, matched_title, matched_album, existing_lyrics_present }`.
- **On-Demand Lyrics Read & Tag Writing:**
  - Add `read_track_lyrics(path) -> Result<Option<String>>` in `tagging/` (reads `LYRICS` Vorbis comment in `flac_inplace.rs`, `ItemKey::Lyrics` in `lofty_io.rs`) — keeps `library.sqlite` free of multi-KB lyric text.
  - Add `pub lyrics: FieldPatch<String>` to `TagPatch`:
    - `flac_inplace.rs`: writes/clears `LYRICS` Vorbis comment in-place (RFC 9639 padding-aware).
    - `lofty_io.rs`: writes/clears `ItemKey::Lyrics` (`USLT` for ID3v2/MP3, `©lyr` for MP4/ALAC, `LYRICS` for Ogg/Opus).
  - Extend `plan_per_track_tag_batch` / `DryRunPreviewDialog` to display compact lyrics diffs (e.g., `(empty) → Synced (42 lines)` or `Plain (30 lines) → Synced (42 lines)`) and store before/after lyrics in the Undo Journal for clean rollback.
- **Optional `.lrc` Sidecar Writer:**
  - `write_lrc_sidecar(audio_path, synced_lyrics)` writes `<stem>.lrc` atomically (`tmp` + `rename`) next to the audio track when the user checks **"Also save synced .lrc sidecar"** in `LyricsDialog`.
- **Flutter UI (`lib/widgets/lyrics_dialog.dart`):**
  - New **Fetch Lyrics...** toolbar button (enabled when tracks are selected).
  - Mirrors `CloudTagDialog` / `CoverArtDialog`: progress indicator, track list with match badges (`Synced`, `Plain`, `Instrumental`, `Not Found`), split preview pane showing the fetched lyrics, **Prefer synced lyrics** toggle, **Also save `.lrc` sidecar** checkbox, and **fill-empty-only** default checkbox selection.

---

## 4. Constraints & Safety Invariants
- All automated tests run exclusively on synthetic temp directories/fixtures — never `/mnt/Music`.
- Zero hardcoded paths; cross-platform safe (Linux, macOS, Windows).
- Offline `TcpListener` mock tests for LRCLIB (same pattern as MusicBrainz/Discogs/Volumio tests).
- No SQLite schema migration required (lyrics remain on-demand; quarantine reuses `.tagdeck_duplicates/`).
