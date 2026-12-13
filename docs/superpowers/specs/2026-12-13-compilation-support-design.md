# Swinsian-Style Compilation Support Design

**Date:** 2026-12-13
**Status:** Approved

## Intent & Why
TagDeck users migrating from Swinsian/iTunes organize multi-artist compilations under a dedicated `Compilations/<Album>/` folder and rely on the standard `COMPILATION` tag (`COMPILATION=1` in FLAC/Vorbis/Opus, `TCMP` in MP3, `cpil` in MP4/ALAC) so players like Lyrion Music Server (LMS) group multi-artist albums under Compilations instead of polluting the Artist index. Currently TagDeck neither reads/writes `COMPILATION` as a first-class field nor groups compilations in the Column Browser or Auto-Filer.

## Goals
1. Read and write standard compilation tags across FLAC (`COMPILATION=1` / remove when false), Opus/Ogg (`COMPILATION`), MP3 (`TCMP`), and MP4/ALAC (`cpil`).
2. Index `compilation` in SQLite (schema v3) with an automatic migration backfill from existing `extra_tags_json` so existing libraries reflect `COMPILATION=1` immediately without a NAS rescan.
3. Group `compilation = true` tracks into a single pinned **`Compilations`** row at the top of the **Artist** and **Album Artist** Column Browser panes (matching Swinsian), filtering downstream panes and the track table when selected.
4. Route `compilation = true` tracks to `Compilations/<Album>/<Track>.ext` in Auto-File and Keep Library Folder Organized (Swinsian/iTunes convention), and back to `<Album Artist>/<Album>/<Track>.ext` when unchecked.
5. Expose a tri-state **`Part of a Compilation`** checkbox at the bottom of the Tag Inspector (checked / unchecked / mixed `-`), flowing through Dry-Run Preview and LIFO Rollback Journal.

## Non-Goals
- No separate `Compilation` Column Browser dimension pane.
- No Box Set Wizard changes.
- No custom `BOXSET` tag (LMS and Volumio use `ALBUM` + `DISCSUBTITLE` + `DISCNUMBER` / `TOTALDISCS`).

## Constraints
- Never test against live `/mnt/Music`; all automated tests run on synthetic fixtures.
- All file writes and moves must flow through `DryRunPreviewDialog` and the LIFO rollback journal.
- Preserve RFC 9639 in-place FLAC padding writes in `flac_inplace.rs`.

## Approaches Considered
1. **First-class `compilation: bool` field end-to-end (Chosen):** Adds `compilation` to Rust core (`TrackMetadata`, `TagPatch`, tag readers/writers, SQLite v3 with backfill, `path_engine`, `db.rs` Column Browser), FRB DTOs, and Flutter Inspector/Browser. Cleanly supports all audio formats, fast indexed SQLite grouping, and atomic Auto-File moves.
2. **UI-only lookup on `extra_tags` (Rejected):** Cannot normalize MP3 `TCMP` / MP4 `cpil`, cannot power fast SQLite Column Browser grouping, and leaves Auto-File fighting the `Compilations/` folder layout.
3. **Tag-only without Auto-File routing (Rejected):** Editing tags on tracks inside `/mnt/Music/Compilations/` with Keep Library Organized enabled would move them out of `Compilations/`.
