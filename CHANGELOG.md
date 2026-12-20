# Changelog

All notable changes to TagDeck are documented in this file.

## [1.3.0] - 2026-12-20

### Added
- **Swinsian-Style Type-Ahead Autocomplete:**
  - Added diacritic-tolerant, prefix-first, semicolon-aware autocomplete (`TagAutocompleteField`) backed by per-dimension cached browser values, wired across all 13 text fields in the Tag Inspector and Box Set Wizard.
  - Cache automatically refreshes on library open, scan, commit, and rollback.
- **Quarantine-First Delete & Permanent Delete:**
  - Added a toolbar **Delete** button and `Delete` key shortcut: main-library tracks move safely to `.tagdeck_duplicates/` via Dry-Run Preview & Undo Journal (sidebar relabeled **Quarantine**), while tracks already inside Staging Quarantine or Quarantine confirm then permanently delete via path-safe cleanup.
- **Import Duplicate Pre-Check, Safe Move Mode & MP3 → FLAC Upgrade Detection:**
  - Pre-flight duplicate check dialog (`Cancel` / `Skip Existing` / `Import Anyway`) with per-import `Copy | Move` toggle and persistent Staging banner toggle (`UiPrefs.importMoveFiles`, cross-filesystem copy + size verification before source removal; Watch Folder stays copy-only).
  - Detects lossless upgrades (e.g., MP3 → FLAC/ALAC/WAV/AIFF) with incoming vs. existing audio specs and supports safe replacement during ingest.
- **Online LRCLIB Lyrics & `.lrc` Sidecar Export:**
  - Added on-demand lyrics reading/writing (`LYRICS` Vorbis, ID3v2 `USLT`, MP4 `©lyr`) with compact Dry-Run Preview diffs and Undo rollback without bloating SQLite.
  - Added **Fetch Lyrics...** dialog backed by LRCLIB (`/api/get` with `/api/search` fallback, fill-empty-only by default) and atomic `.lrc` sidecar export.
- **Box Set Wizard Enhancements:**
  - Wired **Keep Library Folder Organized** (`append_auto_organize_moves`) into Box Set previews so already-filed box sets consolidate in the same atomic Dry-Run + Undo batch while staged tracks remain in Staging.
  - Added one-click **Clear Subtitles** button to the Box Set Wizard.
- **Global Scrollbar Theme:**
  - Added sleek, adaptive Dark/Light scrollbars and consistent gutters across the Track Table, Column Browser, and dialogs.

### Fixed
- **Delete Key Inside Text Fields:** Replaced the `CallbackShortcuts` binding with a modifier-guarded `Focus` key handler so pressing `Delete` inside a focused text box edits text instead of triggering track deletion.
- **Delete vs. Quarantine Zone Detection:** Decide permanent delete vs. quarantine from each selected track's `relPath` (`.tagdeck_staging/` or `.tagdeck_duplicates/`) rather than the active sidebar tab, and tightened the Staging `Copy | Move` segmented toggle.
- **Box Set Disc Grouping & Subtitle Prefixes:** Fall back to natural folder grouping when multi-folder selections contain missing or `0` disc numbers, compute `boxTitle` before subtitle derivation, and strip repeated `Box Title - ` prefixes and trailing `CD01` / `Disc 1` / `(CD 1)` markers from default disc subtitles.

## [1.2.3] - 2026-12-13

### Added
- **Multi-Select Playlists in Sidebar:**
  - Support `Ctrl/Cmd+Click` (toggle), `Shift+Click` (range), and a one-click **`All`** button in the `PLAYLISTS` header to view and bulk-edit tracks across multiple playlists at once.
  - Deduplicated multi-playlist union queries across both the Column Browser and Track Table, with `N Playlists` summary in the Staging banner.

## [1.2.2] - 2026-12-13

### Fixed
- **SQLite v2 → v3 Upgrade Migration Order:** Fixed an upgrade error (`no such column: compilation`) when opening an existing v2 `library.sqlite` database by ensuring `idx_tracks_compilation` is created only after `ALTER TABLE tracks ADD COLUMN compilation` runs.

## [1.2.1] - 2026-12-13

### Added
- **Swinsian-Style Compilation Support:**
  - Added a tri-state **Part of a Compilation** checkbox at the bottom of the Tag Inspector (checked, unchecked, or `<Keep Various>` mixed state) wired into Dry-Run Preview and LIFO Undo.
  - Native multi-format reading and writing of compilation tags: `COMPILATION=1` (FLAC, Opus, Ogg Vorbis), `TCMP` (MP3), and `cpil` (MP4/ALAC), removing the tag cleanly when unchecked.
  - SQLite schema v3 migration with automatic backfill from existing `COMPILATION` entries in cached `extra_tags_json` (no NAS rescan required).
  - Pinned a **Compilations** entry at the top of both the **Artist** and **Album Artist** Column Browser panes, grouping compilation tracks cleanly without polluting individual artist lists or colliding with literal artist names.
  - Swinsian/iTunes-style Auto-File and **Keep Library Folder Organized** routing to `Compilations/<Album>/<Track>.ext` when marked as a compilation (and back to `<Album Artist>/<Album>/<Track>.ext` when unchecked).

### Fixed
- **macOS 12 Monterey (Intel Iris) Launch Hang:** Disabled Impeller on macOS (`FLTEnableImpeller=false`, using Metal-backed Skia instead) and pinned `MACOSX_DEPLOYMENT_TARGET=12.0` in release builds to prevent infinite Dock-bounce hangs inside Monterey's Intel Iris Metal shader compiler.

## [1.2.0] - 2026-12-12

### Added
- **Duplicate Detection & Safe Quarantine:**
  - Added **Same-Album Duplicates** (`Artist + Album + Title + Duration ±2s`) and **Cross-Album Duplicates** (`Artist + Title + Duration ±2s`) alerts in the sidebar.
  - Added **`Quarantine Selected...`** to move unwanted duplicate copies into `<library_root>/.tagdeck_duplicates/<original_path>` via the standard Dry-Run Preview & Undo Journal (immediately hidden from All Tracks, Staging Quarantine, and Column Browser buckets).
  - Added a dedicated **Duplicates Quarantine** sidebar view with **`Restore Selected...`** and explicit-confirmation **`Empty Quarantine...`** actions.
- **Keep Library Folder Organized (Opt-In):**
  - Added a **Keep library folder organized (auto-rename on tag edits)** toggle in Integrations & Server Settings (persisted in `ui_prefs.json`, off by default).
  - When enabled, tag edits and Clean Whitespace batches on non-staging tracks automatically include folder/file renames in the same Dry-Run Preview & LIFO Undo Journal batch.

### Fixed
- Replaced the persistent full-width commit SnackBar with a compact floating dark toast that auto-dismisses after 5 seconds (with `Undo` and close `×` buttons).
- Added always-visible, interactive horizontal scrollbars along the bottom of both the Track Table and the Column Browser.

## [1.1.0] - 2026-12-12

### Added
- **Volumio Integration (v3 & v4):**
  - Native Volumio connection testing (`getSystemInfo` + `collectionstats`), incremental library refresh (`updateDb`), and full rescan (`rescanDb`) over Engine.IO v3 with automatic v4 fallback.
  - Optional non-blocking auto-update after committing tag edits or file moves.
  - Atomic Volumio `.json` playlist export (alongside `.m3u8`) from both the sidebar and toolbar.
- **Automatic CUE + Lossless Image Splitting on Staging Ingest:**
  - Pure-Rust CUE sheet parser (UTF-8 BOM + Windows-1252 fallback, MSF frame math, EAC `.wav`→`.flac`/`.wv`/`.ape`/`.tta`/`.m4a` mismatch resolution).
  - Automatic lossless splitting via `ffmpeg` into individual tagged FLAC tracks in Staging Quarantine with `front.jpg` cover carryover, multi-disc subfolder preservation, and watch-folder deduplication.
  - Configurable `ffmpeg` path in Integrations & Server Settings (with automatic `PATH` discovery).
- **Native Multi-Value `ARTIST` Support:**
  - Separate multiple artists with `; ` in the Inspector to write standard repeated `ARTIST=` Vorbis tags in FLAC, Opus, and Ogg files (natively indexed under each artist by both Lyrion Music Server and Volumio/MPD), while keeping `ALBUMARTIST` as a single string.

### Fixed
- Preserved leading and trailing spaces in real folder/file paths during relative path resolution so folders starting with a space are no longer skipped as missing.
- Normalized corrupt non-letter 3-byte language codes on legacy MP3 `COMM`/`USLT` frames to `XXX` before saving, and surfaced full error chains on audio write failures.
- Added hover tooltips across Inspector buttons, truncated field labels, hygiene/staging banners, sidebar rows, and browser filter controls, and fixed right-edge clipping of the Inspector's `Fix Selected` button.

## [1.0.0] - 2026-11-26

### Added
- **Rust Core Engine (`tagdeck_core`):**
  - Header-only multi-format tagging (`lofty`) supporting FLAC Vorbis comments, MP3 ID3v2.4, MP4/ALAC, and Opus.
  - Custom RFC 9639 in-place FLAC padding writer (`METADATA_BLOCK_PADDING`) to avoid full-file rewrites over SMB/NAS.
  - Local-SSD SQLite3 + FTS5 index (`rusqlite`) with SMB-tuned single-open zero-artwork FLAC fast scanner and incremental `(path, mtime, size)` diffing.
  - Mandatory dry-run preview engine and persistent LIFO rollback journal for all bulk tag edits and file moves.
  - Cross-platform path engine with Windows-safe filename sanitization, Unicode NFC normalization, and two-step case-only renames.
- **Swinsian-Style Desktop UI (Flutter Desktop):**
  - Customizable N-pane cascading Column Browser (up to 8 panes across 17 dimensions, `Standard` & `Classical` presets, top/side layout, `Ctrl/Cmd+B` toggle).
  - Virtualized 100k+ row track table with sortable/resizable columns and full `Shift`/`Ctrl`/`Cmd` multi-selection.
  - `<Keep Various>` Multi-Track Tag Inspector, Sidebar Hygiene Alerts radar, and Light / Dark / System themes.
- **Staging Ingest, Auto-Filer & Classical Box Set Wizard:**
  - Drag-to-Playlist folder ingest, file picker fallback, and non-destructive Watch Folder into same-mount `<library_root>/.tagdeck_staging/`.
  - Collision-collecting atomic Auto-Filer (`rename()`) with unified dry-run diff preview and rollback.
  - One-click Classical & Box Set Wizard (`ALBUM`, `DISCSUBTITLE`, `DISCNUMBER`/`TOTALDISCS`, `GROUPING`) for Lyrion Music Server Material Skin accordions.
- **Cloud Tagging, Cover Art & LMS Integration:**
  - MusicBrainz (rate-limited with classical artist/work relation parsing), Discogs (optional PAT), and AcoustID (`fpcalc` auto-discovery with graceful fallback).
  - Side-by-side diff-and-merge modal with classical fields protected as fill-empty-only by default.
  - Cover Art Archive & Discogs artwork fetcher (`front.jpg` sidecar default + optional embedded `CoverFront`).
  - Configurable Lyrion Music Server (LMS) JSON-RPC ping/rescan and path-mapped `#EXTM3U` `.m3u8` playlist export.
- **Cross-Platform Distribution:**
  - GitHub Actions CI (`ci.yml`) and multi-OS release pipeline (`release.yml`) for Linux (`.AppImage`, `.flatpak`, `.tar.gz`), macOS Universal (`arm64` + `x86_64` `.dmg`, macOS 12+), and Windows (Inno Setup `-setup.exe`, portable `.zip`).
