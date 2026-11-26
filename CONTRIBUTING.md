# Contributing to TagDeck

Thanks for your interest in contributing to TagDeck!

## Architecture Overview

TagDeck is split into two layers bridged via `flutter_rust_bridge`:

- **`rust/tagdeck_core/`** — Pure Rust core library (tagging, in-place FLAC padding, SQLite FTS5 index, incremental scanner, staging ingest, path sanitization, rollback journal, cloud lookup clients, LMS JSON-RPC).
- **`rust/src/api/`** — Thin FFI surface exposed to Dart via `flutter_rust_bridge`.
- **`lib/`** — Flutter Desktop UI (Sidebar, cascading Column Browser, virtualized Track Table, `<Keep Various>` Inspector, dialogs, state controller).

## Safety Invariants (Please Respect)

1. **Never test against a real music library.** All automated tests must operate strictly on temporary synthetic fixtures (`tempfile::TempDir`).
2. **All mutations go through Dry-Run + Rollback Journal.** Never add a UI action that writes tags or moves/renames audio files directly without generating a preview plan and recording an atomic rollback batch.
3. **Keep SQLite on local SSD.** Never place the SQLite index database inside the music library directory (which may live on SMB/NAS).
4. **Cross-platform path safety.** Preserve Windows-safe filename sanitization, NFC Unicode normalization, and two-step case-only renames.

## Local Development Setup

### Prerequisites
- Flutter SDK (stable, Dart 3.14+)
- Rust toolchain (`rustup`, stable)
- **Linux:** `clang cmake ninja-build pkg-config libgtk-3-dev liblzma-dev`
- **macOS:** Xcode Command Line Tools
- **Windows:** Visual Studio Build Tools (C++ desktop workload)

### Verification Checklist (Before Opening a PR)

```bash
# 1. Rust tests & strict clippy
cargo test --manifest-path rust/Cargo.toml --workspace
cargo clippy --manifest-path rust/Cargo.toml --workspace --all-targets -- -D warnings

# 2. Flutter static analysis & widget/unit tests
flutter pub get
flutter analyze
flutter test

# 3. Release build sanity check for your OS
flutter build linux --release   # or macos / windows
```

### Regenerating FFI Bindings (If You Change `rust/src/api/`)

```bash
flutter_rust_bridge_codegen generate
```

## License

By contributing, you agree that your contributions will be licensed under the [MIT License](LICENSE).
