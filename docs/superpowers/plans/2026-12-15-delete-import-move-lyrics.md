# TagDeck v1.3.0: Quarantine-First Delete, Import Pre-Check & Move, and Online Lyrics Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add quarantine-first track deletion, duplicate-aware staging import with opt-in safe Move mode, and online lyrics fetching via LRCLIB (embedded tags + optional `.lrc` sidecars) to TagDeck.

**Architecture:** All filesystem, SQLite, tagging, and HTTP work lives in pure Rust (`rust/tagdeck_core`), exposed through `flutter_rust_bridge` (`rust/src/api/library.rs`), and consumed by `LibraryController` and focused Flutter dialogs (`IngestPrecheckDialog`, `LyricsDialog`). Lyrics remain on-demand (never stored in SQLite) while flowing through `TagPatch` → `DryRunPreviewDialog` → LIFO Undo Journal.

**Tech Stack:** Rust (`tagdeck_core`, `lofty`, `rusqlite`, `ureq`), `flutter_rust_bridge 2.13.0`, Flutter Desktop (`3.50.1` / Dart `3.14.0`).

**Spec:** `docs/superpowers/specs/2026-12-15-delete-import-move-lyrics-design.md`

## Global Constraints
- All automated tests run exclusively on synthetic temporary directories/fixtures — never touch `/mnt/Music`.
- Zero hardcoded paths; cross-platform safe (Linux, macOS, Windows).
- No SQLite schema migration (reuse `.tagdeck_duplicates/` for Quarantine; keep lyrics on-demand).
- Permanent deletion is strictly confined to `.tagdeck_staging/` and `.tagdeck_duplicates/` inside `local_library_root`.
- Watch Folder remains Copy-only (`move_sources = false`).
- All Rust tests use offline `TcpListener` mocks for HTTP (no live network calls in tests).

## Review Focus
- **Path-traversal / main-library permanent delete attempt:** Calling `permanently_delete_staged_or_quarantined_tracks` with a main-library track ID must return `TagDeckError::PathSafety` and leave the file and DB row untouched.
- **Move mode with leftover non-audio files in source folder:** Moving an album folder that also contains `riplog.log` or `booklet.pdf` must move and remove the audio files while leaving the non-audio files and parent folder intact.
- **Duplicate import pre-check with `Skip Existing`:** Dropping a folder containing 2 already-owned tracks and 1 new track and choosing `Skip Existing` must import only the 1 new track and never copy/move the 2 duplicates.
- **Cross-format lyrics round-trip & Undo:** Writing lyrics to both FLAC (`LYRICS` Vorbis comment) and MP3 (`USLT` ID3v2 frame) and rolling back the journal batch must restore the exact prior lyrics (or remove the tag if previously empty).
- **Keyboard `Delete` while editing a text field:** Pressing `Delete`/`Backspace` inside the search bar or `TagInspector` text fields must edit text normally and never trigger track deletion.

---

### Task 1: Rust Permanent Delete for Staging & Quarantine

**Files:**
- Modify: `rust/tagdeck_core/src/db.rs`
- Modify: `rust/tagdeck_core/src/journal.rs`
- Modify: `rust/tagdeck_core/src/lib.rs`
- Test: `rust/tagdeck_core/src/journal.rs` (inline `#[cfg(test)]`)

**Interfaces:**
- Consumes: `LibraryConfig::is_in_staging`, `LibraryConfig::is_in_duplicates_quarantine`, `LibraryConfig::resolve_rel_path`
- Produces:
  - `LibraryDb::delete_tracks_by_ids(&mut self, track_ids: &[i64]) -> Result<u64>`
  - `LibraryDb::prune_empty_staging_playlists(&mut self) -> Result<u64>`
  - `pub struct PermanentDeleteReport { pub deleted_count: u64, pub missing_on_disk: u64, pub pruned_playlists: u64 }`
  - `pub fn permanently_delete_staged_or_quarantined_tracks(db: &mut LibraryDb, config: &LibraryConfig, track_ids: &[i64]) -> Result<PermanentDeleteReport>`

- [ ] **Step 1: Write failing tests in `rust/tagdeck_core/src/journal.rs`**

Add tests:
1. `test_permanent_delete_refuses_main_library_track`: asserts `permanently_delete_staged_or_quarantined_tracks` returns `Err(TagDeckError::PathSafety(_))` for a non-staging, non-quarantined track, and verifies the file still exists on disk and in SQLite.
2. `test_permanent_delete_staging_prunes_empty_dirs_and_playlist`: ingests 2 dummy FLACs into `.tagdeck_staging/<batch>/`, deletes both, asserts `deleted_count == 2`, `pruned_playlists == 1`, files removed, `<batch>` dir removed, `.tagdeck_staging/` root preserved.
3. `test_permanent_delete_quarantine_removes_selected_only`: quarantines 2 tracks into `.tagdeck_duplicates/`, deletes only 1, asserts the other remains on disk and in SQLite.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p tagdeck_core test_permanent_delete`
Expected: FAIL (compile error — function not defined).

- [ ] **Step 3: Implement DB helpers and `permanently_delete_staged_or_quarantined_tracks`**

In `rust/tagdeck_core/src/db.rs`:
- Implement `delete_tracks_by_ids(&mut self, track_ids: &[i64]) -> Result<u64>` inside a transaction deleting from `tracks` (cascades `playlist_tracks` and FTS triggers).
- Implement `prune_empty_staging_playlists(&mut self) -> Result<u64>` deleting rows from `playlists WHERE is_staging = 1 AND id NOT IN (SELECT DISTINCT playlist_id FROM playlist_tracks)`.

In `rust/tagdeck_core/src/journal.rs` (and re-export in `lib.rs`):
- Implement `PermanentDeleteReport` and `permanently_delete_staged_or_quarantined_tracks`:
  - First pass validates **all** `track_ids` exist and are strictly inside `is_in_staging` or `is_in_duplicates_quarantine` (fail-fast `TagDeckError::PathSafety` before deleting anything).
  - Second pass removes each file on disk (counting `ErrorKind::NotFound` as `missing_on_disk`), prunes empty parent dirs strictly below `.tagdeck_staging` / `.tagdeck_duplicates`, deletes DB rows via `delete_tracks_by_ids`, and calls `prune_empty_staging_playlists`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p tagdeck_core test_permanent_delete`
Expected: PASS (3/3).

- [ ] **Step 5: Commit**

```bash
git add rust/tagdeck_core/src/db.rs rust/tagdeck_core/src/journal.rs rust/tagdeck_core/src/lib.rs
git commit -m "feat(core): add path-safe permanent delete for staging and quarantine tracks"
```

---

### Task 2: Rust Import Duplicate Pre-Check & Safe Move Mode

**Files:**
- Modify: `rust/tagdeck_core/src/db.rs`
- Modify: `rust/tagdeck_core/src/ingest.rs`
- Modify: `rust/tagdeck_core/src/lib.rs`
- Test: `rust/tagdeck_core/src/ingest.rs` (inline `#[cfg(test)]`)

**Interfaces:**
- Consumes: `LibraryDb`, `LibraryConfig`, `read_track`, `collect_cue_jobs`, `collect_audio_candidates`
- Produces:
  - `pub struct IngestDuplicateMatch { pub source_path: String, pub display_label: String, pub matched_library_rel_path: String, pub match_reason: String }`
  - `pub struct IngestPrecheckReport { pub total_candidates: usize, pub new_candidates: usize, pub duplicate_matches: Vec<IngestDuplicateMatch>, pub matching_folders: Vec<String> }`
  - `IngestOptions { pub ffmpeg_path: Option<String>, pub move_sources: bool, pub skip_source_paths: HashSet<PathBuf> }`
  - `pub fn inspect_ingest_candidates(db: &LibraryDb, config: &LibraryConfig, source_paths: &[PathBuf], options: &IngestOptions) -> Result<IngestPrecheckReport>`

- [ ] **Step 1: Write failing tests in `rust/tagdeck_core/src/ingest.rs`**

Add tests:
1. `test_precheck_detects_duplicate_album_folder_and_tracks`: populates library with 2 tracks under `Miles Davis/Kind of Blue/`, drops an external folder containing those 2 tracks + 1 new track, asserts `total_candidates == 3`, `duplicate_matches.len() == 2`, `new_candidates == 1`, and `!matching_folders.is_empty()`.
2. `test_ingest_skip_source_paths_imports_only_new`: passes `skip_source_paths` for the 2 duplicates to `ingest_paths_to_staging_with_options`, asserts `imported_count == 1` and `skipped_count == 2`.
3. `test_ingest_move_sources_removes_audio_and_keeps_non_audio`: drops an external folder containing 2 FLACs + `riplog.log` with `move_sources: true`, asserts FLACs are in `.tagdeck_staging/` and removed from source, while `riplog.log` and the source directory still exist.
4. `test_ingest_move_sources_prunes_completely_empty_source_dir`: drops an external folder containing only 2 FLACs with `move_sources: true`, asserts source folder is removed after verified transfer.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p tagdeck_core test_precheck test_ingest_skip test_ingest_move`
Expected: FAIL (compile error).

- [ ] **Step 3: Implement `inspect_ingest_candidates` and safe `move_sources` in `ingest.rs`**

In `rust/tagdeck_core/src/db.rs`:
- Add `list_active_library_match_keys(&self)` returning active (non-staging, non-quarantined) tracks' `(rel_path, normalized_artist, normalized_album, normalized_title, duration_ms)` and normalized parent folder names.

In `rust/tagdeck_core/src/ingest.rs` (and re-export in `lib.rs`):
- Extend `IngestOptions` with `move_sources: bool` and `skip_source_paths: HashSet<PathBuf>`.
- Implement `inspect_ingest_candidates`: validates paths, enumerates audio + CUE candidates without copying, checks folder-name overlap and track metadata `(artist, album, title, duration ±2s)` against `list_active_library_match_keys()`.
- In `ingest_paths_to_staging_with_options`: filter out candidates whose canonical/raw path is in `options.skip_source_paths` (counting them in `skipped_count`).
- Add `transfer_file_safe(src, dst, expected_size, move_source)`:
  - When `move_source == false`: `fs::copy(src, dst)`.
  - When `move_source == true`: try `fs::rename(src, dst)`; on error (e.g. `EXDEV`), `fs::copy(src, dst)`, verify `dst.metadata()?.len() == expected_size`, then `fs::remove_file(src)`.
- For CUE jobs when `move_sources == true`: after all split tracks succeed with zero errors and each output file is non-empty, remove source `.cue`, lossless image, and carried-over cover art.
- After successful `move_sources` batch, walk source directories deepest-first and call `let _ = fs::remove_dir(dir)` (leaves non-empty directories untouched).

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p tagdeck_core test_precheck test_ingest_skip test_ingest_move`
Expected: PASS (4/4).

- [ ] **Step 5: Commit**

```bash
git add rust/tagdeck_core/src/db.rs rust/tagdeck_core/src/ingest.rs rust/tagdeck_core/src/lib.rs
git commit -m "feat(core): add ingest duplicate pre-check, skip filter, and safe move mode"
```

---

### Task 3: Rust On-Demand Lyrics Tagging & LRCLIB Cloud Provider

**Files:**
- Create: `rust/tagdeck_core/src/cloud/lyrics.rs`
- Modify: `rust/tagdeck_core/src/cloud/mod.rs`
- Modify: `rust/tagdeck_core/src/model.rs`
- Modify: `rust/tagdeck_core/src/tagging/mod.rs`
- Modify: `rust/tagdeck_core/src/tagging/flac_inplace.rs`
- Modify: `rust/tagdeck_core/src/tagging/lofty_io.rs`
- Modify: `rust/tagdeck_core/src/journal.rs`
- Modify: `rust/tagdeck_core/src/lib.rs`
- Test: `rust/tagdeck_core/src/cloud/lyrics.rs` and `rust/tagdeck_core/src/journal.rs`

**Interfaces:**
- Consumes: `CloudConfig`, `build_http_agent`, `TagPatch`, `FieldPatch`
- Produces:
  - `TagPatch::lyrics: FieldPatch<String>` (serde default `Keep`)
  - `pub fn read_track_lyrics(path: &Path) -> Result<Option<String>>`
  - `pub enum LyricsMatchStatus { Synced, Plain, Instrumental, NotFound, Error }`
  - `pub struct LyricsLookupResult { pub track_id: i64, pub status: LyricsMatchStatus, pub synced_lyrics: Option<String>, pub plain_lyrics: Option<String>, pub matched_artist: Option<String>, pub matched_title: Option<String>, pub matched_album: Option<String>, pub existing_lyrics_present: bool, pub error_message: Option<String> }`
  - `pub fn fetch_lyrics_for_tracks(db: &LibraryDb, config: &LibraryConfig, cloud_config: &CloudConfig, track_ids: &[i64]) -> Result<Vec<LyricsLookupResult>>`
  - `pub fn write_lrc_sidecar(audio_path: &Path, synced_lyrics: &str) -> Result<PathBuf>`

- [ ] **Step 1: Write failing tests for lyrics tag round-trip, undo, `.lrc` sidecar, and offline LRCLIB mock**

Add tests:
1. `test_lyrics_roundtrip_flac_and_mp3_with_undo` in `journal.rs`: writes lyrics via `TagPatch { lyrics: FieldPatch::Set(...), .. }` to synthetic FLAC and MP3, verifies `read_track_lyrics` returns the written text, rolls back the journal batch, verifies `read_track_lyrics` returns `None`.
2. `test_lrclib_get_synced_and_search_fallback_and_404` in `cloud/lyrics.rs`: spins up an offline `TcpListener` returning 200 synced JSON on `/api/get`, 404 then 200 array on `/api/search`, instrumental `true`, and 404; asserts all 4 statuses and parsed lyrics.
3. `test_write_lrc_sidecar_atomic` in `cloud/lyrics.rs`: writes `<stem>.lrc` next to a dummy FLAC and asserts exact UTF-8 contents.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test -p tagdeck_core lyrics`
Expected: FAIL (compile error).

- [ ] **Step 3: Implement lyrics reading, writing, journal diff/rollback, and LRCLIB provider**

- `model.rs`: add `#[serde(default)] pub lyrics: FieldPatch<String>` to `TagPatch` (update `is_empty()` and `inverse_for_metadata` / journal handling).
- `flac_inplace.rs`: add `read_flac_lyrics(path)` reading `LYRICS` (fallback `UNSYNCEDLYRICS`), and in `apply_patch_to_vorbis_comments` apply `&patch.lyrics` to `&["LYRICS"]`.
- `lofty_io.rs`: add `read_lofty_lyrics(path)` reading `ItemKey::Lyrics`, and in `apply_standard_tag_patch` apply `&patch.lyrics` to `ItemKey::Lyrics` (`USLT` for ID3v2, `©lyr` for MP4, `LYRICS` for Vorbis/Opus).
- `tagging/mod.rs`: export `read_track_lyrics(path)` dispatching FLAC to `flac_inplace` and other formats to `lofty_io`.
- `journal.rs`: in `PlannedTagOp` / `ExecutedTagOp`, capture `before_lyrics: Option<String>` and `after_lyrics: Option<String>` ONLY when `patch.lyrics != FieldPatch::Keep` (reading on demand from disk), format compact diff summary (`(empty) → Synced (N lines)` / `Plain (N lines)`), and restore `before_lyrics` during `rollback_batch`.
- `cloud/mod.rs` & `cloud/lyrics.rs`: add `lrclib_base_url: String` (default `https://lrclib.net`) to `CloudConfig`, implement `/api/get` + `/api/search` fallback + `write_lrc_sidecar`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test -p tagdeck_core lyrics`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add rust/tagdeck_core/src/
git commit -m "feat(core): add on-demand lyrics tag read/write, undo support, and LRCLIB provider"
```

---

### Task 4: FRB Bindings, Codegen & Flutter State/Backend Wiring

**Files:**
- Modify: `rust/src/api/library.rs`
- Regenerate: `lib/src/rust/**`
- Modify: `lib/state/ui_prefs.dart`
- Modify: `lib/state/tagdeck_backend.dart`
- Modify: `lib/state/library_controller.dart`

**Interfaces:**
- Consumes: Tasks 1–3 public Rust APIs
- Produces:
  - FRB functions: `permanentlyDeleteStagedOrQuarantinedTracks`, `inspectIngestCandidates`, `ingestPathsToStaging` (adds `moveSources: bool`, `skipSourcePaths: List<String>`), `fetchTrackLyrics`, `writeTrackLrcSidecars`
  - `TagPatchDto.lyrics` (`FieldPatchStringDto`)
  - `UiPrefs.importMoveFiles` (`bool`, default `false`)
  - `LibraryController` methods: `setImportMoveFiles`, `permanentlyDeleteSelectedInStagingOrQuarantine`, `inspectIngestCandidates`, `ingestPathsToStaging` (with optional `moveSourcesOverride` & `skipSourcePaths`), `fetchTrackLyrics`, `writeTrackLrcSidecars`

- [ ] **Step 1: Add FRB DTOs and endpoints in `rust/src/api/library.rs`**

Wire `PermanentDeleteReportDto`, `IngestDuplicateMatchDto`, `IngestPrecheckReportDto`, `LyricsLookupResultDto`, `LrcSidecarWriteDto`, `TagPatchDto.lyrics`, and the 4 new FRB functions + updated `ingest_paths_to_staging`.

- [ ] **Step 2: Run FRB codegen and verify Rust compiles cleanly**

Run: `flutter_rust_bridge_codegen generate && cargo test --manifest-path rust/Cargo.toml && cargo clippy --manifest-path rust/Cargo.toml --all-targets -- -D warnings`
Expected: Clean codegen, all Rust tests PASS, 0 clippy warnings.

- [ ] **Step 3: Wire `UiPrefs`, `TagDeckBackend`, and `LibraryController`**

- Persist `importMoveFiles` in `lib/state/ui_prefs.dart` (default `false`).
- Add backend interface + FRB implementation methods in `lib/state/tagdeck_backend.dart` (and update any mock backends in `test/`).
- Add controller methods in `lib/state/library_controller.dart`.

- [ ] **Step 4: Run Flutter analyze & existing tests**

Run: `flutter analyze && flutter test`
Expected: 0 analyzer issues, all existing tests PASS.

- [ ] **Step 5: Commit**

```bash
git add rust/ lib/src/rust/ lib/state/ test/
git commit -m "feat(bridge): expose permanent delete, ingest pre-check/move, and lyrics APIs to Flutter"
```

---

### Task 5: Flutter UI — Quarantine-First Delete, Import Pre-Check Dialog & Copy/Move Toggle

**Files:**
- Create: `lib/widgets/ingest_precheck_dialog.dart`
- Modify: `lib/widgets/sidebar_pane.dart`
- Modify: `lib/main.dart`
- Test: `test/delete_and_ingest_ui_test.dart`

**Interfaces:**
- Consumes: `LibraryController` methods from Task 4
- Produces:
  - `IngestPrecheckDialog` returning `IngestPrecheckDecision { action: Cancel | SkipExisting | ImportAnyway, moveSources: bool }`
  - Toolbar **Delete** button + `Delete`/`Backspace` shortcut (ignored when any `EditableText` has focus)
  - Sidebar label **`Quarantine`**
  - Staging Quarantine banner **`Copy | Move`** segmented toggle

- [ ] **Step 1: Write failing widget tests in `test/delete_and_ingest_ui_test.dart`**

Add tests:
1. `Delete button routes to quarantine in Library and permanent delete dialog in Staging Quarantine`.
2. `IngestPrecheckDialog displays duplicate matches and returns SkipExisting with Move toggle`.
3. `Staging banner toggles Copy vs Move preference`.

- [ ] **Step 2: Run widget tests to verify they fail**

Run: `flutter test test/delete_and_ingest_ui_test.dart`
Expected: FAIL.

- [ ] **Step 3: Implement `IngestPrecheckDialog`, Delete button/shortcut, Quarantine label, and Copy/Move toggle**

- `lib/widgets/ingest_precheck_dialog.dart`: clean modal listing matched folders and duplicate tracks, `Copy | Move` switch, and `Cancel` / `Skip Existing` / `Import Anyway` buttons.
- `lib/widgets/sidebar_pane.dart`: rename `Duplicates Quarantine` → `Quarantine`.
- `lib/main.dart`:
  - Update `_handlePathsDropped` and `_pickAndImportToStaging` to run `inspectIngestCandidates` first; if duplicates/folder matches exist, open `IngestPrecheckDialog`; otherwise call `ingestPathsToStaging` directly.
  - Add toolbar **Delete** button + `CallbackShortcuts` for `Delete` / `Backspace` (guarded so active `EditableText` focus is never hijacked).
  - In main Library / Playlists / Alerts: Delete calls `_previewAndCommitQuarantineDuplicates()`.
  - In Staging Quarantine / Quarantine: Delete opens a confirmation dialog listing file count + paths, then calls `permanentlyDeleteSelectedInStagingOrQuarantine()`.
  - Add compact `Copy | Move` `SegmentedButton` in `_buildStagingBanner`.

- [ ] **Step 4: Run widget tests**

Run: `flutter test test/delete_and_ingest_ui_test.dart`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add lib/widgets/ingest_precheck_dialog.dart lib/widgets/sidebar_pane.dart lib/main.dart test/delete_and_ingest_ui_test.dart
git commit -m "feat(ui): add quarantine-first delete, duplicate import pre-check dialog, and copy/move toggle"
```

---

### Task 6: Flutter UI — `Fetch Lyrics...` Dialog & Full Verification

**Files:**
- Create: `lib/widgets/lyrics_dialog.dart`
- Modify: `lib/main.dart`
- Modify: `.antigravity.md`
- Test: `test/lyrics_dialog_test.dart`

**Interfaces:**
- Consumes: `LibraryController.fetchTrackLyrics`, `LibraryController.previewCloudMerge`, `LibraryController.writeTrackLrcSidecars`
- Produces: `LyricsDialog` returning `LyricsApplyResult { patches: List<PerTrackTagPatchDto>, lrcSidecars: List<LrcSidecarWriteDto> }`

- [ ] **Step 1: Write failing widget test in `test/lyrics_dialog_test.dart`**

Test that `LyricsDialog`:
- Fetches lyrics on open, displays `Synced`, `Plain`, `Instrumental`, `Not Found` badges.
- Defaults fill-empty-only (unchecks tracks with `existingLyricsPresent == true`).
- Returns `PerTrackTagPatchDto` with `lyrics: FieldPatchStringDto.set(...)` and optional `lrcSidecars` when checkbox is enabled.

- [ ] **Step 2: Run widget test to verify it fails**

Run: `flutter test test/lyrics_dialog_test.dart`
Expected: FAIL.

- [ ] **Step 3: Implement `LyricsDialog` and wire toolbar button in `lib/main.dart`**

- `lib/widgets/lyrics_dialog.dart`: mirrors `CloudTagDialog` / `CoverArtDialog` styling using `TagDeckPalette`, split track list + lyrics preview pane, `Prefer synced lyrics` toggle, `Also save synced .lrc sidecar` checkbox, and `Preview & Apply...` button.
- `lib/main.dart`: add **Fetch Lyrics...** toolbar button (`Icons.lyrics_outlined`) that opens `LyricsDialog`, commits embedded lyrics via `_runPreviewAndCommit(() => c.previewCloudMerge(...))`, and after commit writes any requested `.lrc` sidecars.
- Update `.antigravity.md` with the new invariant/milestone summary.

- [ ] **Step 4: Run full verification suite**

Run:
```bash
cargo test --manifest-path rust/Cargo.toml
cargo clippy --manifest-path rust/Cargo.toml --all-targets -- -D warnings
flutter analyze
flutter test
flutter build linux --debug
```
Expected: All Rust tests PASS, 0 clippy warnings, `flutter analyze` clean, all Flutter tests PASS, Linux debug build succeeds.

- [ ] **Step 5: Commit**

```bash
git add lib/widgets/lyrics_dialog.dart lib/main.dart test/lyrics_dialog_test.dart .antigravity.md
git commit -m "feat(ui): add online LRCLIB lyrics dialog and sidecar support"
```
