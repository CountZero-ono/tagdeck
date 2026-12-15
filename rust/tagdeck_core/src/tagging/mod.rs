pub mod flac_inplace;
pub mod lofty_io;

use std::path::Path;

use crate::error::Result;
use crate::model::{AudioProperties, TagPatch, TrackMetadata};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagWriteOptions {
    pub preferred_padding: u32,
    pub preserve_artwork: bool,
}

impl Default for TagWriteOptions {
    fn default() -> Self {
        Self {
            preferred_padding: 4096,
            preserve_artwork: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagWriteOutcome {
    pub in_place: bool,
    pub bytes_written: u64,
    pub padding_remaining: Option<u32>,
    pub audio_offset: Option<u64>,
}

pub fn is_supported_audio_extension(ext: &str) -> bool {
    matches!(
        ext.trim().trim_start_matches('.').to_ascii_lowercase().as_str(),
        "flac" | "mp3" | "m4a" | "mp4" | "opus" | "ogg" | "oga" | "wav" | "aif" | "aiff"
    )
}

pub fn read_track(path: &Path) -> Result<(TrackMetadata, AudioProperties)> {
    lofty_io::read_track(path)
}

pub fn read_track_lyrics(path: &Path) -> Result<Option<String>> {
    if is_flac_file(path) {
        flac_inplace::read_flac_lyrics(path)
    } else {
        lofty_io::read_non_flac_lyrics(path)
    }
}

pub fn write_track_patch(
    path: &Path,
    patch: &TagPatch,
    options: &TagWriteOptions,
) -> Result<TagWriteOutcome> {
    if is_flac_file(path) {
        flac_inplace::write_flac_patch_inplace(path, patch, options)
    } else {
        lofty_io::write_non_flac_patch(path, patch, options)
    }
}

pub fn read_embedded_front_cover(path: &Path) -> Result<Option<(String, Vec<u8>)>> {
    if is_flac_file(path) {
        flac_inplace::read_flac_front_cover(path)
    } else {
        lofty_io::read_non_flac_front_cover(path)
    }
}

pub fn write_embedded_front_cover(
    path: &Path,
    mime: &str,
    data: &[u8],
    options: &TagWriteOptions,
) -> Result<TagWriteOutcome> {
    if is_flac_file(path) {
        flac_inplace::write_flac_front_cover(path, mime, data, options)
    } else {
        lofty_io::write_non_flac_front_cover(path, mime, data, options)
    }
}

fn is_flac_file(path: &Path) -> bool {
    if path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("flac"))
    {
        return true;
    }
    if let Ok(mut f) = std::fs::File::open(path) {
        use std::io::Read;
        let mut buf = [0u8; 4];
        if f.read_exact(&mut buf).is_ok() && &buf == b"fLaC" {
            return true;
        }
    }
    false
}

pub(crate) fn parse_slash_pair(raw: &str) -> (Option<u32>, Option<u32>) {
    let trimmed = raw.trim();
    if let Some((a, b)) = trimmed.split_once('/') {
        (a.trim().parse::<u32>().ok(), b.trim().parse::<u32>().ok())
    } else {
        (trimmed.parse::<u32>().ok(), None)
    }
}

/// Splits a `;`-delimited artist string into individual artist values for
/// native multi-value Vorbis `ARTIST=` tags (understood by both LMS and Volumio/MPD).
/// If there is no `;`, returns the single value verbatim so whitespace-trim
/// rollback remains 100% lossless.
pub(crate) fn split_multi_artist(raw: &str) -> Vec<String> {
    if !raw.contains(';') {
        return vec![raw.to_string()];
    }
    let parts: Vec<String> = raw
        .split(';')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    if parts.is_empty() {
        vec![raw.to_string()]
    } else {
        parts
    }
}

/// Joins one or more `ARTIST` tag values for display/indexing in TagDeck.
pub(crate) fn join_multi_artist<S: AsRef<str>>(values: &[S]) -> Option<String> {
    if values.is_empty() {
        None
    } else if values.len() == 1 {
        Some(values[0].as_ref().to_string())
    } else {
        Some(
            values
                .iter()
                .map(|s| s.as_ref())
                .collect::<Vec<_>>()
                .join("; "),
        )
    }
}
