use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fs::File;
use std::path::Path;

use lofty::config::{ParseOptions, ParsingMode, WriteOptions};
use lofty::file::{AudioFile, FileType, TaggedFileExt};
use lofty::id3::v2::{ExtendedTextFrame, Frame, Id3v2Tag, UnsynchronizedTextFrame};
use lofty::mp4::{Atom, AtomData, AtomIdent, Ilst, Mp4Codec, Mp4File};
use lofty::mpeg::MpegFile;
use lofty::ogg::tag::VorbisComments;
use lofty::ogg::{OggPictureStorage, OpusFile, VorbisFile};
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::prelude::{MergeTag, SplitTag};
use lofty::probe::Probe;
use lofty::tag::{ItemKey, Tag, TagType};
use lofty::TextEncoding;

use crate::error::{Result, TagDeckError};
use crate::model::{
    parse_compilation_flag, parse_year_prefix, AudioFormat, AudioProperties, FieldPatch, TagPatch,
    TrackMetadata,
};
use crate::tagging::flac_inplace::read_flac_track_fast;
use crate::tagging::{
    join_multi_artist, parse_slash_pair, split_multi_artist, TagWriteOptions, TagWriteOutcome,
};

const ITUNES_MEAN: &str = "com.apple.iTunes";

fn format_error_chain(err: &dyn std::error::Error) -> String {
    let mut out = err.to_string();
    let mut source = err.source();
    while let Some(cause) = source {
        out.push_str(": ");
        out.push_str(&cause.to_string());
        source = cause.source();
    }
    out
}

/// Legacy early-2000s MP3 taggers often wrote non-alphabetic bytes (e.g. NUL/CR)
/// into the 3-byte ISO-639-2 language field of `COMM` / `USLT` frames. `lofty`
/// parses those permissively but refuses to serialize them back out unless all
/// 3 bytes are ASCII letters. Normalize invalid language codes to `XXX`
/// (ISO-639-2 "unspecified") while preserving the comment/lyrics payload.
fn sanitize_id3v2_for_write(id3: &mut Id3v2Tag) {
    let old = std::mem::take(id3);
    for mut frame in old {
        match &mut frame {
            Frame::Comment(c) if c.language.iter().any(|b| !b.is_ascii_alphabetic()) => {
                c.language = *b"XXX";
            }
            Frame::UnsynchronizedText(u)
                if u.language.iter().any(|b| !b.is_ascii_alphabetic()) =>
            {
                u.language = *b"XXX";
            }
            _ => {}
        }
        let _ = id3.insert(frame);
    }
}

pub fn read_track(path: &Path) -> Result<(TrackMetadata, AudioProperties)> {
    if path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("flac"))
    {
        return read_flac_track_fast(path);
    }

    let parse_opts = ParseOptions::new()
        .read_properties(true)
        .read_cover_art(false)
        .parsing_mode(ParsingMode::Relaxed);

    let probe = Probe::open(path)
        .map_err(|e| TagDeckError::AudioRead {
            path: path.to_path_buf(),
            message: e.to_string(),
        })?
        .guess_file_type()
        .map_err(|e| TagDeckError::AudioRead {
            path: path.to_path_buf(),
            message: e.to_string(),
        })?;

    let file_type = probe.file_type();

    match file_type {
        Some(FileType::Flac) => read_flac_track_fast(path),
        Some(FileType::Mp4) => {
            let mut file = File::open(path)?;
            let mp4 = Mp4File::read_from(&mut file, parse_opts).map_err(|e| TagDeckError::AudioRead {
                path: path.to_path_buf(),
                message: e.to_string(),
            })?;
            let codec = mp4.properties().codec();
            let fmt = if codec == Some(Mp4Codec::ALAC) {
                AudioFormat::Alac
            } else {
                AudioFormat::Mp4
            };
            let mut extras = BTreeMap::new();
            let mut orchestra = None;
            if let Some(ilst) = mp4.ilst() {
                extract_mp4_extra_atoms(ilst, &mut orchestra, &mut extras);
            }
            let tagged_file: lofty::file::TaggedFile = mp4.into();
            let mut meta = tagged_file
                .primary_tag()
                .map(extract_tag_metadata)
                .unwrap_or_default();
            if orchestra.is_some() {
                meta.orchestra = orchestra;
            }
            for (k, vals) in extras {
                meta.extra_tags.entry(k).or_default().extend(vals);
            }
            let props = extract_properties(tagged_file.properties(), fmt);
            Ok((meta, props))
        }
        Some(FileType::Mpeg) => {
            let mut file = File::open(path)?;
            let mpeg = MpegFile::read_from(&mut file, parse_opts).map_err(|e| {
                TagDeckError::AudioRead {
                    path: path.to_path_buf(),
                    message: e.to_string(),
                }
            })?;
            let mut extras = BTreeMap::new();
            let mut orchestra = None;
            if let Some(id3) = mpeg.id3v2() {
                extract_id3_txxx(id3, &mut orchestra, &mut extras);
            }
            let tagged_file: lofty::file::TaggedFile = mpeg.into();
            let mut meta = tagged_file
                .primary_tag()
                .or_else(|| tagged_file.first_tag())
                .map(extract_tag_metadata)
                .unwrap_or_default();
            if orchestra.is_some() {
                meta.orchestra = orchestra;
            }
            for (k, vals) in extras {
                meta.extra_tags.entry(k).or_default().extend(vals);
            }
            let props = extract_properties(tagged_file.properties(), AudioFormat::Mp3);
            Ok((meta, props))
        }
        Some(FileType::Opus) => {
            let mut file = File::open(path)?;
            let opus = OpusFile::read_from(&mut file, parse_opts).map_err(|e| {
                TagDeckError::AudioRead {
                    path: path.to_path_buf(),
                    message: e.to_string(),
                }
            })?;
            let meta = extract_vorbis_comments_metadata(opus.vorbis_comments());
            let tagged_file: lofty::file::TaggedFile = opus.into();
            let props = extract_properties(tagged_file.properties(), AudioFormat::Opus);
            Ok((meta, props))
        }
        Some(FileType::Vorbis) => {
            let mut file = File::open(path)?;
            let vorbis = VorbisFile::read_from(&mut file, parse_opts).map_err(|e| {
                TagDeckError::AudioRead {
                    path: path.to_path_buf(),
                    message: e.to_string(),
                }
            })?;
            let meta = extract_vorbis_comments_metadata(vorbis.vorbis_comments());
            let tagged_file: lofty::file::TaggedFile = vorbis.into();
            let props = extract_properties(tagged_file.properties(), AudioFormat::OggVorbis);
            Ok((meta, props))
        }
        Some(other_ft) => {
            let tagged = probe
                .options(parse_opts)
                .read()
                .map_err(|e| TagDeckError::AudioRead {
                    path: path.to_path_buf(),
                    message: e.to_string(),
                })?;
            let fmt = match other_ft {
                FileType::Wav => AudioFormat::Wav,
                FileType::Aiff => AudioFormat::Aiff,
                _ => AudioFormat::Unknown(format!("{other_ft:?}")),
            };
            let meta = tagged
                .primary_tag()
                .or_else(|| tagged.first_tag())
                .map(extract_tag_metadata)
                .unwrap_or_default();
            let props = extract_properties(tagged.properties(), fmt);
            Ok((meta, props))
        }
        None => Err(TagDeckError::UnsupportedFormat {
            path: path.to_path_buf(),
            detail: "Could not determine audio file type".to_string(),
        }),
    }
}

pub fn write_non_flac_patch(
    path: &Path,
    patch: &TagPatch,
    options: &TagWriteOptions,
) -> Result<TagWriteOutcome> {
    let parse_opts = ParseOptions::new()
        .read_properties(false)
        .parsing_mode(ParsingMode::Relaxed);
    let write_opts = WriteOptions::new()
        .use_id3v23(false)
        .preferred_padding(options.preferred_padding);

    let probe = Probe::open(path)
        .map_err(|e| TagDeckError::AudioWrite {
            path: path.to_path_buf(),
            message: e.to_string(),
        })?
        .guess_file_type()
        .map_err(|e| TagDeckError::AudioWrite {
            path: path.to_path_buf(),
            message: e.to_string(),
        })?;

    let file_type = probe.file_type().ok_or_else(|| TagDeckError::UnsupportedFormat {
        path: path.to_path_buf(),
        detail: "Unknown audio format".to_string(),
    })?;

    match file_type {
        FileType::Mpeg => {
            let mut file = File::open(path)?;
            let mut mpeg = MpegFile::read_from(&mut file, parse_opts).map_err(|e| {
                TagDeckError::AudioWrite {
                    path: path.to_path_buf(),
                    message: e.to_string(),
                }
            })?;
            drop(file);

            let mut id3 = mpeg
                .id3v2_mut()
                .map(std::mem::take)
                .unwrap_or_default();
            apply_id3_txxx_patch(&mut id3, patch);

            let (remainder, mut tag) = id3.split_tag();
            apply_patch_to_lofty_tag(&mut tag, patch);
            let mut merged = remainder.merge_tag(tag);
            apply_id3_lyrics_patch(&mut merged, &patch.lyrics);
            sanitize_id3v2_for_write(&mut merged);
            mpeg.set_id3v2(merged);

            mpeg.save_to_path(path, write_opts).map_err(|e| {
                TagDeckError::AudioWrite {
                    path: path.to_path_buf(),
                    message: format_error_chain(&e),
                }
            })?;
        }
        FileType::Mp4 => {
            let mut file = File::open(path)?;
            let mut mp4 = Mp4File::read_from(&mut file, parse_opts).map_err(|e| {
                TagDeckError::AudioWrite {
                    path: path.to_path_buf(),
                    message: e.to_string(),
                }
            })?;
            drop(file);

            let mut ilst = mp4
                .ilst_mut()
                .map(std::mem::take)
                .unwrap_or_default();
            apply_mp4_freeform_patch(&mut ilst, patch);

            let (remainder, mut tag) = ilst.split_tag();
            apply_patch_to_lofty_tag(&mut tag, patch);
            let merged = remainder.merge_tag(tag);
            mp4.set_ilst(merged);

            mp4.save_to_path(path, write_opts).map_err(|e| {
                TagDeckError::AudioWrite {
                    path: path.to_path_buf(),
                    message: e.to_string(),
                }
            })?;
        }
        FileType::Opus => {
            let mut file = File::open(path)?;
            let mut opus = OpusFile::read_from(&mut file, parse_opts).map_err(|e| {
                TagDeckError::AudioWrite {
                    path: path.to_path_buf(),
                    message: e.to_string(),
                }
            })?;
            drop(file);

            let vc = std::mem::take(opus.vorbis_comments_mut());
            let mut patched_vc = apply_vorbis_extra_patch(vc, patch);
            let (remainder, mut tag) = patched_vc.split_tag();
            apply_patch_to_lofty_tag(&mut tag, patch);
            patched_vc = remainder.merge_tag(tag);
            apply_vorbis_multi_artist(&mut patched_vc, &patch.artist);
            opus.set_vorbis_comments(patched_vc);

            opus.save_to_path(path, write_opts).map_err(|e| {
                TagDeckError::AudioWrite {
                    path: path.to_path_buf(),
                    message: e.to_string(),
                }
            })?;
        }
        FileType::Vorbis => {
            let mut file = File::open(path)?;
            let mut vorbis = VorbisFile::read_from(&mut file, parse_opts).map_err(|e| {
                TagDeckError::AudioWrite {
                    path: path.to_path_buf(),
                    message: e.to_string(),
                }
            })?;
            drop(file);

            let vc = std::mem::take(vorbis.vorbis_comments_mut());
            let mut patched_vc = apply_vorbis_extra_patch(vc, patch);
            let (remainder, mut tag) = patched_vc.split_tag();
            apply_patch_to_lofty_tag(&mut tag, patch);
            patched_vc = remainder.merge_tag(tag);
            apply_vorbis_multi_artist(&mut patched_vc, &patch.artist);
            vorbis.set_vorbis_comments(patched_vc);

            vorbis.save_to_path(path, write_opts).map_err(|e| {
                TagDeckError::AudioWrite {
                    path: path.to_path_buf(),
                    message: e.to_string(),
                }
            })?;
        }
        other_ft => {
            let mut tagged = probe
                .options(parse_opts)
                .read()
                .map_err(|e| TagDeckError::AudioWrite {
                    path: path.to_path_buf(),
                    message: e.to_string(),
                })?;
            let tag_type = other_ft.primary_tag_type();
            if tagged.tag(tag_type).is_none() {
                tagged.insert_tag(Tag::new(tag_type));
            }
            if let Some(tag) = tagged.tag_mut(tag_type) {
                apply_patch_to_lofty_tag(tag, patch);
            }
            tagged.save_to_path(path, write_opts).map_err(|e| {
                TagDeckError::AudioWrite {
                    path: path.to_path_buf(),
                    message: e.to_string(),
                }
            })?;
        }
    }

    let bytes_written = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    Ok(TagWriteOutcome {
        in_place: false,
        bytes_written,
        padding_remaining: None,
        audio_offset: None,
    })
}

pub fn read_non_flac_lyrics(path: &Path) -> Result<Option<String>> {
    let parse_opts = ParseOptions::new()
        .read_properties(false)
        .read_cover_art(false)
        .parsing_mode(ParsingMode::Relaxed);

    let tagged = Probe::open(path)
        .map_err(|e| TagDeckError::AudioRead {
            path: path.to_path_buf(),
            message: e.to_string(),
        })?
        .guess_file_type()
        .map_err(|e| TagDeckError::AudioRead {
            path: path.to_path_buf(),
            message: e.to_string(),
        })?;

    if tagged.file_type() == Some(FileType::Mpeg) {
        let mut file = File::open(path)?;
        let mpeg = MpegFile::read_from(&mut file, parse_opts).map_err(|e| {
            TagDeckError::AudioRead {
                path: path.to_path_buf(),
                message: e.to_string(),
            }
        })?;
        if let Some(id3) = mpeg.id3v2() {
            for frame in id3 {
                if let Frame::UnsynchronizedText(u) = frame {
                    if !u.content.trim().is_empty() {
                        return Ok(Some(u.content.to_string()));
                    }
                }
            }
        }
        return Ok(None);
    }

    let tagged = tagged
        .options(parse_opts)
        .read()
        .map_err(|e| TagDeckError::AudioRead {
            path: path.to_path_buf(),
            message: e.to_string(),
        })?;

    if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
        if let Some(lyrics) = tag.get_string(ItemKey::Lyrics) {
            if !lyrics.trim().is_empty() {
                return Ok(Some(lyrics.to_string()));
            }
        }
    }
    Ok(None)
}

pub fn read_non_flac_front_cover(path: &Path) -> Result<Option<(String, Vec<u8>)>> {
    let parse_opts = ParseOptions::new()
        .read_properties(false)
        .read_cover_art(true)
        .parsing_mode(ParsingMode::Relaxed);

    let tagged = Probe::open(path)
        .map_err(|e| TagDeckError::AudioRead {
            path: path.to_path_buf(),
            message: e.to_string(),
        })?
        .guess_file_type()
        .map_err(|e| TagDeckError::AudioRead {
            path: path.to_path_buf(),
            message: e.to_string(),
        })?
        .options(parse_opts)
        .read()
        .map_err(|e| TagDeckError::AudioRead {
            path: path.to_path_buf(),
            message: e.to_string(),
        })?;

    let tag = match tagged.primary_tag().or_else(|| tagged.first_tag()) {
        Some(t) => t,
        None => return Ok(None),
    };

    let pic = tag
        .pictures()
        .iter()
        .find(|p| p.pic_type() == PictureType::CoverFront)
        .or_else(|| tag.pictures().first());

    Ok(pic.map(|p| {
        let mime = p
            .mime_type()
            .map(|m| m.as_str().to_string())
            .unwrap_or_else(|| "image/jpeg".to_string());
        (mime, p.data().to_vec())
    }))
}

pub fn write_non_flac_front_cover(
    path: &Path,
    mime: &str,
    data: &[u8],
    options: &TagWriteOptions,
) -> Result<TagWriteOutcome> {
    let parse_opts = ParseOptions::new()
        .read_properties(false)
        .read_cover_art(true)
        .parsing_mode(ParsingMode::Relaxed);
    let write_opts = WriteOptions::new()
        .use_id3v23(false)
        .preferred_padding(options.preferred_padding);

    let probe = Probe::open(path)
        .map_err(|e| TagDeckError::AudioWrite {
            path: path.to_path_buf(),
            message: e.to_string(),
        })?
        .guess_file_type()
        .map_err(|e| TagDeckError::AudioWrite {
            path: path.to_path_buf(),
            message: e.to_string(),
        })?;

    let file_type = probe.file_type().ok_or_else(|| TagDeckError::UnsupportedFormat {
        path: path.to_path_buf(),
        detail: "Unknown audio format".to_string(),
    })?;

    let mut tagged = probe
        .options(parse_opts)
        .read()
        .map_err(|e| TagDeckError::AudioWrite {
            path: path.to_path_buf(),
            message: e.to_string(),
        })?;

    let tag_type = file_type.primary_tag_type();
    if tagged.tag(tag_type).is_none() {
        tagged.insert_tag(Tag::new(tag_type));
    }

    let mime_type = match mime.to_ascii_lowercase().as_str() {
        "image/png" => MimeType::Png,
        "image/webp" => MimeType::Unknown("image/webp".to_string()),
        _ => MimeType::Jpeg,
    };
    let pic = Picture::unchecked(data.to_vec())
        .pic_type(PictureType::CoverFront)
        .mime_type(mime_type)
        .build();

    if let Some(tag) = tagged.tag_mut(tag_type) {
        tag.remove_picture_type(PictureType::CoverFront);
        tag.push_picture(pic);
    }

    tagged.save_to_path(path, write_opts).map_err(|e| TagDeckError::AudioWrite {
        path: path.to_path_buf(),
        message: format_error_chain(&e),
    })?;

    let bytes_written = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    Ok(TagWriteOutcome {
        in_place: false,
        bytes_written,
        padding_remaining: None,
        audio_offset: None,
    })
}

fn extract_mp4_extra_atoms(
    ilst: &Ilst,
    orchestra: &mut Option<String>,
    extras: &mut BTreeMap<String, Vec<String>>,
) {
    for atom in ilst {
        if let AtomIdent::Freeform { mean, name } = atom.ident() {
            if mean == ITUNES_MEAN && is_unmapped_custom_key(name) {
                let vals: Vec<String> = atom
                    .data()
                    .filter_map(|d| match d {
                        AtomData::UTF8(s) | AtomData::UTF16(s) => Some(s.clone()),
                        _ => None,
                    })
                    .collect();
                if !vals.is_empty() {
                    if name.eq_ignore_ascii_case("ORCHESTRA") {
                        *orchestra = vals.into_iter().next();
                    } else {
                        extras
                            .entry(name.to_ascii_uppercase())
                            .or_default()
                            .extend(vals);
                    }
                }
            }
        }
    }
}

fn extract_id3_txxx(
    id3: &Id3v2Tag,
    orchestra: &mut Option<String>,
    extras: &mut BTreeMap<String, Vec<String>>,
) {
    for frame in id3 {
        if let Frame::UserText(txxx) = frame {
            let desc = txxx.description.trim();
            if desc.is_empty() {
                continue;
            }
            if desc.eq_ignore_ascii_case("ORCHESTRA") {
                *orchestra = Some(txxx.content.to_string());
            } else if is_unmapped_id3_txxx_key(desc) {
                extras
                    .entry(desc.to_ascii_uppercase())
                    .or_default()
                    .push(txxx.content.to_string());
            }
        }
    }
}

fn is_unmapped_custom_key(name: &str) -> bool {
    !matches!(
        name.to_ascii_uppercase().as_str(),
        "DISCSUBTITLE"
            | "SUBTITLE"
            | "ALBUMARTISTS"
            | "ARTISTS"
            | "CONDUCTOR"
            | "ENGINEER"
            | "LYRICIST"
            | "DJMIXER"
            | "MIXER"
            | "PRODUCER"
            | "LABEL"
            | "REMIXER"
            | "ORIGINALDATE"
            | "RELEASEDATE"
            | "ISRC"
            | "BARCODE"
            | "ACOUSTID ID"
            | "ACOUSTID FINGERPRINT"
            | "CATALOGNUMBER"
            | "MEDIA"
            | "COLOR"
            | "MOOD"
            | "BPM"
            | "INITIALKEY"
            | "REPLAYGAIN_ALBUM_GAIN"
            | "REPLAYGAIN_ALBUM_PEAK"
            | "REPLAYGAIN_TRACK_GAIN"
            | "REPLAYGAIN_TRACK_PEAK"
    )
}

fn is_unmapped_id3_txxx_key(desc: &str) -> bool {
    !matches!(
        desc.to_ascii_uppercase().as_str(),
        "WORK"
            | "CATALOGNUMBER"
            | "DISCSUBTITLE"
            | "ALBUMARTIST"
            | "ALBUM ARTIST"
            | "ALBUMARTISTS"
            | "ALBUM ARTISTS"
            | "CONDUCTOR"
            | "ORCHESTRA"
            | "MUSICBRAINZ WORK ID"
    )
}

fn extract_vorbis_comments_metadata(vc: &VorbisComments) -> TrackMetadata {
    let mut meta = TrackMetadata {
        has_artwork: !vc.pictures().is_empty(),
        artwork_count: vc.pictures().len() as u32,
        ..TrackMetadata::default()
    };

    let mut artists: Vec<&str> = Vec::new();
    for (raw_k, val) in vc.items() {
        let key = raw_k.to_ascii_uppercase();
        match key.as_str() {
            "TITLE" => meta.title = Some(val.to_string()),
            "ARTIST" => artists.push(val),
            "ALBUMARTIST" | "ALBUM ARTIST" => meta.album_artist = Some(val.to_string()),
            "ALBUM" => meta.album = Some(val.to_string()),
            "GENRE" => meta.genre = Some(val.to_string()),
            "DATE" => {
                if meta.year.is_none() {
                    meta.year = parse_year_prefix(val);
                }
                meta.date = Some(val.to_string());
            }
            "YEAR" => {
                if meta.year.is_none() {
                    meta.year = parse_year_prefix(val);
                }
                if meta.date.is_none() {
                    meta.date = Some(val.to_string());
                }
            }
            "TRACKNUMBER" => meta.track_number = val.split('/').next().and_then(|s| s.trim().parse().ok()),
            "TRACKTOTAL" | "TOTALTRACKS" => meta.total_tracks = val.trim().parse().ok(),
            "DISCNUMBER" => meta.disc_number = val.split('/').next().and_then(|s| s.trim().parse().ok()),
            "DISCTOTAL" | "TOTALDISCS" => meta.total_discs = val.trim().parse().ok(),
            "COMPOSER" => meta.composer = Some(val.to_string()),
            "CONDUCTOR" => meta.conductor = Some(val.to_string()),
            "PERFORMER" => meta.performer = Some(val.to_string()),
            "ORCHESTRA" => meta.orchestra = Some(val.to_string()),
            "WORK" => meta.work = Some(val.to_string()),
            "MOVEMENTNAME" => meta.movement = Some(val.to_string()),
            "DISCSUBTITLE" => meta.disc_subtitle = Some(val.to_string()),
            "GROUPING" => meta.grouping = Some(val.to_string()),
            "LABEL" | "ORGANIZATION" => meta.label = Some(val.to_string()),
            "CATALOGNUMBER" => meta.catalog_number = Some(val.to_string()),
            "COMMENT" | "DESCRIPTION" if meta.comment.is_none() => {
                meta.comment = Some(val.to_string());
            }
            "COMPILATION" => {
                meta.compilation = parse_compilation_flag(val);
            }
            _ => {
                meta.extra_tags
                    .entry(key)
                    .or_default()
                    .push(val.to_string());
            }
        }
    }
    meta.artist = join_multi_artist(&artists);
    meta
}

fn extract_tag_metadata(tag: &Tag) -> TrackMetadata {
    let mut meta = TrackMetadata {
        has_artwork: tag.picture_count() > 0,
        artwork_count: tag.picture_count(),
        ..TrackMetadata::default()
    };

    meta.title = tag.get_string(ItemKey::TrackTitle).map(str::to_string);
    let artists: Vec<&str> = tag.get_strings(ItemKey::TrackArtist).collect();
    meta.artist = join_multi_artist(&artists);
    meta.album_artist = tag.get_string(ItemKey::AlbumArtist).map(str::to_string);
    meta.album = tag.get_string(ItemKey::AlbumTitle).map(str::to_string);
    meta.genre = tag.get_string(ItemKey::Genre).map(str::to_string);
    meta.date = tag
        .get_string(ItemKey::RecordingDate)
        .or_else(|| tag.get_string(ItemKey::Year))
        .map(str::to_string);
    meta.year = tag
        .get_string(ItemKey::Year)
        .and_then(parse_year_prefix)
        .or_else(|| meta.date.as_deref().and_then(parse_year_prefix));
    let (parsed_track, parsed_track_total) = tag
        .get_string(ItemKey::TrackNumber)
        .map(parse_slash_pair)
        .unwrap_or((None, None));
    meta.track_number = parsed_track;
    meta.total_tracks = tag
        .get_string(ItemKey::TrackTotal)
        .and_then(|s| s.trim().parse().ok())
        .or(parsed_track_total);

    let (parsed_disc, parsed_disc_total) = tag
        .get_string(ItemKey::DiscNumber)
        .map(parse_slash_pair)
        .unwrap_or((None, None));
    meta.disc_number = parsed_disc;
    meta.total_discs = tag
        .get_string(ItemKey::DiscTotal)
        .and_then(|s| s.trim().parse().ok())
        .or(parsed_disc_total);
    meta.composer = tag.get_string(ItemKey::Composer).map(str::to_string);
    meta.conductor = tag.get_string(ItemKey::Conductor).map(str::to_string);
    meta.performer = tag.get_string(ItemKey::Performer).map(str::to_string);
    meta.work = tag.get_string(ItemKey::Work).map(str::to_string);
    meta.movement = tag.get_string(ItemKey::Movement).map(str::to_string);
    meta.disc_subtitle = tag.get_string(ItemKey::SetSubtitle).map(str::to_string);
    meta.grouping = tag
        .get_string(ItemKey::ContentGroup)
        .or_else(|| tag.get_string(ItemKey::AppleId3v2ContentGroup))
        .map(str::to_string);
    meta.label = tag
        .get_string(ItemKey::Label)
        .or_else(|| tag.get_string(ItemKey::Publisher))
        .map(str::to_string);
    meta.catalog_number = tag.get_string(ItemKey::CatalogNumber).map(str::to_string);
    meta.comment = tag.get_string(ItemKey::Comment).map(str::to_string);
    meta.compilation = tag
        .get_string(ItemKey::FlagCompilation)
        .is_some_and(parse_compilation_flag);

    meta
}

fn apply_patch_to_lofty_tag(tag: &mut Tag, patch: &TagPatch) {
    apply_lofty_str(tag, ItemKey::TrackTitle, &patch.title);
    apply_lofty_str(tag, ItemKey::TrackArtist, &patch.artist);
    apply_lofty_str(tag, ItemKey::AlbumArtist, &patch.album_artist);
    apply_lofty_str(tag, ItemKey::AlbumTitle, &patch.album);
    apply_lofty_str(tag, ItemKey::Genre, &patch.genre);

    match (&patch.date, &patch.year) {
        (FieldPatch::Set(d), FieldPatch::Keep) => {
            tag.insert_text(ItemKey::RecordingDate, d.clone());
            if let Some(y) = parse_year_prefix(d) {
                tag.insert_text(ItemKey::Year, y.to_string());
            }
        }
        (FieldPatch::Keep, FieldPatch::Set(y)) => {
            tag.insert_text(ItemKey::Year, y.to_string());
            if tag.get_string(ItemKey::RecordingDate).is_none() {
                tag.insert_text(ItemKey::RecordingDate, y.to_string());
            }
        }
        (FieldPatch::Set(d), FieldPatch::Set(y)) => {
            tag.insert_text(ItemKey::RecordingDate, d.clone());
            tag.insert_text(ItemKey::Year, y.to_string());
        }
        (FieldPatch::Clear, FieldPatch::Keep)
        | (FieldPatch::Keep, FieldPatch::Clear)
        | (FieldPatch::Clear, FieldPatch::Clear) => {
            tag.remove_key(ItemKey::RecordingDate);
            tag.remove_key(ItemKey::Year);
        }
        (FieldPatch::Clear, FieldPatch::Set(y)) => {
            tag.insert_text(ItemKey::Year, y.to_string());
            tag.insert_text(ItemKey::RecordingDate, y.to_string());
        }
        (FieldPatch::Set(d), FieldPatch::Clear) => {
            tag.insert_text(ItemKey::RecordingDate, d.clone());
            tag.remove_key(ItemKey::Year);
        }
        (FieldPatch::Keep, FieldPatch::Keep) => {}
    }

    apply_lofty_u32(tag, ItemKey::TrackNumber, &patch.track_number);
    apply_lofty_u32(tag, ItemKey::TrackTotal, &patch.total_tracks);
    apply_lofty_u32(tag, ItemKey::DiscNumber, &patch.disc_number);
    apply_lofty_u32(tag, ItemKey::DiscTotal, &patch.total_discs);

    apply_lofty_str(tag, ItemKey::Composer, &patch.composer);
    apply_lofty_str(tag, ItemKey::Conductor, &patch.conductor);
    apply_lofty_str(tag, ItemKey::Performer, &patch.performer);
    apply_lofty_str(tag, ItemKey::Work, &patch.work);
    apply_lofty_str(tag, ItemKey::Movement, &patch.movement);
    apply_lofty_str(tag, ItemKey::SetSubtitle, &patch.disc_subtitle);
    apply_lofty_str(tag, ItemKey::ContentGroup, &patch.grouping);

    match &patch.label {
        FieldPatch::Keep => {}
        FieldPatch::Set(v) => {
            tag.insert_text(ItemKey::Label, v.clone());
            if tag.tag_type() == TagType::Id3v2 {
                tag.insert_text(ItemKey::Publisher, v.clone());
            }
        }
        FieldPatch::Clear => {
            tag.remove_key(ItemKey::Label);
            tag.remove_key(ItemKey::Publisher);
        }
    }

    apply_lofty_str(tag, ItemKey::CatalogNumber, &patch.catalog_number);
    apply_lofty_str(tag, ItemKey::Comment, &patch.comment);
    apply_lofty_str(tag, ItemKey::Lyrics, &patch.lyrics);
    match patch.compilation {
        FieldPatch::Keep => {}
        FieldPatch::Set(true) => {
            tag.insert_text(ItemKey::FlagCompilation, "1".to_string());
        }
        FieldPatch::Set(false) | FieldPatch::Clear => {
            tag.remove_key(ItemKey::FlagCompilation);
        }
    }
}

fn apply_lofty_str(tag: &mut Tag, key: ItemKey, patch: &FieldPatch<String>) {
    match patch {
        FieldPatch::Keep => {}
        FieldPatch::Set(v) => {
            tag.insert_text(key, v.clone());
        }
        FieldPatch::Clear => {
            tag.remove_key(key);
        }
    }
}

fn apply_lofty_u32(tag: &mut Tag, key: ItemKey, patch: &FieldPatch<u32>) {
    match patch {
        FieldPatch::Keep => {}
        FieldPatch::Set(v) => {
            tag.insert_text(key, v.to_string());
        }
        FieldPatch::Clear => {
            tag.remove_key(key);
        }
    }
}

fn apply_id3_lyrics_patch(id3: &mut Id3v2Tag, lyrics: &FieldPatch<String>) {
    match lyrics {
        FieldPatch::Keep => {}
        FieldPatch::Set(val) => {
            let mut frames: Vec<Frame<'static>> = std::mem::take(id3).into_iter().collect();
            frames.retain(|f| !matches!(f, Frame::UnsynchronizedText(_)));
            for f in frames {
                id3.insert(f);
            }
            id3.insert(Frame::UnsynchronizedText(UnsynchronizedTextFrame::new(
                TextEncoding::UTF8,
                *b"XXX",
                Cow::Borrowed(""),
                Cow::Owned(val.clone()),
            )));
        }
        FieldPatch::Clear => {
            let mut frames: Vec<Frame<'static>> = std::mem::take(id3).into_iter().collect();
            frames.retain(|f| !matches!(f, Frame::UnsynchronizedText(_)));
            for f in frames {
                id3.insert(f);
            }
        }
    }
}

fn apply_id3_txxx_patch(id3: &mut Id3v2Tag, patch: &TagPatch) {
    match &patch.orchestra {
        FieldPatch::Keep => {}
        FieldPatch::Set(val) => {
            remove_id3_txxx(id3, "ORCHESTRA");
            id3.insert(Frame::UserText(ExtendedTextFrame::new(
                TextEncoding::UTF8,
                Cow::Borrowed("ORCHESTRA"),
                Cow::Owned(val.clone()),
            )));
        }
        FieldPatch::Clear => remove_id3_txxx(id3, "ORCHESTRA"),
    }

    for rem in &patch.extra_remove {
        remove_id3_txxx(id3, rem);
    }
    for (k, vals) in &patch.extra_set {
        let upper = k.to_ascii_uppercase();
        remove_id3_txxx(id3, &upper);
        if !vals.is_empty() {
            let joined = vals.join("; ");
            id3.insert(Frame::UserText(ExtendedTextFrame::new(
                TextEncoding::UTF8,
                Cow::Owned(upper),
                Cow::Owned(joined),
            )));
        }
    }
}

fn remove_id3_txxx(id3: &mut Id3v2Tag, key: &str) {
    let mut frames: Vec<Frame<'static>> = std::mem::take(id3).into_iter().collect();
    frames.retain(|f| {
        if let Frame::UserText(txxx) = f {
            !txxx.description.eq_ignore_ascii_case(key)
        } else {
            true
        }
    });
    for f in frames {
        id3.insert(f);
    }
}

fn apply_mp4_freeform_patch(ilst: &mut Ilst, patch: &TagPatch) {
    match &patch.orchestra {
        FieldPatch::Keep => {}
        FieldPatch::Set(val) => {
            remove_mp4_freeform(ilst, "ORCHESTRA");
            ilst.insert(Atom::new(
                AtomIdent::Freeform {
                    mean: Cow::Borrowed(ITUNES_MEAN),
                    name: Cow::Borrowed("ORCHESTRA"),
                },
                AtomData::UTF8(val.clone()),
            ));
        }
        FieldPatch::Clear => remove_mp4_freeform(ilst, "ORCHESTRA"),
    }

    for rem in &patch.extra_remove {
        remove_mp4_freeform(ilst, rem);
    }
    for (k, vals) in &patch.extra_set {
        let upper = k.to_ascii_uppercase();
        remove_mp4_freeform(ilst, &upper);
        for v in vals {
            ilst.insert(Atom::new(
                AtomIdent::Freeform {
                    mean: Cow::Borrowed(ITUNES_MEAN),
                    name: Cow::Owned(upper.clone()),
                },
                AtomData::UTF8(v.clone()),
            ));
        }
    }
}

fn remove_mp4_freeform(ilst: &mut Ilst, key: &str) {
    ilst.retain(|atom| match atom.ident() {
        AtomIdent::Freeform { mean, name } => {
            !(mean == ITUNES_MEAN && name.eq_ignore_ascii_case(key))
        }
        _ => true,
    });
}

fn apply_vorbis_multi_artist(vc: &mut VorbisComments, field: &FieldPatch<String>) {
    match field {
        FieldPatch::Keep => {}
        FieldPatch::Set(val) => {
            let _ = vc.remove("ARTIST").count();
            for artist in split_multi_artist(val) {
                vc.push("ARTIST".to_string(), artist);
            }
        }
        FieldPatch::Clear => {
            let _ = vc.remove("ARTIST").count();
        }
    }
}

fn apply_vorbis_extra_patch(mut vc: VorbisComments, patch: &TagPatch) -> VorbisComments {
    match &patch.orchestra {
        FieldPatch::Keep => {}
        FieldPatch::Set(val) => {
            let _ = vc.remove("ORCHESTRA").count();
            vc.insert("ORCHESTRA".to_string(), val.clone());
        }
        FieldPatch::Clear => {
            let _ = vc.remove("ORCHESTRA").count();
        }
    }
    for rem in &patch.extra_remove {
        let _ = vc.remove(&rem.to_ascii_uppercase()).count();
    }
    for (k, vals) in &patch.extra_set {
        let upper = k.to_ascii_uppercase();
        let _ = vc.remove(&upper).count();
        for v in vals {
            vc.push(upper.clone(), v.clone());
        }
    }
    vc
}

fn extract_properties(props: &lofty::properties::FileProperties, format: AudioFormat) -> AudioProperties {
    AudioProperties {
        duration_ms: props.duration().as_millis() as u64,
        bitrate_kbps: props.audio_bitrate().or_else(|| props.overall_bitrate()),
        sample_rate_hz: props.sample_rate(),
        bit_depth: props.bit_depth(),
        channels: props.channels(),
        format,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_tag_metadata_parses_slash_pair_track_and_disc_numbers() {
        let mut tag = Tag::new(TagType::Id3v2);
        tag.insert_text(ItemKey::TrackNumber, "3/14".to_string());
        tag.insert_text(ItemKey::DiscNumber, "2/5".to_string());

        let meta = extract_tag_metadata(&tag);
        assert_eq!(meta.track_number, Some(3));
        assert_eq!(meta.total_tracks, Some(14));
        assert_eq!(meta.disc_number, Some(2));
        assert_eq!(meta.total_discs, Some(5));
    }
}
