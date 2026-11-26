# Changelog

All notable changes to TagDeck are documented in this file.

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
