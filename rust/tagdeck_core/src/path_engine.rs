use std::fs;
use std::path::{Component, Path, PathBuf};

use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;

use crate::error::{Result, TagDeckError};
use crate::model::TrackMetadata;

pub const DEFAULT_STAGING_DIR: &str = ".tagdeck_staging";
pub const DEFAULT_DUPLICATES_DIR: &str = ".tagdeck_duplicates";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryConfig {
    pub local_library_root: PathBuf,
    pub server_library_root: Option<String>,
    pub staging_dir_name: String,
}

impl LibraryConfig {
    pub fn new(local_library_root: impl Into<PathBuf>) -> Self {
        Self {
            local_library_root: local_library_root.into(),
            server_library_root: None,
            staging_dir_name: DEFAULT_STAGING_DIR.to_string(),
        }
    }

    pub fn with_server_root(mut self, server_root: impl Into<String>) -> Self {
        self.server_library_root = Some(server_root.into());
        self
    }

    pub fn staging_root(&self) -> PathBuf {
        self.local_library_root.join(&self.staging_dir_name)
    }

    /// Validates that `rel_path` is strictly relative, free of `..` / root / prefix components,
    /// NFC-normalizes it, and returns the resolved path inside `local_library_root`.
    pub fn resolve_rel_path(&self, rel_path: &str) -> Result<PathBuf> {
        let cleaned = normalize_rel_path_str(rel_path)?;
        let mut out = self.local_library_root.clone();
        for seg in cleaned.split('/') {
            out.push(seg);
        }
        Ok(out)
    }

    /// Converts an absolute path under `local_library_root` into an NFC-normalized
    /// POSIX relative path string.
    pub fn to_rel_path(&self, abs_path: &Path) -> Result<String> {
        let rel = abs_path.strip_prefix(&self.local_library_root).map_err(|_| {
            TagDeckError::PathSafety(format!(
                "Path '{}' is outside library root '{}'",
                abs_path.display(),
                self.local_library_root.display()
            ))
        })?;

        let mut parts = Vec::new();
        for comp in rel.components() {
            match comp {
                Component::Normal(os) => {
                    let s = os.to_str().ok_or_else(|| {
                        TagDeckError::PathSafety("Non-UTF-8 path component".to_string())
                    })?;
                    parts.push(normalize_nfc(s));
                }
                Component::CurDir => {}
                _ => {
                    return Err(TagDeckError::PathSafety(format!(
                        "Disallowed path component in '{}'",
                        abs_path.display()
                    )));
                }
            }
        }

        if parts.is_empty() {
            return Err(TagDeckError::PathSafety(
                "Relative path cannot be empty".to_string(),
            ));
        }

        Ok(parts.join("/"))
    }

    pub fn is_in_staging(&self, rel_path: &str) -> bool {
        let norm = normalize_nfc(rel_path).replace('\\', "/");
        let trimmed = norm.trim_start_matches('/');
        trimmed == self.staging_dir_name
            || trimmed
                .strip_prefix(&self.staging_dir_name)
                .is_some_and(|rest| rest.starts_with('/'))
    }

    pub fn is_in_duplicates_quarantine(&self, rel_path: &str) -> bool {
        let norm = normalize_nfc(rel_path).replace('\\', "/");
        let trimmed = norm.trim_start_matches('/');
        trimmed == DEFAULT_DUPLICATES_DIR
            || trimmed
                .strip_prefix(DEFAULT_DUPLICATES_DIR)
                .is_some_and(|rest| rest.starts_with('/'))
    }
}

pub fn normalize_rel_path_str(rel_path: &str) -> Result<String> {
    let replaced = rel_path.replace('\\', "/");
    if replaced.trim().is_empty() {
        return Err(TagDeckError::PathSafety(
            "Relative path cannot be empty".to_string(),
        ));
    }
    if replaced.starts_with('/') {
        return Err(TagDeckError::PathSafety(format!(
            "Absolute path not allowed where relative path expected: '{rel_path}'"
        )));
    }
    if replaced.contains('\0') {
        return Err(TagDeckError::PathSafety(
            "NUL byte in path".to_string(),
        ));
    }

    let mut segments = Vec::new();
    for raw_seg in replaced.split('/') {
        if raw_seg.is_empty() || raw_seg == "." {
            continue;
        }
        if raw_seg == ".." {
            return Err(TagDeckError::PathSafety(format!(
                "Path traversal ('..') is forbidden: '{rel_path}'"
            )));
        }
        // Reject Windows drive prefix like C:
        if segments.is_empty() && raw_seg.len() >= 2 && raw_seg.as_bytes()[1] == b':' {
            return Err(TagDeckError::PathSafety(format!(
                "Drive-prefixed path is forbidden: '{rel_path}'"
            )));
        }
        segments.push(normalize_nfc(raw_seg));
    }

    if segments.is_empty() {
        return Err(TagDeckError::PathSafety(
            "Relative path resolved to empty".to_string(),
        ));
    }

    Ok(segments.join("/"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SanitizeOptions {
    pub colon_replacement: String,
    pub max_component_bytes: usize,
}

impl Default for SanitizeOptions {
    fn default() -> Self {
        Self {
            colon_replacement: " - ".to_string(),
            max_component_bytes: 200,
        }
    }
}

pub fn normalize_nfc(input: &str) -> String {
    input.nfc().collect()
}

pub fn sanitize_component(raw: &str, opts: &SanitizeOptions) -> String {
    let nfc = normalize_nfc(raw);
    let mut buf = String::with_capacity(nfc.len());

    for ch in nfc.chars() {
        match ch {
            ':' => buf.push_str(&opts.colon_replacement),
            '/' | '\\' | '?' | '*' | '"' | '<' | '>' | '|' => buf.push(' '),
            c if (c as u32) < 0x20 || c == '\x7F' => buf.push(' '),
            c => buf.push(c),
        }
    }

    // Collapse consecutive whitespace into single ASCII spaces
    let mut collapsed = String::with_capacity(buf.len());
    let mut prev_space = false;
    for ch in buf.chars() {
        if ch.is_whitespace() {
            if !prev_space {
                collapsed.push(' ');
                prev_space = true;
            }
        } else {
            collapsed.push(ch);
            prev_space = false;
        }
    }

    let mut sanitized = collapsed.trim().trim_end_matches(['.', ' ']).to_string();

    if sanitized.is_empty() {
        return "_".to_string();
    }

    if is_windows_reserved_name(&sanitized) {
        if let Some(dot_idx) = sanitized.find('.') {
            let (stem, rest) = sanitized.split_at(dot_idx);
            sanitized = format!("{stem}_{rest}");
        } else {
            sanitized.push('_');
        }
    }

    let max_bytes = opts.max_component_bytes.max(16);
    if sanitized.len() > max_bytes {
        let mut end = max_bytes;
        while end > 0 && !sanitized.is_char_boundary(end) {
            end -= 1;
        }
        sanitized.truncate(end);
        sanitized = sanitized.trim_end_matches(['.', ' ']).to_string();
        if sanitized.is_empty() {
            return "_".to_string();
        }
    }

    sanitized
}

fn is_windows_reserved_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name);
    let upper = stem.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

pub fn to_server_m3u8_path(config: &LibraryConfig, rel_path: &str) -> Result<String> {
    let server_root = config.server_library_root.as_deref().ok_or_else(|| {
        TagDeckError::InvalidConfig("server_library_root is not configured".to_string())
    })?;

    let norm_rel = normalize_rel_path_str(rel_path)?;
    let trimmed_root = server_root.replace('\\', "/");
    let trimmed_root = trimmed_root.trim_end_matches('/');

    if trimmed_root.is_empty() {
        Ok(format!("/{norm_rel}"))
    } else {
        Ok(format!("{trimmed_root}/{norm_rel}"))
    }
}

pub fn render_auto_file_rel_path(
    meta: &TrackMetadata,
    extension: &str,
    opts: &SanitizeOptions,
) -> String {
    let raw_artist = if meta.compilation {
        "Compilations"
    } else {
        meta.album_artist
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| meta.artist.as_deref().filter(|s| !s.trim().is_empty()))
            .unwrap_or("Unknown Artist")
    };

    let raw_album = meta
        .album
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Unknown Album");

    let raw_title = meta
        .title
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Untitled");

    let artist_dir = sanitize_component(raw_artist, opts);
    let album_dir = sanitize_component(raw_album, opts);
    let title_part = sanitize_component(raw_title, opts);

    let multi_disc = meta.total_discs.unwrap_or(1) > 1 || meta.disc_number.unwrap_or(1) > 1;
    let pad_disc = meta.total_discs.unwrap_or(1) >= 10 || meta.disc_number.unwrap_or(1) >= 10;
    let stem = match (multi_disc, pad_disc, meta.disc_number, meta.track_number) {
        (true, true, Some(disc), Some(track)) => format!("{disc:02}-{track:02} - {title_part}"),
        (true, true, None, Some(track)) => format!("01-{track:02} - {title_part}"),
        (true, false, Some(disc), Some(track)) => format!("{disc}-{track:02} - {title_part}"),
        (true, false, None, Some(track)) => format!("1-{track:02} - {title_part}"),
        (false, _, _, Some(track)) => format!("{track:02} - {title_part}"),
        (_, _, _, None) => title_part,
    };

    let clean_ext = extension.trim().trim_start_matches('.').to_ascii_lowercase();
    let filename = if clean_ext.is_empty() {
        sanitize_component(&stem, opts)
    } else {
        let mut ext_opts = opts.clone();
        // Reserve room for `.ext` inside max_component_bytes
        let suffix_len = clean_ext.len() + 1;
        ext_opts.max_component_bytes = opts.max_component_bytes.saturating_sub(suffix_len).max(16);
        let safe_stem = sanitize_component(&stem, &ext_opts);
        format!("{safe_stem}.{clean_ext}")
    };

    format!("{artist_dir}/{album_dir}/{filename}")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollisionPolicy {
    Error,
    Overwrite,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenameOutcome {
    pub moved: bool,
    pub two_step: bool,
}

pub fn is_case_only_rename(src: &Path, dst: &Path) -> bool {
    if src == dst {
        return false;
    }
    let src_norm = normalize_nfc(&src.to_string_lossy()).to_lowercase();
    let dst_norm = normalize_nfc(&dst.to_string_lossy()).to_lowercase();
    src_norm == dst_norm
}

/// Returns `true` if `dst` already exists on disk AND does NOT refer to the
/// same underlying file (inode/file-index) as `src`.
/// This safely distinguishes case-insensitive same-file renames (macOS APFS /
/// Windows NTFS / SMB) from distinct-file case collisions on case-sensitive
/// Linux filesystems (`Track.flac` vs `track.flac`).
pub fn is_distinct_existing_target(src: &Path, dst: &Path) -> bool {
    if !dst.exists() {
        return false;
    }
    !same_file::is_same_file(src, dst).unwrap_or(false)
}

pub fn safe_rename(
    config: &LibraryConfig,
    src_rel: &str,
    dst_rel: &str,
    policy: CollisionPolicy,
) -> Result<RenameOutcome> {
    let src_abs = config.resolve_rel_path(src_rel)?;
    let dst_abs = config.resolve_rel_path(dst_rel)?;

    if !src_abs.exists() {
        return Err(TagDeckError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("Source file does not exist: {}", src_abs.display()),
        )));
    }

    if src_abs == dst_abs {
        return Ok(RenameOutcome {
            moved: false,
            two_step: false,
        });
    }

    if policy == CollisionPolicy::Error && is_distinct_existing_target(&src_abs, &dst_abs) {
        return Err(TagDeckError::Collision { target: dst_abs });
    }

    if let Some(parent) = dst_abs.parent() {
        fs::create_dir_all(parent)?;
    }

    if is_case_only_rename(&src_abs, &dst_abs) {
        let parent = dst_abs.parent().unwrap_or(&config.local_library_root);
        let tmp_name = format!(".tagdeck_case_tmp_{}", Uuid::new_v4());
        let tmp_abs = parent.join(tmp_name);

        fs::rename(&src_abs, &tmp_abs)?;
        if let Err(err) = fs::rename(&tmp_abs, &dst_abs) {
            if let Err(rollback_err) = fs::rename(&tmp_abs, &src_abs) {
                return Err(TagDeckError::Io(std::io::Error::other(format!(
                    "Case-only rename to '{}' failed ({err}) and rollback from temp '{}' also failed ({rollback_err})",
                    dst_abs.display(),
                    tmp_abs.display()
                ))));
            }
            return Err(err.into());
        }

        return Ok(RenameOutcome {
            moved: true,
            two_step: true,
        });
    }

    fs::rename(&src_abs, &dst_abs)?;

    Ok(RenameOutcome {
        moved: true,
        two_step: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_and_resolve_preserve_leading_and_trailing_spaces_in_segments() {
        let rel = " Leading Space Artist/Album/01 Track.flac";
        assert_eq!(normalize_rel_path_str(rel).unwrap(), rel);

        let cfg = LibraryConfig::new("/music");
        assert_eq!(
            cfg.resolve_rel_path(rel).unwrap(),
            PathBuf::from("/music/ Leading Space Artist/Album/01 Track.flac")
        );

        let trailing = "Artist/Album/01 Track.flac ";
        assert_eq!(normalize_rel_path_str(trailing).unwrap(), trailing);
    }

    #[test]
    fn normalize_still_rejects_empty_whitespace_only_and_absolute_paths() {
        assert!(normalize_rel_path_str("").is_err());
        assert!(normalize_rel_path_str("   ").is_err());
        assert!(normalize_rel_path_str("/abs/path.flac").is_err());
        assert!(normalize_rel_path_str("../escape.flac").is_err());
    }
}
