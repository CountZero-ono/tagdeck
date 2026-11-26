---
title: "Swinsian-Class Tag Studio & Library Organizer (Linux / macOS / Windows)"
status: done
date_created: '2026-10-21'
date_updated: '2026-11-26'
tags:
  - project
  - homelab
  - homemusic
  - tag-editor
  - swinsian
  - flutter
  - rust
  - cross-platform
  - agent-backlog
  - status/pending
---
# Target / Context
Build a native, GPU-accelerated, audio-free music library organizer and bulk tag studio for **Linux, macOS, and Windows**—a modern cross-platform successor to Swinsian designed both as a personal daily driver (1.3TB FLAC library on TrueNAS + Lyrion Music Server on `homemusic:9000`) and as a polished public open-source release (~25–35MB native binaries, zero audio engine bloat).

# Architecture (Lane B: Flutter Desktop + Rust Core)
1. **Decoupled Rust Core (`tagdeck_core` via `flutter_rust_bridge`):**
   - **Tagging Engine (`lofty`):** Multi-format header-only reads & writes (FLAC Vorbis comments with in-place `METADATA_BLOCK_PADDING`, MP3 ID3v2.4, MP4/ALAC, Opus, embedded artwork)—zero audio decoding.
   - **Local-SSD Index (`rusqlite` + SQLite3 FTS5):** Stored strictly in OS app data (`~/.local/share`, `~/Library/Application Support`, `%LOCALAPPDATA%`), never on SMB/NAS shares. Incremental `(path, mtime, size)` diff scanner tuned for SMB latency.
   - **Safety & Rollback Engine:** Mandatory **dry-run preview** and persistent **transaction/rollback journal** for all bulk tag writes and file moves/renames.
2. **Multiplatform Filesystem & Path Invariants (Day-1 Requirements):**
   - **Zero hardcoded OS paths:** Configurable `local_library_root` (e.g., `/mnt/Music`, `/Volumes/Music`, `Z:\Music`) paired with optional `server_library_root` mapping for POSIX-normalized `.m3u8` exports to Linux LMS.
   - **Windows-safe filename sanitizer:** Deterministic handling of `: ? * " < > |` and trailing dots/spaces (critical for classical titles like `Vivaldi: The Four Seasons`).
   - **Unicode NFC normalization:** Prevents macOS APFS NFD vs Linux/Windows NFC duplicate ghost tracks.
   - **Case-insensitive safe renames:** Two-step temporary rename whenever only casing changes on macOS APFS / Windows NTFS.
   - **Same-mount staging directory:** Quarantine lives under `<library_root>/.tagdeck_staging/` so auto-filing executes as an instant atomic `rename()` instead of a network copy+delete.
3. **High-Performance Virtualized UI (Flutter Desktop — 144Hz GPU):**
   - Faithful original Swinsian UI behaviors: neutral native desktop chrome, Library + Playlists sidebar (folder drop target + cover art preview), and a **customizable, reorderable N-pane Column Browser** (`Genre`, `Artist`, `Album Artist`, `Composer`, `Conductor`, `Album`, `Disc Subtitle`, `Grouping`, `Year`, `Format/Codec`, `Label`, etc., top or side, `Ctrl/Cmd+B` toggle) backed by a generic cascading SQLite query engine.
   - Custom virtualized track table (`ListView.builder` with fixed `itemExtent`, synchronized resizable/reorderable column headers, full `Shift`/`Ctrl`/`Cmd` multi-row selection, keyboard arrow navigation) supporting 100,000+ tracks smoothly.
   - Right-hand Multi-Track Tag Inspector with bulk editing, `<Keep Various>` tri-state fields, and `Ctrl/Cmd+S` commit.

# Core Workflows
1. **Staging Ingest ("Drag to Playlist" + Watch Folder):**
   - Drag downloaded folder onto the Sidebar "Playlists" section (plus optional Staging Watch Folder / File Picker fallback for quirky Linux Wayland WMs).
   - Copies into `<library_root>/.tagdeck_staging/` and opens a temporary `Untitled Playlist` staging buffer.
   - Edit tags in quarantine ➜ tag-driven auto-filer moves files atomically to `<library_root>/{Artist}/{Album}/{Disc}-{Track:02d} - {Title}.ext`.
   - Deleting the staging playlist removes only the playlist entry, leaving filed tracks untouched.
2. **Classical & Box Set Wizard:**
   - One-click batch transformation for mega-sets (`ALBUM` = Box Title, `DISCSUBTITLE` = Disc Title, `DISCNUMBER`/`TOTALDISCS`, `GROUPING`) for native LMS Material Skin collapsible accordions.
3. **Surgical Internet Tagging (MusicBrainz + Discogs + AcoustID):**
   - Optional `fpcalc` (Chromaprint) binary bundled or auto-located per OS (`fpcalc` / `fpcalc.exe`), degrading gracefully if absent.
   - Side-by-side diff preview (disk tags vs incoming cloud tags) with selective checkbox merging so `COMPOSER`/`CONDUCTOR` tags are never blindly clobbered.
   - High-res cover art fetcher saving to `front.jpg` (or embedded, configurable).
4. **LMS Living-Room Reflex (Optional Plugin/Integration):**
   - Configurable post-save JSON-RPC rescan webhook (e.g., `http://192.168.1.41:9000/jsonrpc.js`).
   - `.m3u8` playlist export using `local_library_root` ➜ `server_library_root` path translation.

# Phase 0: Mandatory 30-Minute Feasibility Spike (Go / No-Go Gate)
- [x] Scaffold minimal Flutter Desktop + Rust (`flutter_rust_bridge`) workspace on SER7 Linux (`Flutter 3.50.1`, `rustc 1.100.0`, `FRB 2.13.0` — 100k tracks over FFI in `144ms`).
- [x] Verify external OS folder drag-and-drop from Linux file manager into Flutter on Wayland (`umbriel`): **solo `desktop_drop` PASS** (`super_drag_and_drop` dropped due to GTK3 `FlView` `gtk_drag_dest_set` overwrite collision); `file_selector` fallback verified.
- [x] Prototype custom virtualized 100,000-row track table (fixed `itemExtent`, resizable headers, `Shift`/`Ctrl`/`Cmd` range & multi-select) and verify Impeller scroll feel (**PASS**).

# Actionable Tasks
- [x] **Phase 0:** Execute 30-minute Wayland DnD + 100k-row virtualized table spike and lock Go/No-Go (**GO — 2026-11-21**).
- [x] **Phase 1 (Rust Core):** Build `tagdeck_core` crate (`lofty` multi-format reader/writer with custom RFC 9639 in-place FLAC padding preservation, `rusqlite` FTS5 schema, incremental scanner, path/NFC/Windows-safe filename engine, dry-run + rollback journal) with `cargo test` corpus of dummy FLAC/MP3/M4A/Opus files (**DONE — 2026-11-22**, 16/16 tests + Muse audit fixes).
- [x] **Phase 2 (Core UI):** Wire `flutter_rust_bridge`, customizable N-pane cascading Column Browser, virtualized 100k-row Track Table, and Multi-Track `<Keep Various>` Inspector + Dry-Run Preview / Rollback (**DONE — 2026-11-22**, Muse review fixes applied).
- [x] **Phase 3 (Ingest & Box Sets):** Implement drag-to-playlist + watch-folder staging buffer, atomic auto-filer with dry-run diff modal, and Classical/Box Set Wizard (**DONE — 2026-11-22**).
- [x] **Phase 4 (Cloud & LMS):** Implement MusicBrainz/Discogs/AcoustID smart diff-and-merge modal, `front.jpg` art fetcher, and configurable LMS JSON-RPC + mapped `.m3u8` exporter (**DONE — 2026-11-23**).
- [x] **Phase 5 (Distribution):** Add GitHub Actions multi-OS release matrix (Linux AppImage/Flatpak, macOS `.dmg`, Windows installer) (**DONE — 2026-11-26**).
