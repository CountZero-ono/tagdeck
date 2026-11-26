# TagDeck

[![CI](https://github.com/CountZero-ono/tagdeck/actions/workflows/ci.yml/badge.svg)](https://github.com/CountZero-ono/tagdeck/actions/workflows/ci.yml)
[![Release](https://github.com/CountZero-ono/tagdeck/actions/workflows/release.yml/badge.svg)](https://github.com/CountZero-ono/tagdeck/actions/workflows/release.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-amber.svg)](LICENSE)

A native, GPU-accelerated, audio-free music library organizer and bulk tag studio for **Linux, macOS, and Windows**.

TagDeck is built for large local and NAS/SMB music archives (100,000+ FLAC/MP3/M4A/Opus tracks) with faithful Swinsian-style multi-pane browsing, header-only in-place tagging, mandatory dry-run previews, and a persistent rollback journal.

## Features

- **Customizable N-Pane Column Browser:** Up to 8 cascading panes across 17 SQLite-indexed dimensions (`Genre`, `Artist`, `Album Artist`, `Composer`, `Conductor`, `Performer`, `Orchestra`, `Work`, `Album`, `Disc Subtitle`, `Grouping`, `Year`, `Catalog Number`, `Label`, `Format`, `Top Folder`, `Audio Spec`) with `Standard` / `Classical` presets, top or side layout, and `Ctrl/Cmd+B` toggle.
- **100k+ Row Virtualized Track Table:** Smooth GPU-accelerated scrolling, sortable/resizable columns, full `Shift` / `Ctrl` / `Cmd` multi-selection, and Light / Dark / System themes.
- **`<Keep Various>` Multi-Track Inspector & Hygiene Radar:** Bulk edit tags across arbitrary selections, spot leading/trailing/double whitespace across your library, and clean them safely in one batch.
- **Header-Only Tagging & In-Place FLAC Padding:** Pure Rust `lofty` + custom RFC 9639 in-place FLAC padding writer (`METADATA_BLOCK_PADDING`) — zero audio decoding, no full-file rewrites over SMB when padding fits.
- **Dry-Run Preview & LIFO Rollback Journal:** Every bulk tag write, whitespace fix, auto-file move, box set transform, or cloud merge previews exact diffs and collisions before touching disk, and can be rolled back atomically.
- **Staging Ingest & Atomic Auto-Filer:** Drag folders onto the Sidebar Playlists section (or use the File Picker / non-destructive Watch Folder) to quarantine into `<library_root>/.tagdeck_staging/`, tag cleanly, and auto-file via same-mount atomic `rename()` with Windows-safe filename sanitization, NFC Unicode normalization, and two-step case-only renames.
- **Classical & Box Set Wizard:** Batch-structure mega box sets (`ALBUM`, `DISCSUBTITLE`, `DISCNUMBER`/`TOTALDISCS`, `GROUPING`) for clean Lyrion Music Server (LMS) Material Skin accordions.
- **Surgical Cloud Tagging & Cover Art:** MusicBrainz, Discogs, and AcoustID (`fpcalc` auto-discovery with graceful fallback) side-by-side diff-and-merge with classical fields protected as fill-empty-only by default, plus Cover Art Archive / Discogs art fetching (`front.jpg` sidecar or embedded `CoverFront`).
- **Lyrion Music Server (LMS) Integration:** Configurable JSON-RPC ping & incremental/full rescan, plus atomic `#EXTM3U` `.m3u8` playlist export with `local_library_root` → `server_library_root` POSIX path mapping.

## Architecture

- **UI:** Flutter Desktop (`material_ui`, Impeller GPU renderer)
- **Core Engine:** Pure Rust crate (`rust/tagdeck_core`) bridged via `flutter_rust_bridge`
- **Index:** Local-SSD SQLite3 + FTS5 (`rusqlite`, never stored on SMB/NAS shares) with SMB-tuned incremental `(path, mtime, size)` scanning

See [SPEC.md](SPEC.md) for the full design specification and [CHANGELOG.md](CHANGELOG.md) for release history.

## Installation

Download the latest prebuilt release from the [GitHub Releases](https://github.com/CountZero-ono/tagdeck/releases) page:

- **Linux:** `.AppImage`, `.flatpak`, or portable `.tar.gz`
- **macOS (Universal — Apple Silicon & Intel, macOS 12+):** `.dmg`
- **Windows (x64):** Inno Setup installer (`-setup.exe`) or portable `.zip`

Verify downloads against the attached `SHA256SUMS.txt`.

## Building from Source

### Prerequisites

- Flutter SDK (stable, Dart 3.14+)
- Rust toolchain (`rustup`, stable)
- **Linux:** `clang cmake ninja-build pkg-config libgtk-3-dev liblzma-dev`
- **macOS:** Xcode Command Line Tools
- **Windows:** Visual Studio Build Tools with C++ desktop workload
- **Optional:** `fpcalc` (Chromaprint) on `PATH` for AcoustID audio fingerprinting

### Run & Test

```bash
# Rust core tests & clippy
cargo test --manifest-path rust/Cargo.toml --workspace
cargo clippy --manifest-path rust/Cargo.toml --workspace --all-targets -- -D warnings

# Flutter analyze & tests
flutter pub get
flutter analyze
flutter test

# Build native release binary
flutter build linux --release   # or macos / windows
```

### Local Linux AppImage Packaging

```bash
flutter build linux --release
DOWNLOAD_APPIMAGETOOL=1 packaging/linux/build_appimage.sh --version 1.0.0
```

## Contributing

Contributions are welcome! Please read [CONTRIBUTING.md](CONTRIBUTING.md) before opening a pull request.

## License

Licensed under the [MIT License](LICENSE).
