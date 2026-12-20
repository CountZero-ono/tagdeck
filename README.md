# TagDeck

[![CI](https://github.com/CountZero-ono/tagdeck/actions/workflows/ci.yml/badge.svg)](https://github.com/CountZero-ono/tagdeck/actions/workflows/ci.yml)
[![Release](https://github.com/CountZero-ono/tagdeck/actions/workflows/release.yml/badge.svg)](https://github.com/CountZero-ono/tagdeck/actions/workflows/release.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-amber.svg)](LICENSE)

**For people who care how their music collection looks, not only how it sounds.**

You spent years building your collection: the rips, the box sets, the out-of-print pressings, the bootleg that took three weeks to track down. Then you open your music player and find *"Track 07"*, three spellings of *Shostakovich*, and an opera spread across forty "albums".

TagDeck is a quiet, fast workspace for putting it right. It doesn't play music. It looks after the information around your music (names, credits, covers, order) so that every player you use shows your collection the way you see it.

Free and open source, for **Linux, macOS, and Windows**.

![TagDeck browsing a 46,000-track collection](docs/screenshots/01-library.png)

---

## What it feels like

**Browse the way you think.** Narrow your library by genre, then composer, then conductor or ensemble, then work, in side-by-side columns that update as you click. Classical listeners get a layout made for them: composer, work, orchestra, performer. If you've used Swinsian or the old iTunes column browser, you'll feel at home right away.

![Four-column classical and opera browsing in TagDeck](docs/screenshots/02-classical.png)

**Fix a hundred albums as easily as one.** Select a whole discography, change the artist name once, and you're done. Fields that differ across your selection stay as they are until you decide otherwise.

**Nothing changes until you say so.** Before any edit touches your files, TagDeck shows you a clear before-and-after preview of every track that will change. Changed your mind afterwards? Every batch can be undone, even days later.

![Dry-run preview before saving a bulk edit](docs/screenshots/04-preview.png)

**Let the world's music catalogues help.** Look up albums on MusicBrainz and Discogs, or identify a mystery track by its audio fingerprint. You see your version and theirs side by side, and you choose what to keep. Your carefully entered classical credits are protected by default.

![Side-by-side catalogue lookup and merge](docs/screenshots/03-catalogue-lookup.png)

**Covers that belong.** Find and add proper album art in one step.

**Tame the box sets.** That 60-CD anthology becomes a single tidy album with named discs, instead of sixty strangers in your library.

**A tidy front door for new music.** Drop a fresh download onto TagDeck—even a single-file EAC rip with a `.cue` sheet (FLAC, WavPack, APE, TTA, or ALAC). It automatically splits `.cue` album images into lossless tagged FLAC tracks in a holding area while you review them, then files everything neatly into your library with sensible folder and file names on every system.

**Catches the small stuff—and duplicates.** Stray spaces, double spaces, near-duplicate artist names, and accidental same-album or cross-album duplicates: TagDeck flags them in the sidebar, moves unwanted copies safely into a reversible **Duplicates Quarantine** (never silent deletion), and can optionally keep your folders organized automatically as you edit tags.

**Big libraries welcome.** Built for collections of 100,000 tracks and more, whether they live on your computer or on a home network drive. Scrolling stays smooth and searching is instant.

**Plays well with your music server.** Whether you run **Lyrion Music Server** (formerly Logitech Media Server / Squeezebox) or **Volumio** (v3 & v4), TagDeck can test the connection, trigger library refreshes automatically after edits, export native `.m3u8` and Volumio `.json` playlists, and write standard multi-value `ARTIST=` tags (`;` separated) that both servers index cleanly.

Works with FLAC, MP3, AAC/ALAC (M4A), and Opus.

---

## Get TagDeck

Download the latest version from the [Releases page](https://github.com/CountZero-ono/tagdeck/releases):

| Your computer | Download |
|---|---|
| **Mac** (Apple Silicon or Intel, macOS 12+) | `.dmg`, or `brew install --cask --no-quarantine CountZero-ono/tap/tagdeck` |
| **Windows** (64-bit) | `-setup.exe` installer, or portable `.zip` |
| **Linux** | `.AppImage` (easiest), `.flatpak`, or `.tar.gz` |

> **First open on macOS or Windows:** TagDeck is free, MIT-licensed, and built in public via GitHub Actions (with `SHA256SUMS.txt` on every release), without paid Apple or Microsoft signing subscriptions.
> - **macOS:** Drag `TagDeck.app` to Applications, then open **System Settings → Privacy & Security → Open Anyway** (or run `xattr -cr /Applications/TagDeck.app` once in Terminal).
> - **Windows:** If SmartScreen appears, click **More info → Run anyway** once.

---

## Why "doesn't play music"?

On purpose. You already have a player you love: a hi-fi streamer, Roon, Lyrion, foobar2000, your phone. TagDeck doesn't try to replace it. It makes sure that whatever you listen through, the right names, the right covers, and the right order show up.

---

## For developers

TagDeck is a Flutter desktop app with a Rust core. Build instructions, architecture notes, and the full design spec are in [SPEC.md](SPEC.md) and [CONTRIBUTING.md](CONTRIBUTING.md). Release history is in [CHANGELOG.md](CHANGELOG.md).

<details>
<summary>Quick build from source</summary>

**Prerequisites:** Flutter SDK (stable, Dart 3.14+), Rust (`rustup`, stable).
Linux also needs `clang cmake ninja-build pkg-config libgtk-3-dev liblzma-dev`; macOS needs Xcode Command Line Tools; Windows needs Visual Studio Build Tools (C++ desktop workload). Optional: `fpcalc` (Chromaprint) on `PATH` for audio fingerprinting, and `ffmpeg` for automatic CUE + lossless album splitting.

```bash
cargo test --manifest-path rust/Cargo.toml --workspace
flutter pub get && flutter analyze && flutter test
flutter build linux --release   # or macos / windows
```

Linux AppImage:

```bash
DOWNLOAD_APPIMAGETOOL=1 packaging/linux/build_appimage.sh --version 1.3.0
```

</details>

## License

Free and open source under the [MIT License](LICENSE).
