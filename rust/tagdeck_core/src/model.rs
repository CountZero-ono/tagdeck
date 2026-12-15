use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioFormat {
    Flac,
    Mp3,
    Mp4,
    Alac,
    Opus,
    OggVorbis,
    Wav,
    Aiff,
    Unknown(String),
}

impl AudioFormat {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Flac => "FLAC",
            Self::Mp3 => "MP3",
            Self::Mp4 => "MP4",
            Self::Alac => "ALAC",
            Self::Opus => "Opus",
            Self::OggVorbis => "Ogg Vorbis",
            Self::Wav => "WAV",
            Self::Aiff => "AIFF",
            Self::Unknown(s) => s.as_str(),
        }
    }

    pub fn from_db_str(s: &str) -> Self {
        match s {
            "FLAC" => Self::Flac,
            "MP3" => Self::Mp3,
            "MP4" => Self::Mp4,
            "ALAC" => Self::Alac,
            "Opus" => Self::Opus,
            "Ogg Vorbis" => Self::OggVorbis,
            "WAV" => Self::Wav,
            "AIFF" => Self::Aiff,
            other => Self::Unknown(other.to_string()),
        }
    }
}

impl Default for AudioFormat {
    fn default() -> Self {
        Self::Unknown("Unknown".to_string())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackMetadata {
    // Core tags
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album_artist: Option<String>,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub year: Option<i32>,
    pub date: Option<String>,
    pub track_number: Option<u32>,
    pub total_tracks: Option<u32>,
    pub disc_number: Option<u32>,
    pub total_discs: Option<u32>,

    // Classical & box set tags
    pub composer: Option<String>,
    pub conductor: Option<String>,
    pub performer: Option<String>,
    pub orchestra: Option<String>,
    pub work: Option<String>,
    pub movement: Option<String>,
    pub disc_subtitle: Option<String>,
    pub grouping: Option<String>,
    pub label: Option<String>,
    pub catalog_number: Option<String>,
    pub comment: Option<String>,
    #[serde(default)]
    pub compilation: bool,

    // Lossless custom / ReplayGain / MusicBrainz tags
    pub extra_tags: BTreeMap<String, Vec<String>>,

    // Artwork summary
    pub has_artwork: bool,
    pub artwork_count: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioProperties {
    pub duration_ms: u64,
    pub bitrate_kbps: Option<u32>,
    pub sample_rate_hz: Option<u32>,
    pub bit_depth: Option<u8>,
    pub channels: Option<u8>,
    pub format: AudioFormat,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackRecord {
    pub id: i64,
    pub rel_path: String,
    pub file_size: u64,
    pub mtime_secs: i64,
    pub mtime_nanos: u32,
    pub in_staging: bool,
    pub metadata: TrackMetadata,
    pub properties: AudioProperties,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FieldPatch<T> {
    #[default]
    Keep,
    Set(T),
    Clear,
}

impl<T: Clone> FieldPatch<T> {
    pub fn apply(&self, current: &Option<T>) -> Option<T> {
        match self {
            Self::Keep => current.clone(),
            Self::Set(val) => Some(val.clone()),
            Self::Clear => None,
        }
    }

    pub fn from_option(opt: &Option<T>) -> Self {
        match opt {
            Some(v) => Self::Set(v.clone()),
            None => Self::Clear,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TagPatch {
    pub title: FieldPatch<String>,
    pub artist: FieldPatch<String>,
    pub album_artist: FieldPatch<String>,
    pub album: FieldPatch<String>,
    pub genre: FieldPatch<String>,
    pub year: FieldPatch<i32>,
    pub date: FieldPatch<String>,
    pub track_number: FieldPatch<u32>,
    pub total_tracks: FieldPatch<u32>,
    pub disc_number: FieldPatch<u32>,
    pub total_discs: FieldPatch<u32>,
    pub composer: FieldPatch<String>,
    pub conductor: FieldPatch<String>,
    pub performer: FieldPatch<String>,
    pub orchestra: FieldPatch<String>,
    pub work: FieldPatch<String>,
    pub movement: FieldPatch<String>,
    pub disc_subtitle: FieldPatch<String>,
    pub grouping: FieldPatch<String>,
    pub label: FieldPatch<String>,
    pub catalog_number: FieldPatch<String>,
    pub comment: FieldPatch<String>,
    #[serde(default)]
    pub compilation: FieldPatch<bool>,
    #[serde(default)]
    pub lyrics: FieldPatch<String>,
    pub extra_set: BTreeMap<String, Vec<String>>,
    pub extra_remove: Vec<String>,
}

impl TagPatch {
    pub fn apply_to(&self, meta: &TrackMetadata) -> TrackMetadata {
        let mut out = meta.clone();
        out.title = self.title.apply(&meta.title);
        out.artist = self.artist.apply(&meta.artist);
        out.album_artist = self.album_artist.apply(&meta.album_artist);
        out.album = self.album.apply(&meta.album);
        out.genre = self.genre.apply(&meta.genre);
        out.year = self.year.apply(&meta.year);
        out.date = self.date.apply(&meta.date);

        if matches!(self.date, FieldPatch::Set(_)) && matches!(self.year, FieldPatch::Keep) {
            if let Some(ref d) = out.date {
                if let Some(parsed) = parse_year_prefix(d) {
                    out.year = Some(parsed);
                }
            }
        } else if matches!(self.year, FieldPatch::Set(_))
            && matches!(self.date, FieldPatch::Keep)
            && out.date.is_none()
        {
            if let Some(y) = out.year {
                out.date = Some(y.to_string());
            }
        }

        out.track_number = self.track_number.apply(&meta.track_number);
        out.total_tracks = self.total_tracks.apply(&meta.total_tracks);
        out.disc_number = self.disc_number.apply(&meta.disc_number);
        out.total_discs = self.total_discs.apply(&meta.total_discs);
        out.composer = self.composer.apply(&meta.composer);
        out.conductor = self.conductor.apply(&meta.conductor);
        out.performer = self.performer.apply(&meta.performer);
        out.orchestra = self.orchestra.apply(&meta.orchestra);
        out.work = self.work.apply(&meta.work);
        out.movement = self.movement.apply(&meta.movement);
        out.disc_subtitle = self.disc_subtitle.apply(&meta.disc_subtitle);
        out.grouping = self.grouping.apply(&meta.grouping);
        out.label = self.label.apply(&meta.label);
        out.catalog_number = self.catalog_number.apply(&meta.catalog_number);
        out.comment = self.comment.apply(&meta.comment);
        out.compilation = match self.compilation {
            FieldPatch::Keep => meta.compilation,
            FieldPatch::Set(v) => v,
            FieldPatch::Clear => false,
        };

        for key in &self.extra_remove {
            let norm = key.to_ascii_uppercase();
            out.extra_tags.retain(|k, _| k.to_ascii_uppercase() != norm);
        }
        for (k, vals) in &self.extra_set {
            let norm = k.to_ascii_uppercase();
            out.extra_tags.retain(|existing, _| existing.to_ascii_uppercase() != norm);
            if !vals.is_empty() {
                out.extra_tags.insert(norm, vals.clone());
            }
        }

        out
    }

    /// Creates a patch that restores every canonical field and `extra_tags`
    /// to match `target` exactly (used for exact rollback restoration).
    pub fn from_full_metadata(target: &TrackMetadata, current: Option<&TrackMetadata>) -> Self {
        let mut extra_remove = Vec::new();
        if let Some(curr) = current {
            for k in curr.extra_tags.keys() {
                let norm = k.to_ascii_uppercase();
                if !target
                    .extra_tags
                    .keys()
                    .any(|tk| tk.to_ascii_uppercase() == norm)
                {
                    extra_remove.push(norm);
                }
            }
        }
        let mut extra_set = BTreeMap::new();
        for (k, v) in &target.extra_tags {
            extra_set.insert(k.to_ascii_uppercase(), v.clone());
        }

        Self {
            title: FieldPatch::from_option(&target.title),
            artist: FieldPatch::from_option(&target.artist),
            album_artist: FieldPatch::from_option(&target.album_artist),
            album: FieldPatch::from_option(&target.album),
            genre: FieldPatch::from_option(&target.genre),
            year: FieldPatch::from_option(&target.year),
            date: FieldPatch::from_option(&target.date),
            track_number: FieldPatch::from_option(&target.track_number),
            total_tracks: FieldPatch::from_option(&target.total_tracks),
            disc_number: FieldPatch::from_option(&target.disc_number),
            total_discs: FieldPatch::from_option(&target.total_discs),
            composer: FieldPatch::from_option(&target.composer),
            conductor: FieldPatch::from_option(&target.conductor),
            performer: FieldPatch::from_option(&target.performer),
            orchestra: FieldPatch::from_option(&target.orchestra),
            work: FieldPatch::from_option(&target.work),
            movement: FieldPatch::from_option(&target.movement),
            disc_subtitle: FieldPatch::from_option(&target.disc_subtitle),
            grouping: FieldPatch::from_option(&target.grouping),
            label: FieldPatch::from_option(&target.label),
            catalog_number: FieldPatch::from_option(&target.catalog_number),
            comment: FieldPatch::from_option(&target.comment),
            compilation: FieldPatch::Set(target.compilation),
            lyrics: FieldPatch::Keep,
            extra_set,
            extra_remove,
        }
    }
}

pub(crate) fn parse_year_prefix(raw: &str) -> Option<i32> {
    let digits: String = raw.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.len() >= 4 {
        digits[..4].parse::<i32>().ok()
    } else {
        None
    }
}

/// Sentinel bucket key used in `Artist` and `AlbumArtist` Column Browser panes
/// to group `compilation == true` tracks at the top without colliding with any
/// real artist literally named `"Compilations"`.
pub const COMPILATIONS_BUCKET_SENTINEL: &str = "\x01COMPILATIONS";

pub fn parse_compilation_flag(raw: &str) -> bool {
    let trimmed = raw.trim();
    trimmed == "1"
        || trimmed.eq_ignore_ascii_case("true")
        || trimmed.eq_ignore_ascii_case("yes")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BrowserDimension {
    Genre,
    Artist,
    AlbumArtist,
    Composer,
    Conductor,
    Performer,
    Orchestra,
    Work,
    Album,
    DiscSubtitle,
    Grouping,
    Year,
    Format,
    AudioSpec,
    Label,
    CatalogNumber,
    TopFolder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HygieneIssueKind {
    LeadingTrailingWhitespace,
    DoubleSpaces,
    DuplicateArtistVariants,
    SameAlbumDuplicates,
    CrossAlbumDuplicates,
    MissingTitle,
    MissingArtist,
    MissingGenre,
    MissingTrackNumber,
    MissingYear,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HygieneSummary {
    pub leading_trailing_whitespace: u64,
    pub double_spaces: u64,
    pub duplicate_artist_variants: u64,
    pub same_album_duplicates: u64,
    pub cross_album_duplicates: u64,
    pub missing_title: u64,
    pub missing_artist: u64,
    pub missing_genre: u64,
    pub missing_track_number: u64,
    pub missing_year: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserFilter {
    pub dimension: BrowserDimension,
    pub values: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserBucket {
    pub value: String,
    pub track_count: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TrackSortField {
    #[default]
    RelPath,
    Title,
    Artist,
    AlbumArtist,
    Album,
    Composer,
    Conductor,
    Genre,
    Year,
    TrackNumber,
    DiscNumber,
    DurationMs,
    Format,
    DateAdded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SortDirection {
    #[default]
    Asc,
    Desc,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackQuery {
    pub filters: Vec<BrowserFilter>,
    pub search_fts: Option<String>,
    pub playlist_id: Option<i64>,
    #[serde(default)]
    pub playlist_ids: Vec<i64>,
    pub include_staging: bool,
    pub staging_only: bool,
    pub duplicates_only: bool,
    pub hygiene_filter: Option<HygieneIssueKind>,
    pub sort_by: TrackSortField,
    pub sort_dir: SortDirection,
    pub limit: u32,
    pub offset: u32,
}

impl Default for TrackQuery {
    fn default() -> Self {
        Self {
            filters: Vec::new(),
            search_fts: None,
            playlist_id: None,
            playlist_ids: Vec::new(),
            include_staging: true,
            staging_only: false,
            duplicates_only: false,
            hygiene_filter: None,
            sort_by: TrackSortField::RelPath,
            sort_dir: SortDirection::Asc,
            limit: 1000,
            offset: 0,
        }
    }
}
