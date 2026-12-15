use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use std::path::Path;

use uuid::Uuid;

use crate::error::{Result, TagDeckError};
use crate::model::{
    parse_compilation_flag, parse_year_prefix, AudioFormat, AudioProperties, FieldPatch, TagPatch,
    TrackMetadata,
};
use crate::tagging::{
    join_multi_artist, parse_slash_pair, split_multi_artist, TagWriteOptions, TagWriteOutcome,
};

const BLOCK_STREAMINFO: u8 = 0;
const BLOCK_PADDING: u8 = 1;
const BLOCK_VORBIS_COMMENT: u8 = 4;
const BLOCK_PICTURE: u8 = 6;
const MAX_BLOCK_PAYLOAD: usize = 0x00FF_FFFF;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlacBlockHeader {
    pub is_last: bool,
    pub block_type: u8,
    pub length: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlacBlock {
    pub block_type: u8,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlacLayout {
    pub metadata_start: u64,
    pub metadata_end: u64,
    pub audio_offset: u64,
    pub file_size: u64,
    pub padding_bytes: u64,
    pub block_headers: Vec<FlacBlockHeader>,
    pub vorbis_vendor: String,
    pub vorbis_comments: Vec<(String, String)>,
    pub picture_count: u32,
}

pub fn inspect_flac_layout(path: &Path) -> Result<FlacLayout> {
    let mut file = File::open(path)?;
    let file_size = file.metadata()?.len();
    let (metadata_start, blocks, metadata_end) = read_flac_blocks(&mut file, path)?;

    let mut padding_bytes = 0u64;
    let mut block_headers = Vec::with_capacity(blocks.len());
    let mut vorbis_vendor = String::new();
    let mut vorbis_comments = Vec::new();
    let mut picture_count = 0u32;

    for (idx, b) in blocks.iter().enumerate() {
        block_headers.push(FlacBlockHeader {
            is_last: idx + 1 == blocks.len(),
            block_type: b.block_type,
            length: b.data.len() as u32,
        });
        match b.block_type {
            BLOCK_PADDING => padding_bytes += b.data.len() as u64,
            BLOCK_VORBIS_COMMENT => {
                let (vendor, comments) = parse_vorbis_comment_block(&b.data, path)?;
                vorbis_vendor = vendor;
                vorbis_comments = comments;
            }
            BLOCK_PICTURE => picture_count += 1,
            _ => {}
        }
    }

    Ok(FlacLayout {
        metadata_start,
        metadata_end,
        audio_offset: metadata_end,
        file_size,
        padding_bytes,
        block_headers,
        vorbis_vendor,
        vorbis_comments,
        picture_count,
    })
}

pub fn read_flac_metadata(path: &Path) -> Result<TrackMetadata> {
    let layout = inspect_flac_layout(path)?;
    Ok(vorbis_comments_to_metadata(
        layout.vorbis_comments,
        layout.picture_count,
    ))
}

/// Single-open, zero-artwork FLAC reader tuned for high-latency SMB shares.
/// Reads `STREAMINFO` (34 bytes) and `VORBIS_COMMENT` while `seek`-skipping
/// `PICTURE`, `PADDING`, and other metadata blocks without pulling cover art
/// payloads across the network.
pub fn read_flac_track_fast(path: &Path) -> Result<(TrackMetadata, AudioProperties)> {
    let file = File::open(path)?;
    let file_size = file.metadata()?.len();
    let mut reader = BufReader::with_capacity(8192, file);

    let mut probe = [0u8; 10];
    reader.read_exact(&mut probe)?;

    let flac_offset = if &probe[0..3] == b"ID3" {
        let size = syncsafe_u32(&probe[6..10]) as u64;
        let has_footer = (probe[5] & 0x10) != 0;
        10 + size + if has_footer { 10 } else { 0 }
    } else {
        0
    };

    if flac_offset.saturating_add(4) > file_size {
        return Err(TagDeckError::AudioRead {
            path: path.to_path_buf(),
            message: "Truncated FLAC header past end of file".to_string(),
        });
    }

    reader.seek(SeekFrom::Start(flac_offset))?;
    let mut magic = [0u8; 4];
    reader.read_exact(&mut magic)?;
    if &magic != b"fLaC" {
        return Err(TagDeckError::AudioRead {
            path: path.to_path_buf(),
            message: "Missing fLaC stream marker".to_string(),
        });
    }

    let mut pos = flac_offset + 4;
    let mut is_last = false;
    let mut sample_rate_hz: Option<u32> = None;
    let mut channels: Option<u8> = None;
    let mut bit_depth: Option<u8> = None;
    let mut total_samples: u64 = 0;
    let mut comments: Vec<(String, String)> = Vec::new();
    let mut picture_count: u32 = 0;

    while !is_last {
        let mut hdr = [0u8; 4];
        reader.read_exact(&mut hdr)?;
        pos = pos.saturating_add(4);
        is_last = (hdr[0] & 0x80) != 0;
        let block_type = hdr[0] & 0x7F;
        let len = ((hdr[1] as usize) << 16) | ((hdr[2] as usize) << 8) | (hdr[3] as usize);

        if (len as u64) > file_size.saturating_sub(pos) {
            return Err(TagDeckError::AudioRead {
                path: path.to_path_buf(),
                message: format!("FLAC metadata block length ({len}) exceeds remaining file size"),
            });
        }

        match block_type {
            BLOCK_STREAMINFO if len == 34 => {
                let mut d = [0u8; 34];
                reader.read_exact(&mut d)?;
                let sr = ((d[10] as u32) << 12) | ((d[11] as u32) << 4) | ((d[12] as u32) >> 4);
                let ch = ((d[12] >> 1) & 0x07) + 1;
                let bps = (((d[12] & 0x01) << 4) | (d[13] >> 4)) + 1;
                let ts = (((d[13] & 0x0F) as u64) << 32)
                    | ((d[14] as u64) << 24)
                    | ((d[15] as u64) << 16)
                    | ((d[16] as u64) << 8)
                    | (d[17] as u64);
                sample_rate_hz = (sr > 0).then_some(sr);
                channels = Some(ch);
                bit_depth = Some(bps);
                total_samples = ts;
            }
            BLOCK_STREAMINFO => {
                return Err(TagDeckError::AudioRead {
                    path: path.to_path_buf(),
                    message: format!("Invalid FLAC STREAMINFO block length: {len}"),
                });
            }
            BLOCK_VORBIS_COMMENT => {
                let mut buf = vec![0u8; len];
                reader.read_exact(&mut buf)?;
                let (_, parsed) = parse_vorbis_comment_block(&buf, path)?;
                comments = parsed;
            }
            BLOCK_PICTURE => {
                picture_count = picture_count.saturating_add(1);
                reader.seek(SeekFrom::Current(len as i64))?;
            }
            _ => {
                reader.seek(SeekFrom::Current(len as i64))?;
            }
        }
        pos = pos.saturating_add(len as u64);
    }

    let metadata_end = reader.stream_position()?;
    let duration_ms = match sample_rate_hz {
        Some(sr) if sr > 0 && total_samples > 0 => {
            total_samples.saturating_mul(1000) / u64::from(sr)
        }
        _ => 0,
    };
    let bitrate_kbps = if duration_ms > 0 && file_size > metadata_end {
        Some((((file_size - metadata_end) * 8) / duration_ms) as u32)
    } else {
        None
    };

    let meta = vorbis_comments_to_metadata(comments, picture_count);
    let props = AudioProperties {
        duration_ms,
        bitrate_kbps,
        sample_rate_hz,
        bit_depth,
        channels,
        format: AudioFormat::Flac,
    };
    Ok((meta, props))
}

fn vorbis_comments_to_metadata(
    comments: Vec<(String, String)>,
    picture_count: u32,
) -> TrackMetadata {
    let mut meta = TrackMetadata {
        has_artwork: picture_count > 0,
        artwork_count: picture_count,
        ..TrackMetadata::default()
    };

    let mut artists: Vec<String> = Vec::new();
    for (key_raw, val) in comments {
        let key = key_raw.to_ascii_uppercase();
        match key.as_str() {
            "TITLE" => meta.title = Some(val),
            "ARTIST" => artists.push(val),
            "ALBUMARTIST" | "ALBUM ARTIST" => meta.album_artist = Some(val),
            "ALBUM" => meta.album = Some(val),
            "GENRE" => meta.genre = Some(val),
            "DATE" => {
                if meta.year.is_none() {
                    meta.year = parse_year_prefix(&val);
                }
                meta.date = Some(val);
            }
            "YEAR" => {
                if meta.year.is_none() {
                    meta.year = parse_year_prefix(&val);
                }
                if meta.date.is_none() {
                    meta.date = Some(val);
                }
            }
            "TRACKNUMBER" => meta.track_number = parse_slash_pair(&val).0,
            "TRACKTOTAL" | "TOTALTRACKS" => meta.total_tracks = val.trim().parse::<u32>().ok(),
            "DISCNUMBER" => meta.disc_number = parse_slash_pair(&val).0,
            "DISCTOTAL" | "TOTALDISCS" => meta.total_discs = val.trim().parse::<u32>().ok(),
            "COMPOSER" => meta.composer = Some(val),
            "CONDUCTOR" => meta.conductor = Some(val),
            "PERFORMER" => meta.performer = Some(val),
            "ORCHESTRA" => meta.orchestra = Some(val),
            "WORK" => meta.work = Some(val),
            "MOVEMENTNAME" => meta.movement = Some(val),
            "DISCSUBTITLE" => meta.disc_subtitle = Some(val),
            "GROUPING" => meta.grouping = Some(val),
            "LABEL" | "ORGANIZATION" => meta.label = Some(val),
            "CATALOGNUMBER" => meta.catalog_number = Some(val),
            "COMMENT" | "DESCRIPTION" if meta.comment.is_none() => {
                meta.comment = Some(val);
            }
            "COMPILATION" => {
                meta.compilation = parse_compilation_flag(&val);
            }
            _ => {
                meta.extra_tags.entry(key).or_default().push(val);
            }
        }
    }
    meta.artist = join_multi_artist(&artists);

    meta
}

pub fn write_flac_patch_inplace(
    path: &Path,
    patch: &TagPatch,
    options: &TagWriteOptions,
) -> Result<TagWriteOutcome> {
    let mut file = OpenOptions::new().read(true).write(true).open(path)?;
    let (metadata_start, blocks, metadata_end) = read_flac_blocks(&mut file, path)?;

    let mut streaminfo: Option<FlacBlock> = None;
    let mut kept_blocks: Vec<FlacBlock> = Vec::new();
    let mut existing_vendor = String::from("TagDeck");
    let mut existing_comments: Vec<(String, String)> = Vec::new();

    for block in blocks {
        match block.block_type {
            BLOCK_STREAMINFO if streaminfo.is_none() => streaminfo = Some(block),
            BLOCK_PADDING => {
                // Absorbed into available_region and re-emitted cleanly
            }
            BLOCK_VORBIS_COMMENT => {
                let (vendor, comments) = parse_vorbis_comment_block(&block.data, path)?;
                if !vendor.is_empty() {
                    existing_vendor = vendor;
                }
                existing_comments.extend(comments);
            }
            _ => kept_blocks.push(block),
        }
    }

    let streaminfo = streaminfo.ok_or_else(|| TagDeckError::AudioWrite {
        path: path.to_path_buf(),
        message: "FLAC file missing mandatory STREAMINFO block".to_string(),
    })?;

    let updated_comments = apply_patch_to_vorbis_comments(&existing_comments, patch);
    let vorbis_payload = encode_vorbis_comment_block(&existing_vendor, &updated_comments, path)?;

    let mut new_blocks = Vec::with_capacity(kept_blocks.len() + 2);
    new_blocks.push(streaminfo);
    new_blocks.extend(kept_blocks);
    new_blocks.push(FlacBlock {
        block_type: BLOCK_VORBIS_COMMENT,
        data: vorbis_payload,
    });

    write_flac_blocks_with_padding(file, path, metadata_start, metadata_end, new_blocks, options)
}

pub fn read_flac_lyrics(path: &Path) -> Result<Option<String>> {
    let mut file = File::open(path)?;
    let (_, blocks, _) = read_flac_blocks(&mut file, path)?;
    let mut fallback: Option<String> = None;

    for block in blocks {
        if block.block_type != BLOCK_VORBIS_COMMENT {
            continue;
        }
        let (_, comments) = parse_vorbis_comment_block(&block.data, path)?;
        for (k, v) in comments {
            if v.trim().is_empty() {
                continue;
            }
            if k.eq_ignore_ascii_case("LYRICS") {
                return Ok(Some(v));
            }
            if k.eq_ignore_ascii_case("UNSYNCEDLYRICS") && fallback.is_none() {
                fallback = Some(v);
            }
        }
    }
    Ok(fallback)
}

pub fn read_flac_front_cover(path: &Path) -> Result<Option<(String, Vec<u8>)>> {
    let mut file = File::open(path)?;
    let (_, blocks, _) = read_flac_blocks(&mut file, path)?;
    let mut fallback: Option<(String, Vec<u8>)> = None;

    for block in blocks {
        if block.block_type != BLOCK_PICTURE {
            continue;
        }
        if let Ok((pic_type, mime, data)) = parse_flac_picture_block(&block.data, path) {
            if pic_type == 3 {
                return Ok(Some((mime, data)));
            }
            if fallback.is_none() {
                fallback = Some((mime, data));
            }
        }
    }

    Ok(fallback)
}

pub fn write_flac_front_cover(
    path: &Path,
    mime: &str,
    data: &[u8],
    options: &TagWriteOptions,
) -> Result<TagWriteOutcome> {
    let picture_payload = encode_flac_picture_block(mime, data, 3, path)?;
    let mut file = OpenOptions::new().read(true).write(true).open(path)?;
    let (metadata_start, blocks, metadata_end) = read_flac_blocks(&mut file, path)?;

    let mut streaminfo: Option<FlacBlock> = None;
    let mut kept_blocks: Vec<FlacBlock> = Vec::new();

    for block in blocks {
        match block.block_type {
            BLOCK_STREAMINFO if streaminfo.is_none() => streaminfo = Some(block),
            BLOCK_PADDING => {}
            BLOCK_PICTURE => {
                let keep = match parse_flac_picture_block(&block.data, path) {
                    Ok((pic_type, _, _)) => pic_type != 3,
                    Err(_) => false,
                };
                if keep {
                    kept_blocks.push(block);
                }
            }
            _ => kept_blocks.push(block),
        }
    }

    let streaminfo = streaminfo.ok_or_else(|| TagDeckError::AudioWrite {
        path: path.to_path_buf(),
        message: "FLAC file missing mandatory STREAMINFO block".to_string(),
    })?;

    let mut new_blocks = Vec::with_capacity(kept_blocks.len() + 2);
    new_blocks.push(streaminfo);
    new_blocks.extend(kept_blocks);
    new_blocks.push(FlacBlock {
        block_type: BLOCK_PICTURE,
        data: picture_payload,
    });

    write_flac_blocks_with_padding(file, path, metadata_start, metadata_end, new_blocks, options)
}

fn parse_flac_picture_block(data: &[u8], path: &Path) -> Result<(u32, String, Vec<u8>)> {
    let mut pos = 0usize;
    let pic_type = read_be_u32(data, &mut pos, path)?;
    let mime_len = read_be_u32(data, &mut pos, path)? as usize;
    if pos.saturating_add(mime_len) > data.len() {
        return Err(TagDeckError::AudioRead {
            path: path.to_path_buf(),
            message: "Truncated FLAC PICTURE MIME type".to_string(),
        });
    }
    let mime = String::from_utf8_lossy(&data[pos..pos + mime_len]).into_owned();
    pos += mime_len;

    let desc_len = read_be_u32(data, &mut pos, path)? as usize;
    if pos.saturating_add(desc_len).saturating_add(20) > data.len() {
        return Err(TagDeckError::AudioRead {
            path: path.to_path_buf(),
            message: "Truncated FLAC PICTURE description/dimensions".to_string(),
        });
    }
    pos += desc_len;
    // Skip width, height, depth, colors (4 * u32 = 16 bytes)
    pos += 16;

    let img_len = read_be_u32(data, &mut pos, path)? as usize;
    if pos.saturating_add(img_len) > data.len() {
        return Err(TagDeckError::AudioRead {
            path: path.to_path_buf(),
            message: "Truncated FLAC PICTURE payload".to_string(),
        });
    }
    Ok((pic_type, mime, data[pos..pos + img_len].to_vec()))
}

pub fn encode_flac_picture_block(
    mime: &str,
    data: &[u8],
    picture_type: u32,
    path: &Path,
) -> Result<Vec<u8>> {
    let mime_bytes = mime.as_bytes();
    let total_len = 32usize
        .saturating_add(mime_bytes.len())
        .saturating_add(data.len());
    if total_len > MAX_BLOCK_PAYLOAD {
        return Err(TagDeckError::AudioWrite {
            path: path.to_path_buf(),
            message: format!("FLAC PICTURE block exceeds 16MiB limit ({total_len} bytes)"),
        });
    }
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(&picture_type.to_be_bytes());
    out.extend_from_slice(&(mime_bytes.len() as u32).to_be_bytes());
    out.extend_from_slice(mime_bytes);
    out.extend_from_slice(&0u32.to_be_bytes()); // empty description
    out.extend_from_slice(&0u32.to_be_bytes()); // width
    out.extend_from_slice(&0u32.to_be_bytes()); // height
    out.extend_from_slice(&0u32.to_be_bytes()); // color depth
    out.extend_from_slice(&0u32.to_be_bytes()); // indexed colors
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(data);
    Ok(out)
}

fn read_be_u32(data: &[u8], pos: &mut usize, path: &Path) -> Result<u32> {
    if *pos + 4 > data.len() {
        return Err(TagDeckError::AudioRead {
            path: path.to_path_buf(),
            message: "Unexpected EOF in FLAC PICTURE block".to_string(),
        });
    }
    let val = u32::from_be_bytes([
        data[*pos],
        data[*pos + 1],
        data[*pos + 2],
        data[*pos + 3],
    ]);
    *pos += 4;
    Ok(val)
}

fn write_flac_blocks_with_padding(
    mut file: File,
    path: &Path,
    metadata_start: u64,
    metadata_end: u64,
    mut new_blocks: Vec<FlacBlock>,
    options: &TagWriteOptions,
) -> Result<TagWriteOutcome> {

    let new_blocks_len: u64 = new_blocks.iter().map(|b| 4 + b.data.len() as u64).sum();
    let available_region = metadata_end - metadata_start;

    if new_blocks_len == available_region {
        let mut buf = Vec::with_capacity(available_region as usize);
        serialize_blocks(&new_blocks, &mut buf);
        file.seek(SeekFrom::Start(metadata_start))?;
        file.write_all(&buf)?;
        file.sync_data()?;
        return Ok(TagWriteOutcome {
            in_place: true,
            bytes_written: available_region,
            padding_remaining: Some(0),
            audio_offset: Some(metadata_end),
        });
    }

    if new_blocks_len + 4 <= available_region {
        let mut remaining_pad = (available_region - new_blocks_len) as usize;
        let mut padding_blocks = Vec::new();
        let mut total_padding_payload = 0u32;

        // Split into multiple PADDING blocks if remaining > MAX_BLOCK_PAYLOAD + 4
        while remaining_pad >= 4 {
            let max_chunk = MAX_BLOCK_PAYLOAD + 4;
            let chunk_total = if remaining_pad > max_chunk {
                // Leave at least 4 bytes for the next PADDING block header
                if remaining_pad - max_chunk < 4 {
                    remaining_pad - 4
                } else {
                    max_chunk
                }
            } else {
                remaining_pad
            };
            let pad_payload_len = chunk_total - 4;
            total_padding_payload = total_padding_payload.saturating_add(pad_payload_len as u32);
            padding_blocks.push(FlacBlock {
                block_type: BLOCK_PADDING,
                data: vec![0u8; pad_payload_len],
            });
            remaining_pad -= chunk_total;
        }

        if remaining_pad == 0 {
            new_blocks.extend(padding_blocks);
            let mut buf = Vec::with_capacity(available_region as usize);
            serialize_blocks(&new_blocks, &mut buf);
            debug_assert_eq!(buf.len() as u64, available_region);

            file.seek(SeekFrom::Start(metadata_start))?;
            file.write_all(&buf)?;
            file.sync_data()?;
            return Ok(TagWriteOutcome {
                in_place: true,
                bytes_written: available_region,
                padding_remaining: Some(total_padding_payload),
                audio_offset: Some(metadata_end),
            });
        }
    }

    // Overflow fallback: atomic sibling temp file rewrite with fresh preferred_padding
    let pad_bytes = options.preferred_padding.min(MAX_BLOCK_PAYLOAD as u32);
    if pad_bytes > 0 {
        new_blocks.push(FlacBlock {
            block_type: BLOCK_PADDING,
            data: vec![0u8; pad_bytes as usize],
        });
    }

    let mut header_prefix = vec![0u8; metadata_start as usize];
    file.seek(SeekFrom::Start(0))?;
    file.read_exact(&mut header_prefix)?;

    let mut metadata_buf = Vec::new();
    serialize_blocks(&new_blocks, &mut metadata_buf);
    let new_audio_offset = metadata_start + metadata_buf.len() as u64;

    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let tmp_path = parent.join(format!(".tagdeck_flac_tmp_{}", Uuid::new_v4()));

    let write_res: Result<u64> = (|| {
        let mut tmp = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&tmp_path)?;

        tmp.write_all(&header_prefix)?;
        tmp.write_all(&metadata_buf)?;

        file.seek(SeekFrom::Start(metadata_end))?;
        let mut copy_buf = vec![0u8; 256 * 1024];
        let mut audio_copied = 0u64;
        loop {
            let n = file.read(&mut copy_buf)?;
            if n == 0 {
                break;
            }
            tmp.write_all(&copy_buf[..n])?;
            audio_copied += n as u64;
        }
        tmp.sync_all()?;
        Ok(header_prefix.len() as u64 + metadata_buf.len() as u64 + audio_copied)
    })();

    drop(file);

    match write_res {
        Ok(total_written) => {
            if let Err(err) = fs::rename(&tmp_path, path) {
                let _ = fs::remove_file(&tmp_path);
                return Err(err.into());
            }
            Ok(TagWriteOutcome {
                in_place: false,
                bytes_written: total_written,
                padding_remaining: Some(pad_bytes),
                audio_offset: Some(new_audio_offset),
            })
        }
        Err(err) => {
            let _ = fs::remove_file(&tmp_path);
            Err(err)
        }
    }
}

fn read_flac_blocks(file: &mut File, path: &Path) -> Result<(u64, Vec<FlacBlock>, u64)> {
    let file_size = file.metadata()?.len();
    file.seek(SeekFrom::Start(0))?;
    let mut probe = [0u8; 10];
    file.read_exact(&mut probe)?;

    let flac_offset = if &probe[0..3] == b"ID3" {
        let size = syncsafe_u32(&probe[6..10]) as u64;
        let has_footer = (probe[5] & 0x10) != 0;
        10 + size + if has_footer { 10 } else { 0 }
    } else {
        0
    };

    if flac_offset.saturating_add(4) > file_size {
        return Err(TagDeckError::AudioRead {
            path: path.to_path_buf(),
            message: "Truncated FLAC header past end of file".to_string(),
        });
    }

    file.seek(SeekFrom::Start(flac_offset))?;
    let mut magic = [0u8; 4];
    file.read_exact(&mut magic)?;
    if &magic != b"fLaC" {
        return Err(TagDeckError::AudioRead {
            path: path.to_path_buf(),
            message: "Missing fLaC stream marker".to_string(),
        });
    }

    let metadata_start = flac_offset + 4;
    let mut pos = metadata_start;
    let mut blocks = Vec::new();
    let mut is_last = false;

    while !is_last {
        let mut hdr = [0u8; 4];
        file.read_exact(&mut hdr)?;
        pos = pos.saturating_add(4);
        is_last = (hdr[0] & 0x80) != 0;
        let block_type = hdr[0] & 0x7F;
        let len = ((hdr[1] as usize) << 16) | ((hdr[2] as usize) << 8) | (hdr[3] as usize);

        if (len as u64) > file_size.saturating_sub(pos) {
            return Err(TagDeckError::AudioRead {
                path: path.to_path_buf(),
                message: format!("FLAC metadata block length ({len}) exceeds remaining file size"),
            });
        }

        let mut data = vec![0u8; len];
        file.read_exact(&mut data)?;
        pos = pos.saturating_add(len as u64);
        blocks.push(FlacBlock { block_type, data });
    }

    let metadata_end = file.stream_position()?;
    Ok((metadata_start, blocks, metadata_end))
}

fn syncsafe_u32(bytes: &[u8]) -> u32 {
    ((bytes[0] as u32 & 0x7F) << 21)
        | ((bytes[1] as u32 & 0x7F) << 14)
        | ((bytes[2] as u32 & 0x7F) << 7)
        | (bytes[3] as u32 & 0x7F)
}

fn parse_vorbis_comment_block(
    data: &[u8],
    path: &Path,
) -> Result<(String, Vec<(String, String)>)> {
    if data.len() < 8 {
        return Err(TagDeckError::AudioRead {
            path: path.to_path_buf(),
            message: "Truncated VORBIS_COMMENT block".to_string(),
        });
    }

    let mut pos = 0usize;
    let vendor_len = read_le_u32(data, &mut pos, path)? as usize;
    if pos + vendor_len + 4 > data.len() {
        return Err(TagDeckError::AudioRead {
            path: path.to_path_buf(),
            message: "Invalid VORBIS_COMMENT vendor length".to_string(),
        });
    }
    let vendor = String::from_utf8_lossy(&data[pos..pos + vendor_len]).into_owned();
    pos += vendor_len;

    let count = read_le_u32(data, &mut pos, path)? as usize;
    if count > (data.len() - pos) / 4 {
        return Err(TagDeckError::AudioRead {
            path: path.to_path_buf(),
            message: format!("Invalid VORBIS_COMMENT count ({count}) exceeds block payload"),
        });
    }
    let mut comments = Vec::with_capacity(count.min(4096));

    for _ in 0..count {
        let len = read_le_u32(data, &mut pos, path)? as usize;
        if pos + len > data.len() {
            return Err(TagDeckError::AudioRead {
                path: path.to_path_buf(),
                message: "Truncated Vorbis comment entry".to_string(),
            });
        }
        let raw = String::from_utf8_lossy(&data[pos..pos + len]);
        pos += len;
        if let Some((k, v)) = raw.split_once('=') {
            comments.push((k.to_string(), v.to_string()));
        }
    }

    Ok((vendor, comments))
}

fn read_le_u32(data: &[u8], pos: &mut usize, path: &Path) -> Result<u32> {
    if *pos + 4 > data.len() {
        return Err(TagDeckError::AudioRead {
            path: path.to_path_buf(),
            message: "Unexpected EOF in VORBIS_COMMENT".to_string(),
        });
    }
    let val = u32::from_le_bytes([
        data[*pos],
        data[*pos + 1],
        data[*pos + 2],
        data[*pos + 3],
    ]);
    *pos += 4;
    Ok(val)
}

fn encode_vorbis_comment_block(
    vendor: &str,
    comments: &[(String, String)],
    path: &Path,
) -> Result<Vec<u8>> {
    let vendor_bytes = vendor.as_bytes();
    let mut out = Vec::with_capacity(8 + vendor_bytes.len() + comments.len() * 24);
    out.extend_from_slice(&(vendor_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(vendor_bytes);
    out.extend_from_slice(&(comments.len() as u32).to_le_bytes());

    for (k, v) in comments {
        let entry_len = k.len() + 1 + v.len();
        out.extend_from_slice(&(entry_len as u32).to_le_bytes());
        out.extend_from_slice(k.as_bytes());
        out.push(b'=');
        out.extend_from_slice(v.as_bytes());
    }

    if out.len() > MAX_BLOCK_PAYLOAD {
        return Err(TagDeckError::AudioWrite {
            path: path.to_path_buf(),
            message: format!("VORBIS_COMMENT block exceeds 16MiB FLAC limit ({} bytes)", out.len()),
        });
    }

    Ok(out)
}

fn serialize_blocks(blocks: &[FlacBlock], out: &mut Vec<u8>) {
    for (idx, block) in blocks.iter().enumerate() {
        let is_last = idx + 1 == blocks.len();
        let len = block.data.len();
        let first_byte = (block.block_type & 0x7F) | if is_last { 0x80 } else { 0x00 };
        out.push(first_byte);
        out.push(((len >> 16) & 0xFF) as u8);
        out.push(((len >> 8) & 0xFF) as u8);
        out.push((len & 0xFF) as u8);
        out.extend_from_slice(&block.data);
    }
}

fn apply_patch_to_vorbis_comments(
    existing: &[(String, String)],
    patch: &TagPatch,
) -> Vec<(String, String)> {
    let mut comments = existing.to_vec();

    apply_str_field(&mut comments, &["TITLE"], &patch.title);
    apply_multi_artist_field(&mut comments, &patch.artist);
    apply_str_field(&mut comments, &["ALBUMARTIST", "ALBUM ARTIST"], &patch.album_artist);
    apply_str_field(&mut comments, &["ALBUM"], &patch.album);
    apply_str_field(&mut comments, &["GENRE"], &patch.genre);

    // Date & Year handling
    match (&patch.date, &patch.year) {
        (FieldPatch::Set(d), FieldPatch::Keep) => {
            set_vorbis_key(&mut comments, &["DATE"], d);
        }
        (FieldPatch::Keep, FieldPatch::Set(y)) => {
            let y_str = y.to_string();
            let has_date = comments.iter().any(|(k, _)| k.eq_ignore_ascii_case("DATE"));
            if !has_date {
                set_vorbis_key(&mut comments, &["DATE"], &y_str);
            }
            remove_vorbis_keys(&mut comments, &["YEAR"]);
        }
        (FieldPatch::Set(d), FieldPatch::Set(_)) => {
            set_vorbis_key(&mut comments, &["DATE"], d);
            remove_vorbis_keys(&mut comments, &["YEAR"]);
        }
        (FieldPatch::Clear, FieldPatch::Keep) => {
            remove_vorbis_keys(&mut comments, &["DATE", "YEAR"]);
        }
        (FieldPatch::Keep, FieldPatch::Clear) => {
            remove_vorbis_keys(&mut comments, &["YEAR", "DATE"]);
        }
        (FieldPatch::Clear, FieldPatch::Clear) => {
            remove_vorbis_keys(&mut comments, &["DATE", "YEAR"]);
        }
        (FieldPatch::Clear, FieldPatch::Set(y)) => {
            set_vorbis_key(&mut comments, &["DATE"], &y.to_string());
            remove_vorbis_keys(&mut comments, &["YEAR"]);
        }
        (FieldPatch::Set(d), FieldPatch::Clear) => {
            set_vorbis_key(&mut comments, &["DATE"], d);
            remove_vorbis_keys(&mut comments, &["YEAR"]);
        }
        (FieldPatch::Keep, FieldPatch::Keep) => {}
    }

    apply_u32_field(&mut comments, &["TRACKNUMBER"], &patch.track_number);
    apply_u32_field(&mut comments, &["TRACKTOTAL", "TOTALTRACKS"], &patch.total_tracks);
    apply_u32_field(&mut comments, &["DISCNUMBER"], &patch.disc_number);
    apply_u32_field(&mut comments, &["DISCTOTAL", "TOTALDISCS"], &patch.total_discs);

    apply_str_field(&mut comments, &["COMPOSER"], &patch.composer);
    apply_str_field(&mut comments, &["CONDUCTOR"], &patch.conductor);
    apply_str_field(&mut comments, &["PERFORMER"], &patch.performer);
    apply_str_field(&mut comments, &["ORCHESTRA"], &patch.orchestra);
    apply_str_field(&mut comments, &["WORK"], &patch.work);
    apply_str_field(&mut comments, &["MOVEMENTNAME"], &patch.movement);
    apply_str_field(&mut comments, &["DISCSUBTITLE"], &patch.disc_subtitle);
    apply_str_field(&mut comments, &["GROUPING"], &patch.grouping);
    apply_str_field(&mut comments, &["LABEL", "ORGANIZATION"], &patch.label);
    apply_str_field(&mut comments, &["CATALOGNUMBER"], &patch.catalog_number);
    apply_str_field(&mut comments, &["COMMENT", "DESCRIPTION"], &patch.comment);
    match &patch.lyrics {
        FieldPatch::Keep => {}
        FieldPatch::Set(val) => {
            remove_vorbis_keys(&mut comments, &["LYRICS", "UNSYNCEDLYRICS"]);
            comments.push(("LYRICS".to_string(), val.clone()));
        }
        FieldPatch::Clear => {
            remove_vorbis_keys(&mut comments, &["LYRICS", "UNSYNCEDLYRICS"]);
        }
    }
    match patch.compilation {
        FieldPatch::Keep => {}
        FieldPatch::Set(true) => {
            comments.retain(|(k, _)| !k.eq_ignore_ascii_case("COMPILATION"));
            comments.push(("COMPILATION".to_string(), "1".to_string()));
        }
        FieldPatch::Set(false) | FieldPatch::Clear => {
            comments.retain(|(k, _)| !k.eq_ignore_ascii_case("COMPILATION"));
        }
    }

    for rem in &patch.extra_remove {
        let upper = rem.to_ascii_uppercase();
        comments.retain(|(k, _)| k.to_ascii_uppercase() != upper);
    }

    // Deterministic order for newly set extra keys
    let ordered_extra: BTreeMap<String, Vec<String>> = patch
        .extra_set
        .iter()
        .map(|(k, v)| (k.to_ascii_uppercase(), v.clone()))
        .collect();

    for (key, vals) in ordered_extra {
        comments.retain(|(k, _)| k.to_ascii_uppercase() != key);
        for val in vals {
            comments.push((key.clone(), val));
        }
    }

    comments
}

fn apply_multi_artist_field(comments: &mut Vec<(String, String)>, field: &FieldPatch<String>) {
    match field {
        FieldPatch::Keep => {}
        FieldPatch::Set(val) => {
            remove_vorbis_keys(comments, &["ARTIST"]);
            for artist in split_multi_artist(val) {
                comments.push(("ARTIST".to_string(), artist));
            }
        }
        FieldPatch::Clear => remove_vorbis_keys(comments, &["ARTIST"]),
    }
}

fn apply_str_field(
    comments: &mut Vec<(String, String)>,
    aliases: &[&str],
    field: &FieldPatch<String>,
) {
    match field {
        FieldPatch::Keep => {}
        FieldPatch::Set(val) => set_vorbis_key(comments, aliases, val),
        FieldPatch::Clear => remove_vorbis_keys(comments, aliases),
    }
}

fn apply_u32_field(
    comments: &mut Vec<(String, String)>,
    aliases: &[&str],
    field: &FieldPatch<u32>,
) {
    match field {
        FieldPatch::Keep => {}
        FieldPatch::Set(val) => set_vorbis_key(comments, aliases, &val.to_string()),
        FieldPatch::Clear => remove_vorbis_keys(comments, aliases),
    }
}

fn set_vorbis_key(comments: &mut Vec<(String, String)>, aliases: &[&str], val: &str) {
    remove_vorbis_keys(comments, aliases);
    comments.push((aliases[0].to_string(), val.to_string()));
}

fn remove_vorbis_keys(comments: &mut Vec<(String, String)>, aliases: &[&str]) {
    comments.retain(|(k, _)| !aliases.iter().any(|a| k.eq_ignore_ascii_case(a)));
}
