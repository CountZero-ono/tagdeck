use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Result, TagDeckError};
use crate::path_engine::normalize_nfc;

pub const LOSSLESS_IMAGE_EXTENSIONS: &[&str] = &["flac", "wv", "ape", "wav", "tta", "m4a"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CueTimestamp {
    pub minutes: u32,
    pub seconds: u32,
    pub frames: u32,
}

impl CueTimestamp {
    /// Parses a CUE `MM:SS:FF` timestamp (75 CD frames per second).
    pub fn parse_msf(raw: &str) -> Result<Self> {
        let mut parts = raw.trim().split(':');
        let mm_s = parts.next();
        let ss_s = parts.next();
        let ff_s = parts.next();
        if parts.next().is_some() {
            return Err(TagDeckError::InvalidConfig(format!(
                "Invalid CUE timestamp '{raw}' (expected MM:SS:FF)"
            )));
        }
        let (Some(mm_s), Some(ss_s), Some(ff_s)) = (mm_s, ss_s, ff_s) else {
            return Err(TagDeckError::InvalidConfig(format!(
                "Invalid CUE timestamp '{raw}' (expected MM:SS:FF)"
            )));
        };

        let minutes: u32 = mm_s.parse().map_err(|_| {
            TagDeckError::InvalidConfig(format!("Invalid minutes in CUE timestamp '{raw}'"))
        })?;
        let seconds: u32 = ss_s.parse().map_err(|_| {
            TagDeckError::InvalidConfig(format!("Invalid seconds in CUE timestamp '{raw}'"))
        })?;
        let frames: u32 = ff_s.parse().map_err(|_| {
            TagDeckError::InvalidConfig(format!("Invalid frames in CUE timestamp '{raw}'"))
        })?;

        if seconds >= 60 || frames >= 75 {
            return Err(TagDeckError::InvalidConfig(format!(
                "Out-of-range CUE timestamp '{raw}' (seconds < 60, frames < 75)"
            )));
        }

        Ok(Self {
            minutes,
            seconds,
            frames,
        })
    }

    pub fn to_seconds_f64(self) -> f64 {
        self.minutes as f64 * 60.0 + self.seconds as f64 + self.frames as f64 / 75.0
    }

    pub fn to_ffmpeg_time(self) -> String {
        format!("{:.6}", self.to_seconds_f64())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CueTrack {
    pub number: u32,
    pub title: Option<String>,
    pub performer: Option<String>,
    pub isrc: Option<String>,
    pub index_00: Option<CueTimestamp>,
    pub index_01: Option<CueTimestamp>,
}

impl CueTrack {
    pub fn start_timestamp(&self) -> Option<CueTimestamp> {
        self.index_01.or(self.index_00)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CueFileEntry {
    pub filename: String,
    pub file_type: Option<String>,
    pub tracks: Vec<CueTrack>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CueSheet {
    pub performer: Option<String>,
    pub title: Option<String>,
    pub catalog: Option<String>,
    pub genre: Option<String>,
    pub date: Option<String>,
    pub disc_id: Option<String>,
    pub comment: Option<String>,
    pub files: Vec<CueFileEntry>,
}

impl CueSheet {
    pub fn total_audio_tracks(&self) -> u32 {
        self.files.iter().map(|f| f.tracks.len() as u32).sum()
    }
}

/// Decodes CUE bytes, stripping UTF-8 BOM and falling back to Windows-1252 / Latin-1.
pub fn decode_cue_bytes(bytes: &[u8]) -> String {
    let stripped = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    if let Ok(utf8) = std::str::from_utf8(stripped) {
        return utf8.to_string();
    }

    const CP1252_80_9F: [char; 32] = [
        '\u{20AC}', '\u{0081}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}',
        '\u{2021}', '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{008D}',
        '\u{017D}', '\u{008F}', '\u{0090}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}',
        '\u{2022}', '\u{2013}', '\u{2014}', '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}',
        '\u{0153}', '\u{009D}', '\u{017E}', '\u{0178}',
    ];

    let mut out = String::with_capacity(stripped.len());
    for &b in stripped {
        if (0x80..=0x9F).contains(&b) {
            out.push(CP1252_80_9F[(b - 0x80) as usize]);
        } else {
            out.push(b as char);
        }
    }
    out
}

pub fn parse_cue_file(path: &Path) -> Result<CueSheet> {
    let bytes = fs::read(path)?;
    let decoded = decode_cue_bytes(&bytes);
    parse_cue_str(&decoded)
}

pub fn parse_cue_str(input: &str) -> Result<CueSheet> {
    let mut sheet = CueSheet::default();
    let mut current_file: Option<CueFileEntry> = None;
    let mut current_track: Option<CueTrack> = None;

    for raw_line in input.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let (kw_raw, rest) = split_first_token(line);
        let kw = kw_raw.to_ascii_uppercase();

        match kw.as_str() {
            "REM" => {
                let (sub_raw, sub_rest) = split_first_token(rest);
                let sub = sub_raw.to_ascii_uppercase();
                let val = parse_cue_value(sub_rest);
                if val.is_empty() {
                    continue;
                }
                match sub.as_str() {
                    "GENRE" => sheet.genre = Some(val),
                    "DATE" => sheet.date = Some(val),
                    "DISCID" => sheet.disc_id = Some(val),
                    "COMMENT" => sheet.comment = Some(val),
                    _ => {}
                }
            }
            "CATALOG" => {
                let val = parse_cue_value(rest);
                if !val.is_empty() {
                    sheet.catalog = Some(val);
                }
            }
            "PERFORMER" => {
                let val = parse_cue_value(rest);
                if !val.is_empty() {
                    if let Some(ref mut tr) = current_track {
                        tr.performer = Some(val);
                    } else {
                        sheet.performer = Some(val);
                    }
                }
            }
            "TITLE" => {
                let val = parse_cue_value(rest);
                if !val.is_empty() {
                    if let Some(ref mut tr) = current_track {
                        tr.title = Some(val);
                    } else {
                        sheet.title = Some(val);
                    }
                }
            }
            "FILE" => {
                if let Some(tr) = current_track.take() {
                    if let Some(ref mut file) = current_file {
                        file.tracks.push(tr);
                    }
                }
                if let Some(file) = current_file.take() {
                    sheet.files.push(file);
                }
                let (filename, file_type) = parse_cue_file_args(rest);
                if filename.is_empty() {
                    return Err(TagDeckError::InvalidConfig(
                        "CUE FILE directive missing filename".to_string(),
                    ));
                }
                current_file = Some(CueFileEntry {
                    filename,
                    file_type,
                    tracks: Vec::new(),
                });
            }
            "TRACK" => {
                if let Some(tr) = current_track.take() {
                    if let Some(ref mut file) = current_file {
                        file.tracks.push(tr);
                    }
                }
                let (num_str, kind_rest) = split_first_token(rest);
                let (kind_raw, _) = split_first_token(kind_rest);
                if kind_raw.eq_ignore_ascii_case("AUDIO") {
                    let number: u32 = num_str.parse().map_err(|_| {
                        TagDeckError::InvalidConfig(format!("Invalid CUE track number '{num_str}'"))
                    })?;
                    if current_file.is_none() {
                        return Err(TagDeckError::InvalidConfig(
                            "CUE TRACK appeared before any FILE directive".to_string(),
                        ));
                    }
                    current_track = Some(CueTrack {
                        number,
                        title: None,
                        performer: None,
                        isrc: None,
                        index_00: None,
                        index_01: None,
                    });
                } else {
                    current_track = None;
                }
            }
            "ISRC" => {
                if let Some(ref mut tr) = current_track {
                    let val = parse_cue_value(rest);
                    if !val.is_empty() {
                        tr.isrc = Some(val);
                    }
                }
            }
            "INDEX" => {
                if let Some(ref mut tr) = current_track {
                    let (idx_raw, ts_rest) = split_first_token(rest);
                    let (ts_tok, _) = split_first_token(ts_rest);
                    if idx_raw == "00" || idx_raw == "0" {
                        tr.index_00 = Some(CueTimestamp::parse_msf(ts_tok)?);
                    } else if idx_raw == "01" || idx_raw == "1" {
                        tr.index_01 = Some(CueTimestamp::parse_msf(ts_tok)?);
                    }
                }
            }
            _ => {}
        }
    }

    if let Some(tr) = current_track.take() {
        if let Some(ref mut file) = current_file {
            file.tracks.push(tr);
        }
    }
    if let Some(file) = current_file.take() {
        sheet.files.push(file);
    }

    if sheet.files.is_empty() || sheet.total_audio_tracks() == 0 {
        return Err(TagDeckError::InvalidConfig(
            "CUE sheet contains no audio tracks".to_string(),
        ));
    }
    for file in &sheet.files {
        for tr in &file.tracks {
            if tr.start_timestamp().is_none() {
                return Err(TagDeckError::InvalidConfig(format!(
                    "CUE track {:02} is missing an INDEX 01/00 timestamp",
                    tr.number
                )));
            }
        }
    }

    Ok(sheet)
}

pub fn is_lossless_image_extension(ext: &str) -> bool {
    let clean = ext.trim().trim_start_matches('.');
    LOSSLESS_IMAGE_EXTENSIONS
        .iter()
        .any(|cand| cand.eq_ignore_ascii_case(clean))
}

/// Resolves the companion lossless image for a CUE `FILE` entry, handling EAC `.wav` -> `.flac`/`.ape`/`.wv` mismatches.
pub fn resolve_cue_audio_file(
    cue_path: &Path,
    cue_filename: &str,
    total_file_entries: usize,
) -> Option<PathBuf> {
    let cue_dir = cue_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));

    let basename = cue_filename
        .split(['/', '\\'])
        .rfind(|s| !s.is_empty())?;
    if basename == "." || basename == ".." {
        return None;
    }

    // Priority 1: Exact file match (then case-insensitive filename match on POSIX filesystems).
    let exact = cue_dir.join(basename);
    if exact.is_file() {
        return Some(exact);
    }

    let entries: Vec<PathBuf> = fs::read_dir(cue_dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();

    let norm_basename = normalize_nfc(basename).to_lowercase();
    if let Some(ci_match) = entries.iter().find(|p| {
        p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| normalize_nfc(n).to_lowercase() == norm_basename)
    }) {
        return Some(ci_match.clone());
    }

    // Priority 2: Same stem with supported lossless image extension (preferring LOSSLESS_IMAGE_EXTENSIONS order).
    let target_stem = Path::new(basename)
        .file_stem()
        .and_then(|s| s.to_str())
        .map(|s| normalize_nfc(s).to_lowercase());

    if let Some(ref stem_lc) = target_stem {
        let mut same_stem_matches: Vec<(usize, PathBuf)> = entries
            .iter()
            .filter_map(|p| {
                let ext = p.extension()?.to_str()?;
                let prio = LOSSLESS_IMAGE_EXTENSIONS
                    .iter()
                    .position(|e| e.eq_ignore_ascii_case(ext))?;
                let cand_stem = p.file_stem()?.to_str()?;
                if normalize_nfc(cand_stem).to_lowercase() == *stem_lc {
                    Some((prio, p.clone()))
                } else {
                    None
                }
            })
            .collect();
        same_stem_matches.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        if let Some((_, best)) = same_stem_matches.into_iter().next() {
            return Some(best);
        }
    }

    // Priority 3: Single-FILE CUE + single lossless image file in the same directory.
    if total_file_entries == 1 {
        let lossless_files: Vec<PathBuf> = entries
            .into_iter()
            .filter(|p| {
                p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(is_lossless_image_extension)
            })
            .collect();
        if lossless_files.len() == 1 {
            return lossless_files.into_iter().next();
        }
    }

    None
}

fn split_first_token(s: &str) -> (&str, &str) {
    let trimmed = s.trim_start();
    match trimmed.find(char::is_whitespace) {
        Some(idx) => (&trimmed[..idx], trimmed[idx..].trim_start()),
        None => (trimmed, ""),
    }
}

fn parse_cue_value(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(after_open) = trimmed.strip_prefix('"') {
        let mut out = String::with_capacity(after_open.len());
        let mut chars = after_open.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                if let Some(next) = chars.next() {
                    out.push(next);
                }
            } else if c == '"' {
                break;
            } else {
                out.push(c);
            }
        }
        return normalize_nfc(out.trim());
    }
    normalize_nfc(trimmed)
}

fn parse_cue_file_args(raw: &str) -> (String, Option<String>) {
    let trimmed = raw.trim();
    if let Some(after_open) = trimmed.strip_prefix('"') {
        let mut filename = String::with_capacity(after_open.len());
        let mut rest = "";
        let mut idx_iter = after_open.char_indices();
        while let Some((idx, c)) = idx_iter.next() {
            if c == '\\' {
                if let Some((_, next)) = idx_iter.next() {
                    filename.push(next);
                }
            } else if c == '"' {
                rest = after_open[idx + 1..].trim();
                break;
            } else {
                filename.push(c);
            }
        }
        let file_type = rest
            .split_whitespace()
            .next()
            .filter(|s| !s.is_empty())
            .map(|s| s.to_ascii_uppercase());
        return (normalize_nfc(filename.trim()), file_type);
    }

    if let Some((left, right)) = trimmed.rsplit_once(char::is_whitespace) {
        let upper = right.trim().to_ascii_uppercase();
        if matches!(
            upper.as_str(),
            "WAVE" | "BINARY" | "MOTOROLA" | "AIFF" | "MP3"
        ) {
            return (normalize_nfc(left.trim()), Some(upper));
        }
    }

    (normalize_nfc(trimmed), None)
}
