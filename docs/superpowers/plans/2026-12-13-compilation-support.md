# Swinsian-Style Compilation Support Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add first-class `Part of a Compilation` support across TagDeck's Rust tagging engine, SQLite v3 index (with v2 backfill), Swinsian-style Column Browser `Compilations` grouping, Auto-File `Compilations/<Album>/` routing, and tri-state Inspector checkbox.

**Architecture:** Extend `TrackMetadata` and `TagPatch` with `compilation: bool` / `FieldPatch<bool>`, wire format-native reading/writing (`COMPILATION`, `TCMP`, `cpil`) and `Compilations/<Album>/` path rendering in `tagdeck_core`, upgrade SQLite to schema v3 with automatic backfill from `extra_tags_json` and pinned sentinel bucketing in `Artist`/`AlbumArtist` panes, regenerate FRB bindings, and expose the tri-state checkbox in `TagInspector` plus `Compilations` label rendering in `ColumnBrowser`.

**Tech Stack:** Rust (`tagdeck_core`, `lofty 0.25.5`, `rusqlite`), `flutter_rust_bridge 2.13.0`, Flutter Desktop (`3.50.1` / `Dart 3.14.0`).

**Spec:** `docs/superpowers/specs/2026-12-13-compilation-support-design.md`

## Global Constraints
- Never test on live `/mnt/Music`; all automated tests use synthetic dummy audio fixtures and temp/in-memory SQLite DBs.
- All tag writes and file moves must go through dry-run planning and LIFO rollback journal restoration.
- FLAC writes must preserve RFC 9639 in-place padding via `flac_inplace.rs`.
- `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `flutter analyze`, and `flutter test` must all pass cleanly.

## Review Focus
1. **Mixed multi-track Inspector selection:** Selecting tracks with both `compilation = true` and `compilation = false` must display indeterminate (`null`) and emit `BoolPatchDto(kind: PatchKindDto.keep)` when untouched so saving other tags never overwrites mixed compilation flags.
2. **SQLite v2 → v3 backfill migration:** Opening an existing v2 DB containing `"COMPILATION":["1"]` (or `"true"`/`"yes"`, case-insensitive) in `extra_tags_json` must set `compilation = 1` and strip `"COMPILATION"` from `extra_tags_json` without requiring a NAS rescan.
3. **Clearing compilation & rollback fidelity:** Unchecking compilation must remove `COMPILATION` / `TCMP` / `cpil` from audio files (no stray `COMPILATION=0`), and rolling back the batch must restore `compilation = true` in both file tags and SQLite.
4. **Column Browser sentinel isolation & cascading:** Selecting the pinned `Compilations` row (`\x01COMPILATIONS`) in `Artist` or `AlbumArtist` must filter downstream panes (`Album`, etc.) and `query_tracks` to `compilation = 1` tracks, keep compilation tracks out of individual artist rows in those two panes, and never collide with a literal artist named `"Compilations"`.
5. **Keep Library Organized transitions:** Toggling `compilation` with `keepLibraryOrganized` enabled must plan an atomic move between `<AlbumArtist>/<Album>/...` and `Compilations/<Album>/...` inside the same Dry-Run Preview and Undo Journal batch.

---

### Task 1: Rust Core Model, Multi-Format Tagging, Auto-File & Journal

**Files:**
- Modify: `rust/tagdeck_core/src/model.rs`
- Modify: `rust/tagdeck_core/src/tagging/flac_inplace.rs`
- Modify: `rust/tagdeck_core/src/tagging/lofty_io.rs`
- Modify: `rust/tagdeck_core/src/path_engine.rs`
- Modify: `rust/tagdeck_core/src/journal.rs`
- Test: `rust/tagdeck_core/tests/tagging_and_path_tests.rs` (or existing tagging/journal test files)

**Interfaces:**
- Produces:
  - `TrackMetadata.compilation: bool` (defaults `false`)
  - `TagPatch.compilation: FieldPatch<bool>` (defaults `FieldPatch::Keep`)
  - `pub const COMPILATIONS_BUCKET_SENTINEL: &str = "\x01COMPILATIONS";` in `model.rs`
  - `pub fn parse_compilation_flag(raw: &str) -> bool` in `model.rs` (`"1"`, `"true"`, `"yes"` trimmed case-insensitive)
  - `render_auto_file_rel_path()` returning `Compilations/<Album>/<Track>.ext` when `meta.compilation == true`

- [ ] **Step 1: Write failing Rust tests for compilation tag roundtrip, Auto-File path, and journal diff/rollback**
  - Test FLAC, MP3, MP4, and Opus read/write/clear of `compilation` (`true` writes `COMPILATION=1` / `TCMP` / `cpil` and does not duplicate in `extra_tags`; `false` removes tag cleanly).
  - Test `render_auto_file_rel_path()` with `compilation: true` and `album_artist: Some("Sviatoslav Richter")` produces `Compilations/<Album>/<Track>.flac`, and with `compilation: false` produces `Sviatoslav Richter/<Album>/<Track>.flac`.
  - Test `plan_tag_batch` + `commit_batch` + `rollback_batch` toggling `compilation` `false -> true -> false` and verifying `FieldDiff` includes `"compilation"`, plus `keep_library_organized` moving between `<Artist>/<Album>/` and `Compilations/<Album>/`.

- [ ] **Step 2: Run targeted `cargo test` to verify tests fail**
  - Run: `cargo test -p tagdeck_core compilation`
  - Expected: FAIL (missing `compilation` field on `TrackMetadata` / `TagPatch`).

- [ ] **Step 3: Implement `compilation` in `model.rs`, `flac_inplace.rs`, `lofty_io.rs`, `path_engine.rs`, and `journal.rs`**
  - `model.rs`: add `pub compilation: bool` to `TrackMetadata`, `pub compilation: FieldPatch<bool>` to `TagPatch`, update `apply_to` and `from_full_metadata` (mapping `true` -> `Set(true)`, `false` -> `Set(false)`), add `COMPILATIONS_BUCKET_SENTINEL` and `parse_compilation_flag`.
  - `flac_inplace.rs`: parse `"COMPILATION"` into `meta.compilation = parse_compilation_flag(&val)` (not `extra_tags`); on write, `Set(true)` writes `COMPILATION=1`, `Set(false)` or `Clear` removes `"COMPILATION"`.
  - `lofty_io.rs`: read `ItemKey::FlagCompilation` (and Vorbis `"COMPILATION"`), strip `"COMPILATION"` from `extra_tags`; on write, apply `patch.compilation` to `ItemKey::FlagCompilation` (`"1"` for `Set(true)`, remove for `Set(false)` / `Clear`) across MP3 (`TCMP`), MP4 (`cpil`), Opus, and Ogg Vorbis.
  - `path_engine.rs`: in `render_auto_file_rel_path`, if `meta.compilation` is `true`, set `raw_artist = "Compilations"`.
  - `journal.rs`: add `compilation` to `compute_tag_diffs` (displaying `"Yes"` / `"No"` or `"true"` / `"false"` consistently) and ensure rollback restores it.

- [ ] **Step 4: Run `cargo test -p tagdeck_core` and verify all tests pass**
  - Run: `cargo test -p tagdeck_core`
  - Expected: PASS (all existing + new compilation tests).

---

### Task 2: SQLite Schema v3 Migration, Backfill & Swinsian Column Browser Bucketing

**Files:**
- Modify: `rust/tagdeck_core/src/db.rs`
- Test: `rust/tagdeck_core/tests/db_and_scanner_tests.rs`

**Interfaces:**
- Consumes: `TrackMetadata.compilation`, `COMPILATIONS_BUCKET_SENTINEL`, `parse_compilation_flag` from Task 1
- Produces:
  - SQLite schema v3 (`tracks.compilation INTEGER NOT NULL DEFAULT 0`, `idx_tracks_compilation`)
  - Automatic v2→v3 backfill from `extra_tags_json`
  - `query_browser_buckets` returning `COMPILATIONS_BUCKET_SENTINEL` pinned at index 0 for `BrowserDimension::Artist` and `BrowserDimension::AlbumArtist`
  - `append_filter_clauses` filtering `t.compilation = 1` when `COMPILATIONS_BUCKET_SENTINEL` is selected

- [ ] **Step 1: Write failing DB tests**
  - Test v2→v3 migration on a pre-populated v2 SQLite DB where a track has `extra_tags_json = '{"COMPILATION":["1"],"REPLAYGAIN_TRACK_GAIN":["-5 dB"]}'`: after reopening with `LibraryDb::open`, `track.metadata.compilation == true` and `"COMPILATION"` is removed from `extra_tags` while `"REPLAYGAIN_TRACK_GAIN"` is preserved.
  - Test `query_browser_buckets` for `Artist` and `AlbumArtist`: compilation tracks collapse into a single `COMPILATIONS_BUCKET_SENTINEL` bucket at index 0 (ahead of `""` and `"8 mm"` / `"A Perfect Circle"`), do not appear under their individual artist names in those two panes, and do not collide with a non-compilation artist literally named `"Compilations"`.
  - Test cascading filter: filtering `Artist` by `COMPILATIONS_BUCKET_SENTINEL` returns only compilation albums in `Album` pane and only compilation tracks in `query_tracks`.

- [ ] **Step 2: Run targeted DB tests to verify they fail**
  - Run: `cargo test -p tagdeck_core --test db_and_scanner_tests compilation`
  - Expected: FAIL.

- [ ] **Step 3: Implement schema v3, backfill, and Swinsian browser bucketing in `db.rs`**
  - Bump `CURRENT_SCHEMA_VERSION` to `3`.
  - Add `compilation INTEGER NOT NULL DEFAULT 0` to `CREATE TABLE IF NOT EXISTS tracks` and add `CREATE INDEX IF NOT EXISTS idx_tracks_compilation ON tracks(compilation)`.
  - For existing DBs with `version < 3`, check `PRAGMA table_info(tracks)` and run `ALTER TABLE tracks ADD COLUMN compilation INTEGER NOT NULL DEFAULT 0` if missing, then scan rows where `extra_tags_json LIKE '%COMPILATION%'` (case-insensitive), parse JSON, set `compilation = 1` if `parse_compilation_flag` matches, and write back `extra_tags_json` without `"COMPILATION"`.
  - Update `upsert_track`, `row_to_track_record`, `update_track_metadata` to persist and read `compilation`.
  - Update `dimension_sql_expr` for `Artist` and `AlbumArtist`:
    - `Artist` → `CASE WHEN t.compilation = 1 THEN '\x01COMPILATIONS' ELSE COALESCE(t.artist, '') END`
    - `AlbumArtist` → `CASE WHEN t.compilation = 1 THEN '\x01COMPILATIONS' ELSE COALESCE(t.album_artist, '') END`
  - Update `ORDER BY` in `query_browser_buckets` to pin `val = '\x01COMPILATIONS'` first (`CASE WHEN val = '\x01COMPILATIONS' THEN 0 WHEN val = '' THEN 1 ELSE 2 END`).

- [ ] **Step 4: Run `cargo test -p tagdeck_core` and verify all tests pass**
  - Run: `cargo test -p tagdeck_core`
  - Expected: PASS.

---

### Task 3: Flutter Rust Bridge DTOs & Codegen

**Files:**
- Modify: `rust/src/api/library.rs`
- Regenerate: `lib/src/rust/**` via `flutter_rust_bridge_codegen generate`
- Modify: existing Dart test helpers constructing `TrackRowDto` / `TagPatchDto` (as needed for required fields)

**Interfaces:**
- Consumes: `TrackMetadata.compilation`, `TagPatch.compilation` from Task 1
- Produces:
  - `TrackRowDto.compilation: bool`
  - `BoolPatchDto { kind: PatchKindDto, value: Option<bool> }`
  - `TagPatchDto.compilation: BoolPatchDto`

- [ ] **Step 1: Add `BoolPatchDto` and `compilation` fields in `rust/src/api/library.rs`**
  - Add `pub compilation: bool` to `TrackRowDto` and populate from `r.metadata.compilation`.
  - Add `BoolPatchDto` with `TryFrom<BoolPatchDto> for FieldPatch<bool>` (matching `IntPatchDto` / `UintPatchDto` pattern).
  - Add `pub compilation: BoolPatchDto` to `TagPatchDto` and wire in `TryFrom<TagPatchDto> for TagPatch`.
  - Update Rust FRB tests in `rust/src/api/library.rs` to include `compilation`.

- [ ] **Step 2: Regenerate FRB bindings**
  - Run: `flutter_rust_bridge_codegen generate`
  - Expected: Clean generation with zero errors.

- [ ] **Step 3: Update Dart callers/test helpers constructing `TrackRowDto` / `TagPatchDto` and verify builds**
  - Update `InspectorDraft.toTagPatchDto()` temporarily with `BoolPatchDto(kind: PatchKindDto.keep)` and any test `TrackRowDto(...)` constructors with `compilation: false` (or optional default parameter in helper functions).
  - Run: `cargo test --workspace && flutter analyze`
  - Expected: PASS with 0 warnings/errors.

---

### Task 4: Flutter Tri-State Inspector Checkbox, Column Browser Display & Final Verification

**Files:**
- Modify: `lib/state/inspector_model.dart`
- Modify: `lib/widgets/tag_inspector.dart`
- Modify: `lib/widgets/column_browser.dart`
- Modify: `.antigravity.md` (OKF update)
- Test: `test/inspector_and_browser_test.dart`

**Interfaces:**
- Consumes: `TrackRowDto.compilation`, `BoolPatchDto`, `TagPatchDto.compilation` from Task 3, and `'\x01COMPILATIONS'` sentinel from Task 2
- Produces:
  - `InspectorDraft`: `initialCompilation: bool?`, `compilationValue: bool?`, `isCompilationEdited: bool`, `setCompilation(bool value)`, `resetCompilation()`
  - `TagInspector`: tri-state `Checkbox` (`ValueKey('inspector-compilation-checkbox')`) labeled `'Part of a Compilation'`
  - `ColumnBrowser`: renders `'\x01COMPILATIONS'` bucket as `'Compilations'`

- [ ] **Step 1: Write failing Flutter tests in `test/inspector_and_browser_test.dart`**
  - Unit tests on `InspectorDraft`:
    - Uniform `false` selection → `compilationValue == false`, `isDirty == false`, `toTagPatchDto().compilation.kind == PatchKindDto.keep`.
    - Mixed `true`/`false` selection → `compilationValue == null` (indeterminate), `isDirty == false`, editing `genre` only still keeps `compilation.kind == PatchKindDto.keep`.
    - Toggling mixed or `false` to `true` → `isDirty == true`, `dirtyFieldCount == 1`, `toTagPatchDto().compilation == BoolPatchDto(kind: PatchKindDto.set_, value: true)`.
    - Toggling back to original uniform value → `isDirty == false`.
  - Widget test on `TagInspector`: verifies `Part of a Compilation` checkbox renders unchecked / checked / tristate (`null`) and toggling enables `Preview & Save`.
  - Widget test on `ColumnBrowser`: verifies bucket with value `'\x01COMPILATIONS'` renders as `'Compilations'` (not `'\x01COMPILATIONS'`, no whitespace badge) and clicking it selects `'\x01COMPILATIONS'`.

- [ ] **Step 2: Run `flutter test test/inspector_and_browser_test.dart` to verify new tests fail**
  - Run: `flutter test test/inspector_and_browser_test.dart`
  - Expected: FAIL.

- [ ] **Step 3: Implement `InspectorDraft`, `TagInspector`, and `ColumnBrowser` changes**
  - `inspector_model.dart`: add compilation tri-state tracking (`bool? _initialCompilation`, `bool? _editedCompilation`), include in `dirtyFieldCount`, `resetAll()`, and `toTagPatchDto()`.
  - `tag_inspector.dart`: add a compact Swinsian-style `Part of a Compilation` row at the bottom of the Inspector `ListView` with a tri-state `Checkbox(tristate: true, value: draft.compilationValue, onChanged: ...)` plus `Modified` badge & reset button when edited.
  - `column_browser.dart`: define `const kCompilationsBucketSentinel = '\x01COMPILATIONS';`, display `'Compilations'` when `bucket.value == kCompilationsBucketSentinel`, and suppress dirty-whitespace badge for the sentinel.

- [ ] **Step 4: Run full verification suite & update `.antigravity.md`**
  - Run:
    - `cargo test --workspace`
    - `cargo clippy --workspace --all-targets -- -D warnings`
    - `flutter analyze`
    - `flutter test`
  - Update `.antigravity.md` with the new Compilation support entry.
  - Expected: All tests pass, 0 clippy warnings, `flutter analyze` clean.
