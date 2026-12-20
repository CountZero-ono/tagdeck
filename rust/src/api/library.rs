use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use tagdeck_core::{
    append_auto_organize_moves,
    cloud::{
        acoustid::{detect_fpcalc as core_detect_fpcalc, identify_track_acoustid},
        artwork::{
            apply_cover_art, download_cover_art,
            fetch_cover_art_candidates as core_fetch_cover_art_candidates,
            read_track_cover_art as core_read_track_cover_art,
        },
        discogs,
        lyrics::{
            fetch_lyrics_for_tracks as core_fetch_lyrics_for_tracks,
            write_lrc_sidecar as core_write_lrc_sidecar, LyricsMatchStatus,
        },
        musicbrainz,
    },
    commit_plan, detect_ffmpeg as core_detect_ffmpeg,
    empty_duplicates_quarantine as core_empty_duplicates_quarantine, export_tracks_to_m3u8,
    export_tracks_to_volumio_playlist,
    ingest_paths_to_staging_with_options as core_ingest_paths_to_staging_with_options,
    inspect_ingest_candidates as core_inspect_ingest_candidates,
    list_journal_batches as core_list_journal_batches, lms_ping as core_lms_ping,
    lms_trigger_rescan as core_lms_trigger_rescan,
    permanently_delete_staged_or_quarantined_tracks as core_permanently_delete_tracks,
    plan_auto_file_batch, plan_box_set_batch,
    plan_clean_whitespace_batch, plan_per_track_tag_batch, plan_quarantine_duplicates_batch,
    plan_restore_duplicates_batch, plan_tag_batch, rollback_batch,
    scan_library,
    scan_watch_folder_to_staging_with_options as core_scan_watch_folder_with_options,
    volumio_ping as core_volumio_ping, volumio_trigger_rescan as core_volumio_trigger_rescan,
    BatchOperation, BatchPlan, BoxSetBatchSpec, BoxSetDiscSpec, BrowserDimension, BrowserFilter,
    CloudConfig, CloudProvider, CloudReleaseDetail, CloudReleaseSummary, CloudSearchQuery,
    CloudTrackCandidate, CoverArtApplyReport, CoverArtCandidate, CoverArtMode, FfmpegStatus,
    FieldPatch, FpcalcStatus, HygieneIssueKind, HygieneSummary, IngestOptions, LibraryConfig,
    LibraryDb, LmsConfig, LmsRescanMode, LmsServerStatus, M3u8ExportReport, SanitizeOptions,
    ScanOptions, ScanProgress, SortDirection, TagPatch, TagWriteOptions, TrackCoverArt,
    TrackMetadata, TrackQuery, TrackRecord, TrackSortField, VolumioConfig,
    VolumioPlaylistExportReport, VolumioRescanMode, VolumioSystemInfo,
};

const MAX_CACHED_PLANS: usize = 16;

struct AppSession {
    config: LibraryConfig,
    db: LibraryDb,
    db_path: String,
    pending_plans: HashMap<String, BatchPlan>,
    plan_order: VecDeque<String>,
}

static SESSION: OnceLock<Mutex<Option<AppSession>>> = OnceLock::new();
static SCAN_PROGRESS: OnceLock<Mutex<ScanProgressDto>> = OnceLock::new();
static KEEP_LIBRARY_ORGANIZED: AtomicBool = AtomicBool::new(false);

pub fn set_keep_library_organized(enabled: bool) {
    KEEP_LIBRARY_ORGANIZED.store(enabled, Ordering::Relaxed);
}

#[derive(Debug, Clone, Default)]
pub struct ScanProgressDto {
    pub active: bool,
    pub phase: String,
    pub discovered: u64,
    pub total_to_read: u64,
    pub processed: u64,
    pub unchanged: u64,
    pub added: u64,
    pub updated: u64,
    pub elapsed_ms: u64,
}

fn scan_progress_mutex() -> &'static Mutex<ScanProgressDto> {
    SCAN_PROGRESS.get_or_init(|| Mutex::new(ScanProgressDto::default()))
}

fn session_mutex() -> &'static Mutex<Option<AppSession>> {
    SESSION.get_or_init(|| Mutex::new(None))
}

fn with_session<F, R>(f: F) -> Result<R, String>
where
    F: FnOnce(&mut AppSession) -> Result<R, String>,
{
    let mut guard = session_mutex()
        .lock()
        .map_err(|_| "Library session lock poisoned".to_string())?;
    let session = guard
        .as_mut()
        .ok_or_else(|| "No library opened yet. Call open_library first.".to_string())?;
    f(session)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserDimensionDto {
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

impl From<BrowserDimensionDto> for BrowserDimension {
    fn from(value: BrowserDimensionDto) -> Self {
        match value {
            BrowserDimensionDto::Genre => Self::Genre,
            BrowserDimensionDto::Artist => Self::Artist,
            BrowserDimensionDto::AlbumArtist => Self::AlbumArtist,
            BrowserDimensionDto::Composer => Self::Composer,
            BrowserDimensionDto::Conductor => Self::Conductor,
            BrowserDimensionDto::Performer => Self::Performer,
            BrowserDimensionDto::Orchestra => Self::Orchestra,
            BrowserDimensionDto::Work => Self::Work,
            BrowserDimensionDto::Album => Self::Album,
            BrowserDimensionDto::DiscSubtitle => Self::DiscSubtitle,
            BrowserDimensionDto::Grouping => Self::Grouping,
            BrowserDimensionDto::Year => Self::Year,
            BrowserDimensionDto::Format => Self::Format,
            BrowserDimensionDto::AudioSpec => Self::AudioSpec,
            BrowserDimensionDto::Label => Self::Label,
            BrowserDimensionDto::CatalogNumber => Self::CatalogNumber,
            BrowserDimensionDto::TopFolder => Self::TopFolder,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HygieneIssueKindDto {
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

impl From<HygieneIssueKindDto> for HygieneIssueKind {
    fn from(value: HygieneIssueKindDto) -> Self {
        match value {
            HygieneIssueKindDto::LeadingTrailingWhitespace => Self::LeadingTrailingWhitespace,
            HygieneIssueKindDto::DoubleSpaces => Self::DoubleSpaces,
            HygieneIssueKindDto::DuplicateArtistVariants => Self::DuplicateArtistVariants,
            HygieneIssueKindDto::SameAlbumDuplicates => Self::SameAlbumDuplicates,
            HygieneIssueKindDto::CrossAlbumDuplicates => Self::CrossAlbumDuplicates,
            HygieneIssueKindDto::MissingTitle => Self::MissingTitle,
            HygieneIssueKindDto::MissingArtist => Self::MissingArtist,
            HygieneIssueKindDto::MissingGenre => Self::MissingGenre,
            HygieneIssueKindDto::MissingTrackNumber => Self::MissingTrackNumber,
            HygieneIssueKindDto::MissingYear => Self::MissingYear,
        }
    }
}

#[derive(Debug, Clone)]
pub struct HygieneSummaryDto {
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

impl From<HygieneSummary> for HygieneSummaryDto {
    fn from(s: HygieneSummary) -> Self {
        Self {
            leading_trailing_whitespace: s.leading_trailing_whitespace,
            double_spaces: s.double_spaces,
            duplicate_artist_variants: s.duplicate_artist_variants,
            same_album_duplicates: s.same_album_duplicates,
            cross_album_duplicates: s.cross_album_duplicates,
            missing_title: s.missing_title,
            missing_artist: s.missing_artist,
            missing_genre: s.missing_genre,
            missing_track_number: s.missing_track_number,
            missing_year: s.missing_year,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackSortFieldDto {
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

impl From<TrackSortFieldDto> for TrackSortField {
    fn from(value: TrackSortFieldDto) -> Self {
        match value {
            TrackSortFieldDto::RelPath => Self::RelPath,
            TrackSortFieldDto::Title => Self::Title,
            TrackSortFieldDto::Artist => Self::Artist,
            TrackSortFieldDto::AlbumArtist => Self::AlbumArtist,
            TrackSortFieldDto::Album => Self::Album,
            TrackSortFieldDto::Composer => Self::Composer,
            TrackSortFieldDto::Conductor => Self::Conductor,
            TrackSortFieldDto::Genre => Self::Genre,
            TrackSortFieldDto::Year => Self::Year,
            TrackSortFieldDto::TrackNumber => Self::TrackNumber,
            TrackSortFieldDto::DiscNumber => Self::DiscNumber,
            TrackSortFieldDto::DurationMs => Self::DurationMs,
            TrackSortFieldDto::Format => Self::Format,
            TrackSortFieldDto::DateAdded => Self::DateAdded,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortDirectionDto {
    Asc,
    Desc,
}

impl From<SortDirectionDto> for SortDirection {
    fn from(value: SortDirectionDto) -> Self {
        match value {
            SortDirectionDto::Asc => Self::Asc,
            SortDirectionDto::Desc => Self::Desc,
        }
    }
}

#[derive(Debug, Clone)]
pub struct BrowserFilterDto {
    pub dimension: BrowserDimensionDto,
    pub values: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct BrowserBucketDto {
    pub value: String,
    pub track_count: u64,
}

#[derive(Debug, Clone)]
pub struct TrackRowDto {
    pub id: i64,
    pub rel_path: String,
    pub in_staging: bool,
    pub format: String,
    pub duration_ms: u64,
    pub bitrate_kbps: Option<u32>,
    pub sample_rate_hz: Option<u32>,
    pub bit_depth: Option<u8>,
    pub channels: Option<u8>,
    pub file_size: u64,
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
    pub compilation: bool,
    pub has_artwork: bool,
    pub artwork_count: u32,
}

impl From<TrackRecord> for TrackRowDto {
    fn from(r: TrackRecord) -> Self {
        Self {
            id: r.id,
            rel_path: r.rel_path,
            in_staging: r.in_staging,
            format: r.properties.format.as_str().to_string(),
            duration_ms: r.properties.duration_ms,
            bitrate_kbps: r.properties.bitrate_kbps,
            sample_rate_hz: r.properties.sample_rate_hz,
            bit_depth: r.properties.bit_depth,
            channels: r.properties.channels,
            file_size: r.file_size,
            title: r.metadata.title,
            artist: r.metadata.artist,
            album_artist: r.metadata.album_artist,
            album: r.metadata.album,
            genre: r.metadata.genre,
            year: r.metadata.year,
            date: r.metadata.date,
            track_number: r.metadata.track_number,
            total_tracks: r.metadata.total_tracks,
            disc_number: r.metadata.disc_number,
            total_discs: r.metadata.total_discs,
            composer: r.metadata.composer,
            conductor: r.metadata.conductor,
            performer: r.metadata.performer,
            orchestra: r.metadata.orchestra,
            work: r.metadata.work,
            movement: r.metadata.movement,
            disc_subtitle: r.metadata.disc_subtitle,
            grouping: r.metadata.grouping,
            label: r.metadata.label,
            catalog_number: r.metadata.catalog_number,
            comment: r.metadata.comment,
            compilation: r.metadata.compilation,
            has_artwork: r.metadata.has_artwork,
            artwork_count: r.metadata.artwork_count,
        }
    }
}

#[derive(Debug, Clone)]
pub struct TrackQueryDto {
    pub filters: Vec<BrowserFilterDto>,
    pub search_fts: Option<String>,
    pub playlist_id: Option<i64>,
    pub playlist_ids: Option<Vec<i64>>,
    pub include_staging: bool,
    pub staging_only: bool,
    pub duplicates_only: Option<bool>,
    pub hygiene_filter: Option<HygieneIssueKindDto>,
    pub sort_by: TrackSortFieldDto,
    pub sort_dir: SortDirectionDto,
    pub limit: u32,
    pub offset: u32,
}

impl From<TrackQueryDto> for TrackQuery {
    fn from(q: TrackQueryDto) -> Self {
        Self {
            filters: q
                .filters
                .into_iter()
                .map(|f| BrowserFilter {
                    dimension: f.dimension.into(),
                    values: f.values,
                })
                .collect(),
            search_fts: q.search_fts,
            playlist_id: q.playlist_id,
            playlist_ids: q.playlist_ids.unwrap_or_default(),
            include_staging: q.include_staging,
            staging_only: q.staging_only,
            duplicates_only: q.duplicates_only.unwrap_or(false),
            hygiene_filter: q.hygiene_filter.map(Into::into),
            sort_by: q.sort_by.into(),
            sort_dir: q.sort_dir.into(),
            limit: q.limit,
            offset: q.offset,
        }
    }
}

#[derive(Debug, Clone)]
pub struct TrackPageDto {
    pub total_count: u64,
    pub tracks: Vec<TrackRowDto>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchKindDto {
    Keep,
    Set,
    Clear,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StringPatchDto {
    pub kind: PatchKindDto,
    pub value: Option<String>,
}

impl TryFrom<StringPatchDto> for FieldPatch<String> {
    type Error = String;

    fn try_from(p: StringPatchDto) -> Result<Self, String> {
        match p.kind {
            PatchKindDto::Keep => Ok(Self::Keep),
            PatchKindDto::Set => p
                .value
                .map(Self::Set)
                .ok_or_else(|| "Set string patch requires a non-null value".to_string()),
            PatchKindDto::Clear => Ok(Self::Clear),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntPatchDto {
    pub kind: PatchKindDto,
    pub value: Option<i32>,
}

impl TryFrom<IntPatchDto> for FieldPatch<i32> {
    type Error = String;

    fn try_from(p: IntPatchDto) -> Result<Self, String> {
        match p.kind {
            PatchKindDto::Keep => Ok(Self::Keep),
            PatchKindDto::Set => p
                .value
                .map(Self::Set)
                .ok_or_else(|| "Set int patch requires a non-null integer value".to_string()),
            PatchKindDto::Clear => Ok(Self::Clear),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UintPatchDto {
    pub kind: PatchKindDto,
    pub value: Option<u32>,
}

impl TryFrom<UintPatchDto> for FieldPatch<u32> {
    type Error = String;

    fn try_from(p: UintPatchDto) -> Result<Self, String> {
        match p.kind {
            PatchKindDto::Keep => Ok(Self::Keep),
            PatchKindDto::Set => p
                .value
                .map(Self::Set)
                .ok_or_else(|| "Set uint patch requires a non-null integer value".to_string()),
            PatchKindDto::Clear => Ok(Self::Clear),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoolPatchDto {
    pub kind: PatchKindDto,
    pub value: Option<bool>,
}

impl TryFrom<BoolPatchDto> for FieldPatch<bool> {
    type Error = String;

    fn try_from(p: BoolPatchDto) -> Result<Self, String> {
        match p.kind {
            PatchKindDto::Keep => Ok(Self::Keep),
            PatchKindDto::Set => p
                .value
                .map(Self::Set)
                .ok_or_else(|| "Set bool patch requires a non-null boolean value".to_string()),
            PatchKindDto::Clear => Ok(Self::Clear),
        }
    }
}

#[derive(Debug, Clone)]
pub struct TagPatchDto {
    pub title: StringPatchDto,
    pub artist: StringPatchDto,
    pub album_artist: StringPatchDto,
    pub album: StringPatchDto,
    pub genre: StringPatchDto,
    pub year: IntPatchDto,
    pub date: StringPatchDto,
    pub track_number: UintPatchDto,
    pub total_tracks: UintPatchDto,
    pub disc_number: UintPatchDto,
    pub total_discs: UintPatchDto,
    pub composer: StringPatchDto,
    pub conductor: StringPatchDto,
    pub performer: StringPatchDto,
    pub orchestra: StringPatchDto,
    pub work: StringPatchDto,
    pub movement: StringPatchDto,
    pub disc_subtitle: StringPatchDto,
    pub grouping: StringPatchDto,
    pub label: StringPatchDto,
    pub catalog_number: StringPatchDto,
    pub comment: StringPatchDto,
    pub compilation: BoolPatchDto,
    pub lyrics: Option<StringPatchDto>,
}

impl TryFrom<TagPatchDto> for TagPatch {
    type Error = String;

    fn try_from(p: TagPatchDto) -> Result<Self, String> {
        let lyrics = match p.lyrics {
            Some(lp) => lp.try_into()?,
            None => FieldPatch::Keep,
        };
        Ok(Self {
            title: p.title.try_into()?,
            artist: p.artist.try_into()?,
            album_artist: p.album_artist.try_into()?,
            album: p.album.try_into()?,
            genre: p.genre.try_into()?,
            year: p.year.try_into()?,
            date: p.date.try_into()?,
            track_number: p.track_number.try_into()?,
            total_tracks: p.total_tracks.try_into()?,
            disc_number: p.disc_number.try_into()?,
            total_discs: p.total_discs.try_into()?,
            composer: p.composer.try_into()?,
            conductor: p.conductor.try_into()?,
            performer: p.performer.try_into()?,
            orchestra: p.orchestra.try_into()?,
            work: p.work.try_into()?,
            movement: p.movement.try_into()?,
            disc_subtitle: p.disc_subtitle.try_into()?,
            grouping: p.grouping.try_into()?,
            label: p.label.try_into()?,
            catalog_number: p.catalog_number.try_into()?,
            comment: p.comment.try_into()?,
            compilation: p.compilation.try_into()?,
            lyrics,
            extra_set: BTreeMap::new(),
            extra_remove: Vec::new(),
        })
    }
}

#[derive(Debug, Clone)]
pub struct PermanentDeleteReportDto {
    pub deleted_count: u64,
    pub missing_on_disk: u64,
    pub pruned_playlists: u64,
}

#[derive(Debug, Clone)]
pub struct IngestDuplicateMatchDto {
    pub source_path: String,
    pub display_label: String,
    pub matched_library_track_id: i64,
    pub matched_library_rel_path: String,
    pub match_reason: String,
    pub incoming_spec: String,
    pub existing_spec: String,
    pub is_quality_upgrade: bool,
}

#[derive(Debug, Clone)]
pub struct IngestPrecheckReportDto {
    pub total_candidates: u64,
    pub new_candidates: u64,
    pub duplicate_matches: Vec<IngestDuplicateMatchDto>,
    pub matching_folders: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LyricsMatchStatusDto {
    Synced,
    Plain,
    Instrumental,
    NotFound,
    Error,
}

#[derive(Debug, Clone)]
pub struct LyricsLookupResultDto {
    pub track_id: i64,
    pub status: LyricsMatchStatusDto,
    pub synced_lyrics: Option<String>,
    pub plain_lyrics: Option<String>,
    pub matched_artist: Option<String>,
    pub matched_title: Option<String>,
    pub matched_album: Option<String>,
    pub existing_lyrics_present: bool,
    pub error_message: Option<String>,
}

#[derive(Debug, Clone)]
pub struct LrcSidecarWriteDto {
    pub track_id: i64,
    pub synced_lyrics: String,
}

#[derive(Debug, Clone)]
pub struct LrcSidecarReportDto {
    pub written_count: u64,
    pub failed_count: u64,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct LibraryStatusDto {
    pub local_library_root: String,
    pub db_path: String,
    pub server_library_root: Option<String>,
    pub total_tracks: u64,
    pub staging_tracks: u64,
    pub duplicates_quarantine_tracks: u64,
}

#[derive(Debug, Clone)]
pub struct ScanReportDto {
    pub scanned_files: u64,
    pub added: u64,
    pub updated: u64,
    pub unchanged: u64,
    pub removed: u64,
    pub files_opened: u64,
    pub error_count: u64,
    pub first_errors: Vec<String>,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone)]
pub struct TagFieldDiffDto {
    pub field: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PlannedTrackDiffDto {
    pub track_id: i64,
    pub rel_path: String,
    pub changes: Vec<TagFieldDiffDto>,
}

#[derive(Debug, Clone)]
pub struct PlannedMoveDiffDto {
    pub track_id: i64,
    pub from_rel_path: String,
    pub to_rel_path: String,
    pub case_only: bool,
    pub leaves_staging: bool,
}

#[derive(Debug, Clone)]
pub struct BatchPlanPreviewDto {
    pub plan_id: String,
    pub description: String,
    pub affected_tracks: u64,
    pub diffs: Vec<PlannedTrackDiffDto>,
    pub move_diffs: Vec<PlannedMoveDiffDto>,
    pub warnings: Vec<String>,
    pub blocking_issues: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct IngestReportDto {
    pub playlist_id: Option<i64>,
    pub playlist_name: Option<String>,
    pub staging_rel_dir: Option<String>,
    pub imported_count: u64,
    pub skipped_count: u64,
    pub error_count: u64,
    pub first_errors: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct BoxSetDiscPlanDto {
    pub disc_number: u32,
    pub disc_subtitle: Option<String>,
    pub track_ids: Vec<i64>,
    pub set_total_tracks: bool,
}

#[derive(Debug, Clone)]
pub struct BoxSetBatchRequestDto {
    pub box_title: String,
    pub grouping: Option<String>,
    pub album_artist: Option<String>,
    pub composer: Option<String>,
    pub conductor: Option<String>,
    pub orchestra: Option<String>,
    pub genre: Option<String>,
    pub label: Option<String>,
    pub catalog_number: Option<String>,
    pub year: Option<i32>,
    pub total_discs: u32,
    pub discs: Vec<BoxSetDiscPlanDto>,
    pub description: String,
}

#[derive(Debug, Clone)]
pub struct BatchCommitReportDto {
    pub batch_id: String,
    pub status: String,
    pub applied: u64,
    pub failed: u64,
    pub in_place_flac_writes: u64,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct BatchRollbackReportDto {
    pub batch_id: String,
    pub rolled_back: u64,
    pub failed: u64,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct PlaylistDto {
    pub id: i64,
    pub name: String,
    pub is_staging: bool,
    pub track_count: u64,
}

#[derive(Debug, Clone)]
pub struct JournalBatchSummaryDto {
    pub id: String,
    pub kind: String,
    pub status: String,
    pub description: String,
    pub created_at: i64,
    pub entry_count: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloudProviderDto {
    MusicBrainz,
    Discogs,
    AcoustId,
}

impl From<CloudProviderDto> for CloudProvider {
    fn from(value: CloudProviderDto) -> Self {
        match value {
            CloudProviderDto::MusicBrainz => Self::MusicBrainz,
            CloudProviderDto::Discogs => Self::Discogs,
            CloudProviderDto::AcoustId => Self::AcoustId,
        }
    }
}

impl From<CloudProvider> for CloudProviderDto {
    fn from(value: CloudProvider) -> Self {
        match value {
            CloudProvider::MusicBrainz => Self::MusicBrainz,
            CloudProvider::Discogs => Self::Discogs,
            CloudProvider::AcoustId => Self::AcoustId,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoverArtModeDto {
    SidecarFrontFile,
    EmbedInAudio,
}

impl From<CoverArtModeDto> for CoverArtMode {
    fn from(value: CoverArtModeDto) -> Self {
        match value {
            CoverArtModeDto::SidecarFrontFile => Self::SidecarFrontFile,
            CoverArtModeDto::EmbedInAudio => Self::EmbedInAudio,
        }
    }
}

impl From<CoverArtMode> for CoverArtModeDto {
    fn from(value: CoverArtMode) -> Self {
        match value {
            CoverArtMode::SidecarFrontFile => Self::SidecarFrontFile,
            CoverArtMode::EmbedInAudio => Self::EmbedInAudio,
        }
    }
}

#[derive(Debug, Clone)]
pub struct FpcalcStatusDto {
    pub available: bool,
    pub resolved_path: Option<String>,
    pub version: Option<String>,
    pub message: String,
}

impl From<FpcalcStatus> for FpcalcStatusDto {
    fn from(s: FpcalcStatus) -> Self {
        Self {
            available: s.available,
            resolved_path: s.resolved_path,
            version: s.version,
            message: s.message,
        }
    }
}

#[derive(Debug, Clone)]
pub struct FfmpegStatusDto {
    pub available: bool,
    pub resolved_path: Option<String>,
    pub version: Option<String>,
    pub message: String,
}

impl From<FfmpegStatus> for FfmpegStatusDto {
    fn from(s: FfmpegStatus) -> Self {
        Self {
            available: s.available,
            resolved_path: s.resolved_path,
            version: s.version,
            message: s.message,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CloudSearchRequestDto {
    pub provider: CloudProviderDto,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub catalog_number: Option<String>,
    pub query: Option<String>,
    pub limit: u32,
    pub discogs_token: Option<String>,
}

#[derive(Debug, Clone)]
pub struct CloudFetchReleaseRequestDto {
    pub provider: CloudProviderDto,
    pub release_id: String,
    pub discogs_token: Option<String>,
}

#[derive(Debug, Clone)]
pub struct CloudReleaseSummaryDto {
    pub provider: CloudProviderDto,
    pub release_id: String,
    pub title: String,
    pub artist: String,
    pub date: Option<String>,
    pub country: Option<String>,
    pub label: Option<String>,
    pub catalog_number: Option<String>,
    pub disc_count: u32,
    pub track_count: u32,
    pub score: u32,
}

impl From<CloudReleaseSummary> for CloudReleaseSummaryDto {
    fn from(s: CloudReleaseSummary) -> Self {
        Self {
            provider: s.provider.into(),
            release_id: s.release_id,
            title: s.title,
            artist: s.artist,
            date: s.date,
            country: s.country,
            label: s.label,
            catalog_number: s.catalog_number,
            disc_count: s.disc_count,
            track_count: s.track_count,
            score: s.score,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CloudTrackCandidateDto {
    pub disc_number: u32,
    pub track_number: u32,
    pub total_tracks_on_disc: Option<u32>,
    pub disc_subtitle: Option<String>,
    pub title: String,
    pub artist: Option<String>,
    pub duration_ms: Option<u64>,
    pub composer: Option<String>,
    pub conductor: Option<String>,
    pub orchestra: Option<String>,
    pub performer: Option<String>,
    pub work: Option<String>,
    pub recording_mbid: Option<String>,
}

impl From<CloudTrackCandidate> for CloudTrackCandidateDto {
    fn from(t: CloudTrackCandidate) -> Self {
        Self {
            disc_number: t.disc_number,
            track_number: t.track_number,
            total_tracks_on_disc: t.total_tracks_on_disc,
            disc_subtitle: t.disc_subtitle,
            title: t.title,
            artist: t.artist,
            duration_ms: t.duration_ms,
            composer: t.composer,
            conductor: t.conductor,
            orchestra: t.orchestra,
            performer: t.performer,
            work: t.work,
            recording_mbid: t.recording_mbid,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CoverArtCandidateDto {
    pub provider: CloudProviderDto,
    pub image_url: String,
    pub thumbnail_url: Option<String>,
    pub is_front: bool,
    pub types: Vec<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

impl From<CoverArtCandidate> for CoverArtCandidateDto {
    fn from(c: CoverArtCandidate) -> Self {
        Self {
            provider: c.provider.into(),
            image_url: c.image_url,
            thumbnail_url: c.thumbnail_url,
            is_front: c.is_front,
            types: c.types,
            width: c.width,
            height: c.height,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CloudReleaseDetailDto {
    pub provider: CloudProviderDto,
    pub release_id: String,
    pub title: String,
    pub album_artist: String,
    pub date: Option<String>,
    pub year: Option<i32>,
    pub genre: Option<String>,
    pub label: Option<String>,
    pub catalog_number: Option<String>,
    pub total_discs: u32,
    pub country: Option<String>,
    pub release_mbid: Option<String>,
    pub artist_mbid: Option<String>,
    pub tracks: Vec<CloudTrackCandidateDto>,
    pub cover_art_urls: Vec<CoverArtCandidateDto>,
}

impl From<CloudReleaseDetail> for CloudReleaseDetailDto {
    fn from(d: CloudReleaseDetail) -> Self {
        Self {
            provider: d.provider.into(),
            release_id: d.release_id,
            title: d.title,
            album_artist: d.album_artist,
            date: d.date,
            year: d.year,
            genre: d.genre,
            label: d.label,
            catalog_number: d.catalog_number,
            total_discs: d.total_discs,
            country: d.country,
            release_mbid: d.release_mbid,
            artist_mbid: d.artist_mbid,
            tracks: d.tracks.into_iter().map(Into::into).collect(),
            cover_art_urls: d.cover_art_urls.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ExtraTagEntryDto {
    pub key: String,
    pub values: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct PerTrackTagPatchDto {
    pub track_id: i64,
    pub patch: TagPatchDto,
    pub extra_set: Vec<ExtraTagEntryDto>,
}

#[derive(Debug, Clone)]
pub struct CoverArtApplyReportDto {
    pub mode: CoverArtModeDto,
    pub files_written: u64,
    pub tracks_updated: u64,
    pub in_place_flac_writes: u64,
    pub output_paths: Vec<String>,
}

impl From<CoverArtApplyReport> for CoverArtApplyReportDto {
    fn from(r: CoverArtApplyReport) -> Self {
        Self {
            mode: r.mode.into(),
            files_written: r.files_written as u64,
            tracks_updated: r.tracks_updated as u64,
            in_place_flac_writes: r.in_place_flac_writes as u64,
            output_paths: r.output_paths,
        }
    }
}

#[derive(Debug, Clone)]
pub struct TrackCoverArtDto {
    pub mime: String,
    pub bytes: Vec<u8>,
    pub source: String,
}

impl From<TrackCoverArt> for TrackCoverArtDto {
    fn from(a: TrackCoverArt) -> Self {
        Self {
            mime: a.mime,
            bytes: a.bytes,
            source: a.source,
        }
    }
}

#[derive(Debug, Clone)]
pub struct LmsConfigDto {
    pub base_url: String,
    pub username: Option<String>,
    pub password: Option<String>,
}

impl From<LmsConfigDto> for LmsConfig {
    fn from(c: LmsConfigDto) -> Self {
        Self {
            base_url: c.base_url,
            username: c.username,
            password: c.password,
            timeout_secs: 5,
        }
    }
}

#[derive(Debug, Clone)]
pub struct LmsServerStatusDto {
    pub version: Option<String>,
    pub total_songs: Option<u64>,
    pub total_albums: Option<u64>,
    pub total_artists: Option<u64>,
    pub rescanning: bool,
}

impl From<LmsServerStatus> for LmsServerStatusDto {
    fn from(s: LmsServerStatus) -> Self {
        Self {
            version: s.version,
            total_songs: s.total_songs,
            total_albums: s.total_albums,
            total_artists: s.total_artists,
            rescanning: s.rescanning,
        }
    }
}

#[derive(Debug, Clone)]
pub struct M3u8ExportReportDto {
    pub output_path: String,
    pub track_count: u64,
    pub used_server_paths: bool,
}

impl From<M3u8ExportReport> for M3u8ExportReportDto {
    fn from(r: M3u8ExportReport) -> Self {
        Self {
            output_path: r.output_path,
            track_count: r.track_count as u64,
            used_server_paths: r.used_server_paths,
        }
    }
}

#[derive(Debug, Clone)]
pub struct VolumioConfigDto {
    pub base_url: String,
    pub uri_prefix: Option<String>,
}

impl From<VolumioConfigDto> for VolumioConfig {
    fn from(c: VolumioConfigDto) -> Self {
        Self {
            base_url: c.base_url,
            uri_prefix: c.uri_prefix,
            timeout_secs: 5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VolumioRescanModeDto {
    UpdateDb,
    RescanDb,
}

impl From<VolumioRescanModeDto> for VolumioRescanMode {
    fn from(m: VolumioRescanModeDto) -> Self {
        match m {
            VolumioRescanModeDto::UpdateDb => Self::UpdateDb,
            VolumioRescanModeDto::RescanDb => Self::RescanDb,
        }
    }
}

#[derive(Debug, Clone)]
pub struct VolumioSystemInfoDto {
    pub name: Option<String>,
    pub system_version: Option<String>,
    pub artists: Option<u64>,
    pub albums: Option<u64>,
    pub songs: Option<u64>,
}

impl From<VolumioSystemInfo> for VolumioSystemInfoDto {
    fn from(s: VolumioSystemInfo) -> Self {
        Self {
            name: s.name,
            system_version: s.system_version,
            artists: s.artists,
            albums: s.albums,
            songs: s.songs,
        }
    }
}

#[derive(Debug, Clone)]
pub struct VolumioPlaylistExportReportDto {
    pub output_path: String,
    pub track_count: u64,
    pub pushed_to_server: bool,
}

impl From<VolumioPlaylistExportReport> for VolumioPlaylistExportReportDto {
    fn from(r: VolumioPlaylistExportReport) -> Self {
        Self {
            output_path: r.output_path,
            track_count: r.track_count as u64,
            pushed_to_server: r.pushed_to_server,
        }
    }
}

fn build_library_status(session: &AppSession) -> Result<LibraryStatusDto, String> {
    let total_tracks = session
        .db
        .count_tracks(&TrackQuery {
            include_staging: true,
            ..TrackQuery::default()
        })
        .map_err(|e| e.to_string())?;
    let staging_tracks = session
        .db
        .count_tracks(&TrackQuery {
            staging_only: true,
            ..TrackQuery::default()
        })
        .map_err(|e| e.to_string())?;
    let duplicates_quarantine_tracks = session
        .db
        .count_tracks(&TrackQuery {
            duplicates_only: true,
            ..TrackQuery::default()
        })
        .map_err(|e| e.to_string())?;

    Ok(LibraryStatusDto {
        local_library_root: session.config.local_library_root.to_string_lossy().into_owned(),
        db_path: session.db_path.clone(),
        server_library_root: session.config.server_library_root.clone(),
        total_tracks,
        staging_tracks,
        duplicates_quarantine_tracks,
    })
}

pub fn open_library(
    local_library_root: String,
    db_path: String,
    server_library_root: Option<String>,
) -> Result<LibraryStatusDto, String> {
    let trimmed_root = local_library_root.trim();
    if trimmed_root.is_empty() {
        return Err("local_library_root cannot be empty".to_string());
    }
    let trimmed_db = db_path.trim();
    if trimmed_db.is_empty() {
        return Err("db_path cannot be empty".to_string());
    }

    let root_path = PathBuf::from(trimmed_root);
    if !root_path.is_dir() {
        return Err(format!(
            "Library root does not exist or is not a directory: {}",
            root_path.display()
        ));
    }

    let mut config = LibraryConfig::new(root_path);
    if let Some(srv) = server_library_root
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    {
        config = config.with_server_root(srv);
    }

    let db = LibraryDb::open(&PathBuf::from(trimmed_db)).map_err(|e| e.to_string())?;
    let new_session = AppSession {
        config,
        db,
        db_path: trimmed_db.to_string(),
        pending_plans: HashMap::new(),
        plan_order: VecDeque::new(),
    };
    let status = build_library_status(&new_session)?;

    let mut guard = session_mutex()
        .lock()
        .map_err(|_| "Library session lock poisoned".to_string())?;
    *guard = Some(new_session);

    Ok(status)
}

pub fn get_library_status() -> Result<LibraryStatusDto, String> {
    with_session(|session| build_library_status(session))
}

#[flutter_rust_bridge::frb(sync)]
pub fn get_scan_progress() -> ScanProgressDto {
    scan_progress_mutex()
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default()
}

struct ScanActiveGuard;

impl Drop for ScanActiveGuard {
    fn drop(&mut self) {
        if let Ok(mut p) = scan_progress_mutex().lock() {
            p.active = false;
            p.phase = "done".to_string();
        }
    }
}

pub fn scan_library_incremental(include_staging: bool) -> Result<ScanReportDto, String> {
    if let Ok(mut p) = scan_progress_mutex().lock() {
        *p = ScanProgressDto {
            active: true,
            phase: "walking".to_string(),
            ..ScanProgressDto::default()
        };
    }
    let _active_guard = ScanActiveGuard;

    with_session(|session| {
        let opts = ScanOptions {
            include_staging,
            ..ScanOptions::default()
        };
        let report = scan_library(
            &mut session.db,
            &session.config,
            &opts,
            Some(|prog: ScanProgress| {
                if let Ok(mut p) = scan_progress_mutex().lock() {
                    p.active = true;
                    p.phase = prog.phase;
                    p.discovered = prog.discovered as u64;
                    p.total_to_read = prog.total_to_read as u64;
                    p.processed = prog.processed as u64;
                    p.unchanged = prog.unchanged as u64;
                    p.added = prog.added as u64;
                    p.updated = prog.updated as u64;
                    p.elapsed_ms = prog.elapsed_ms;
                }
            }),
        )
        .map_err(|e| e.to_string())?;
        Ok(ScanReportDto {
            scanned_files: report.scanned_files as u64,
            added: report.added as u64,
            updated: report.updated as u64,
            unchanged: report.unchanged as u64,
            removed: report.removed as u64,
            files_opened: report.files_opened as u64,
            error_count: report.errors.len() as u64,
            first_errors: report
                .errors
                .into_iter()
                .take(10)
                .map(|e| format!("{}: {}", e.rel_path, e.message))
                .collect(),
            elapsed_ms: report.elapsed_ms,
        })
    })
}

pub fn query_browser_pane(
    target: BrowserDimensionDto,
    upstream_filters: Vec<BrowserFilterDto>,
    search_fts: Option<String>,
    playlist_id: Option<i64>,
    playlist_ids: Option<Vec<i64>>,
    include_staging: bool,
    hygiene_filter: Option<HygieneIssueKindDto>,
) -> Result<Vec<BrowserBucketDto>, String> {
    with_session(|session| {
        let core_filters: Vec<BrowserFilter> = upstream_filters
            .into_iter()
            .map(|f| BrowserFilter {
                dimension: f.dimension.into(),
                values: f.values,
            })
            .collect();
        let mut effective_pids = playlist_ids.unwrap_or_default();
        if let Some(pid) = playlist_id {
            if !effective_pids.contains(&pid) {
                effective_pids.push(pid);
            }
        }
        let buckets = session
            .db
            .query_browser_pane_for_playlists(
                target.into(),
                &core_filters,
                search_fts.as_deref(),
                &effective_pids,
                include_staging,
                hygiene_filter.map(Into::into),
            )
            .map_err(|e| e.to_string())?;
        Ok(buckets
            .into_iter()
            .map(|b| BrowserBucketDto {
                value: b.value,
                track_count: b.track_count,
            })
            .collect())
    })
}

pub fn query_hygiene_summary(include_staging: bool) -> Result<HygieneSummaryDto, String> {
    with_session(|session| {
        let summary = session
            .db
            .query_hygiene_summary(include_staging)
            .map_err(|e| e.to_string())?;
        Ok(summary.into())
    })
}

pub fn query_tracks_page(query: TrackQueryDto) -> Result<TrackPageDto, String> {
    with_session(|session| {
        let core_query: TrackQuery = query.into();
        let total_count = session
            .db
            .count_tracks(&core_query)
            .map_err(|e| e.to_string())?;
        let rows = session
            .db
            .query_tracks(&core_query)
            .map_err(|e| e.to_string())?;
        Ok(TrackPageDto {
            total_count,
            tracks: rows.into_iter().map(TrackRowDto::from).collect(),
        })
    })
}

pub fn get_tracks_by_ids(track_ids: Vec<i64>) -> Result<Vec<TrackRowDto>, String> {
    with_session(|session| {
        let rows = session
            .db
            .get_tracks_by_ids(&track_ids)
            .map_err(|e| e.to_string())?;
        Ok(rows.into_iter().map(TrackRowDto::from).collect())
    })
}

fn cache_and_build_preview(session: &mut AppSession, plan: BatchPlan) -> BatchPlanPreviewDto {
    let mut diffs = Vec::new();
    let mut move_diffs = Vec::new();
    let mut unique_tracks = HashSet::new();

    for op in &plan.operations {
        match op {
            BatchOperation::Tag(t) => {
                unique_tracks.insert(t.track_id);
                let mut changes = compute_metadata_diff(&t.before, &t.after);
                if t.before_lyrics != t.after_lyrics {
                    changes.push(TagFieldDiffDto {
                        field: "Lyrics".to_string(),
                        before: summarize_lyrics_opt(t.before_lyrics.as_deref()),
                        after: summarize_lyrics_opt(t.after_lyrics.as_deref()),
                    });
                }
                diffs.push(PlannedTrackDiffDto {
                    track_id: t.track_id,
                    rel_path: t.rel_path.clone(),
                    changes,
                });
            }
            BatchOperation::Move(m) => {
                unique_tracks.insert(m.track_id);
                move_diffs.push(PlannedMoveDiffDto {
                    track_id: m.track_id,
                    from_rel_path: m.from_rel_path.clone(),
                    to_rel_path: m.to_rel_path.clone(),
                    case_only: m.case_only,
                    leaves_staging: session.config.is_in_staging(&m.from_rel_path)
                        && !session.config.is_in_staging(&m.to_rel_path),
                });
            }
        }
    }

    let preview = BatchPlanPreviewDto {
        plan_id: plan.id.clone(),
        description: plan.description.clone(),
        affected_tracks: unique_tracks.len() as u64,
        diffs,
        move_diffs,
        warnings: plan.warnings.clone(),
        blocking_issues: plan.blocking_issues.clone(),
    };

    session.plan_order.retain(|id| id != &plan.id);
    if session.pending_plans.len() >= MAX_CACHED_PLANS
        && !session.pending_plans.contains_key(&plan.id)
    {
        if let Some(oldest_id) = session.plan_order.pop_front() {
            session.pending_plans.remove(&oldest_id);
        }
    }
    session.plan_order.push_back(plan.id.clone());
    session.pending_plans.insert(plan.id.clone(), plan);
    preview
}

pub fn preview_tag_batch(
    track_ids: Vec<i64>,
    patch: TagPatchDto,
    description: String,
) -> Result<BatchPlanPreviewDto, String> {
    with_session(|session| {
        let core_patch = TagPatch::try_from(patch)?;
        let mut plan = plan_tag_batch(
            &session.db,
            &session.config,
            &track_ids,
            &core_patch,
            description,
        )
        .map_err(|e| e.to_string())?;
        if KEEP_LIBRARY_ORGANIZED.load(Ordering::Relaxed) {
            append_auto_organize_moves(
                &session.db,
                &session.config,
                &mut plan,
                &SanitizeOptions::default(),
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(cache_and_build_preview(session, plan))
    })
}

pub fn preview_trim_whitespace_batch(
    track_ids: Option<Vec<i64>>,
    collapse_double_spaces: bool,
    description: String,
) -> Result<BatchPlanPreviewDto, String> {
    with_session(|session| {
        let resolved_ids = match track_ids {
            Some(ids) if !ids.is_empty() => ids,
            _ if collapse_double_spaces => session
                .db
                .list_double_space_track_ids(true)
                .map_err(|e| e.to_string())?,
            _ => session
                .db
                .list_whitespace_dirty_track_ids(true)
                .map_err(|e| e.to_string())?,
        };
        let mut plan = plan_clean_whitespace_batch(
            &session.db,
            &session.config,
            &resolved_ids,
            collapse_double_spaces,
            description,
        )
        .map_err(|e| e.to_string())?;
        if KEEP_LIBRARY_ORGANIZED.load(Ordering::Relaxed) {
            append_auto_organize_moves(
                &session.db,
                &session.config,
                &mut plan,
                &SanitizeOptions::default(),
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(cache_and_build_preview(session, plan))
    })
}

pub fn inspect_ingest_candidates(
    source_paths: Vec<String>,
    ffmpeg_path: Option<String>,
) -> Result<IngestPrecheckReportDto, String> {
    with_session(|session| {
        let paths: Vec<PathBuf> = source_paths
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .collect();
        let options = IngestOptions {
            ffmpeg_path: ffmpeg_path
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            ..Default::default()
        };
        let rep = core_inspect_ingest_candidates(&session.db, &session.config, &paths, &options)
            .map_err(|e| e.to_string())?;
        Ok(IngestPrecheckReportDto {
            total_candidates: rep.total_candidates as u64,
            new_candidates: rep.new_candidates as u64,
            duplicate_matches: rep
                .duplicate_matches
                .into_iter()
                .map(|m| IngestDuplicateMatchDto {
                    source_path: m.source_path,
                    display_label: m.display_label,
                    matched_library_track_id: m.matched_library_track_id,
                    matched_library_rel_path: m.matched_library_rel_path,
                    match_reason: m.match_reason,
                    incoming_spec: m.incoming_spec,
                    existing_spec: m.existing_spec,
                    is_quality_upgrade: m.is_quality_upgrade,
                })
                .collect(),
            matching_folders: rep.matching_folders,
        })
    })
}

pub fn ingest_paths_to_staging(
    source_paths: Vec<String>,
    playlist_name: Option<String>,
    ffmpeg_path: Option<String>,
    move_sources: bool,
    skip_source_paths: Vec<String>,
) -> Result<IngestReportDto, String> {
    with_session(|session| {
        let paths: Vec<PathBuf> = source_paths
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .collect();
        let skip_set: HashSet<PathBuf> = skip_source_paths
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .collect();
        let options = IngestOptions {
            ffmpeg_path: ffmpeg_path
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            move_sources,
            skip_source_paths: skip_set,
        };
        let rep = core_ingest_paths_to_staging_with_options(
            &mut session.db,
            &session.config,
            &paths,
            playlist_name.as_deref(),
            &options,
        )
        .map_err(|e| e.to_string())?;
        Ok(IngestReportDto {
            playlist_id: rep.playlist_id,
            playlist_name: rep.playlist_name,
            staging_rel_dir: rep.staging_rel_dir,
            imported_count: rep.imported_count as u64,
            skipped_count: rep.skipped_count as u64,
            error_count: rep.errors.len() as u64,
            first_errors: rep
                .errors
                .into_iter()
                .take(10)
                .map(|e| format!("{}: {}", e.source_path, e.message))
                .collect(),
        })
    })
}

pub fn scan_watch_folder(
    watch_dir: String,
    ffmpeg_path: Option<String>,
) -> Result<IngestReportDto, String> {
    with_session(|session| {
        let trimmed = watch_dir.trim();
        if trimmed.is_empty() {
            return Err("Watch folder path cannot be empty".to_string());
        }
        let options = IngestOptions {
            ffmpeg_path: ffmpeg_path
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            ..Default::default()
        };
        let rep = core_scan_watch_folder_with_options(
            &mut session.db,
            &session.config,
            &PathBuf::from(trimmed),
            &options,
        )
        .map_err(|e| e.to_string())?;
        Ok(IngestReportDto {
            playlist_id: rep.playlist_id,
            playlist_name: rep.playlist_name,
            staging_rel_dir: rep.staging_rel_dir,
            imported_count: rep.imported_count as u64,
            skipped_count: rep.skipped_count as u64,
            error_count: rep.errors.len() as u64,
            first_errors: rep
                .errors
                .into_iter()
                .take(10)
                .map(|e| format!("{}: {}", e.source_path, e.message))
                .collect(),
        })
    })
}

pub fn preview_auto_file_batch(
    track_ids: Vec<i64>,
    description: String,
) -> Result<BatchPlanPreviewDto, String> {
    with_session(|session| {
        let plan = plan_auto_file_batch(
            &session.db,
            &session.config,
            &track_ids,
            &SanitizeOptions::default(),
            description,
        )
        .map_err(|e| e.to_string())?;
        Ok(cache_and_build_preview(session, plan))
    })
}

pub fn preview_quarantine_duplicates_batch(
    track_ids: Vec<i64>,
    description: String,
) -> Result<BatchPlanPreviewDto, String> {
    with_session(|session| {
        let plan = plan_quarantine_duplicates_batch(
            &session.db,
            &session.config,
            &track_ids,
            description,
        )
        .map_err(|e| e.to_string())?;
        Ok(cache_and_build_preview(session, plan))
    })
}

pub fn preview_restore_duplicates_batch(
    track_ids: Vec<i64>,
    description: String,
) -> Result<BatchPlanPreviewDto, String> {
    with_session(|session| {
        let plan = plan_restore_duplicates_batch(
            &session.db,
            &session.config,
            &track_ids,
            description,
        )
        .map_err(|e| e.to_string())?;
        Ok(cache_and_build_preview(session, plan))
    })
}

pub fn empty_duplicates_quarantine() -> Result<u64, String> {
    with_session(|session| {
        core_empty_duplicates_quarantine(&mut session.db, &session.config)
            .map_err(|e| e.to_string())
    })
}

pub fn permanently_delete_staged_or_quarantined_tracks(
    track_ids: Vec<i64>,
) -> Result<PermanentDeleteReportDto, String> {
    with_session(|session| {
        let rep = core_permanently_delete_tracks(&mut session.db, &session.config, &track_ids)
            .map_err(|e| e.to_string())?;
        Ok(PermanentDeleteReportDto {
            deleted_count: rep.deleted_count,
            missing_on_disk: rep.missing_on_disk,
            pruned_playlists: rep.pruned_playlists,
        })
    })
}

pub fn fetch_track_lyrics(track_ids: Vec<i64>) -> Result<Vec<LyricsLookupResultDto>, String> {
    with_session(|session| {
        let cloud_cfg = CloudConfig::default();
        let results = core_fetch_lyrics_for_tracks(
            &session.db,
            &session.config,
            &cloud_cfg,
            &track_ids,
        )
        .map_err(|e| e.to_string())?;
        Ok(results
            .into_iter()
            .map(|r| LyricsLookupResultDto {
                track_id: r.track_id,
                status: match r.status {
                    LyricsMatchStatus::Synced => LyricsMatchStatusDto::Synced,
                    LyricsMatchStatus::Plain => LyricsMatchStatusDto::Plain,
                    LyricsMatchStatus::Instrumental => LyricsMatchStatusDto::Instrumental,
                    LyricsMatchStatus::NotFound => LyricsMatchStatusDto::NotFound,
                    LyricsMatchStatus::Error => LyricsMatchStatusDto::Error,
                },
                synced_lyrics: r.synced_lyrics,
                plain_lyrics: r.plain_lyrics,
                matched_artist: r.matched_artist,
                matched_title: r.matched_title,
                matched_album: r.matched_album,
                existing_lyrics_present: r.existing_lyrics_present,
                error_message: r.error_message,
            })
            .collect())
    })
}

pub fn write_track_lrc_sidecars(
    items: Vec<LrcSidecarWriteDto>,
) -> Result<LrcSidecarReportDto, String> {
    with_session(|session| {
        let mut written_count = 0u64;
        let mut failed_count = 0u64;
        let mut errors = Vec::new();
        for item in items {
            let res: Result<(), String> = (|| {
                let track = session
                    .db
                    .get_track_by_id(item.track_id)
                    .map_err(|e| e.to_string())?
                    .ok_or_else(|| format!("Track id {} not found", item.track_id))?;
                let abs = session
                    .config
                    .resolve_rel_path(&track.rel_path)
                    .map_err(|e| e.to_string())?;
                core_write_lrc_sidecar(&abs, &item.synced_lyrics).map_err(|e| e.to_string())?;
                Ok(())
            })();
            match res {
                Ok(()) => written_count += 1,
                Err(e) => {
                    failed_count += 1;
                    errors.push(e);
                }
            }
        }
        Ok(LrcSidecarReportDto {
            written_count,
            failed_count,
            errors,
        })
    })
}

fn summarize_lyrics_opt(lyrics: Option<&str>) -> Option<String> {
    lyrics.map(|text| {
        let lines = text.lines().filter(|l| !l.trim().is_empty()).count();
        let is_synced = text.lines().any(|l| l.trim_start().starts_with('['));
        let kind = if is_synced { "Synced" } else { "Plain" };
        format!("{kind} ({lines} lines)")
    })
}

pub fn preview_box_set_batch(
    request: BoxSetBatchRequestDto,
) -> Result<BatchPlanPreviewDto, String> {
    with_session(|session| {
        let spec = BoxSetBatchSpec {
            box_title: request.box_title,
            grouping: request.grouping,
            album_artist: request.album_artist,
            composer: request.composer,
            conductor: request.conductor,
            orchestra: request.orchestra,
            genre: request.genre,
            label: request.label,
            catalog_number: request.catalog_number,
            year: request.year,
            total_discs: request.total_discs,
            discs: request
                .discs
                .into_iter()
                .map(|d| BoxSetDiscSpec {
                    disc_number: d.disc_number,
                    disc_subtitle: d.disc_subtitle,
                    track_ids: d.track_ids,
                    set_total_tracks: d.set_total_tracks,
                })
                .collect(),
            description: request.description,
        };
        let mut plan =
            plan_box_set_batch(&session.db, &session.config, &spec).map_err(|e| e.to_string())?;
        if KEEP_LIBRARY_ORGANIZED.load(Ordering::Relaxed) {
            append_auto_organize_moves(
                &session.db,
                &session.config,
                &mut plan,
                &SanitizeOptions::default(),
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(cache_and_build_preview(session, plan))
    })
}

pub fn commit_tag_batch(plan_id: String) -> Result<BatchCommitReportDto, String> {
    with_session(|session| {
        let plan = session.pending_plans.remove(&plan_id).ok_or_else(|| {
            format!("Dry-run plan '{plan_id}' expired or not found; preview again.")
        })?;
        session.plan_order.retain(|id| id != &plan_id);

        let rep = commit_plan(
            &mut session.db,
            &session.config,
            &plan,
            &TagWriteOptions::default(),
        )
        .map_err(|e| e.to_string())?;

        Ok(BatchCommitReportDto {
            batch_id: rep.batch_id,
            status: rep.status.as_str().to_string(),
            applied: rep.applied as u64,
            failed: rep.failed as u64,
            in_place_flac_writes: rep.in_place_flac_writes as u64,
            errors: rep
                .failures
                .into_iter()
                .map(|f| format!("{}: {}", f.rel_path, f.message))
                .collect(),
        })
    })
}

pub fn discard_tag_plan(plan_id: String) -> Result<(), String> {
    with_session(|session| {
        session.pending_plans.remove(&plan_id);
        session.plan_order.retain(|id| id != &plan_id);
        Ok(())
    })
}

pub fn rollback_journal_batch(batch_id: String) -> Result<BatchRollbackReportDto, String> {
    with_session(|session| {
        let rep = rollback_batch(
            &mut session.db,
            &session.config,
            &batch_id,
            &TagWriteOptions::default(),
        )
        .map_err(|e| e.to_string())?;

        Ok(BatchRollbackReportDto {
            batch_id: rep.batch_id,
            rolled_back: rep.rolled_back as u64,
            failed: rep.failed as u64,
            errors: rep
                .failures
                .into_iter()
                .map(|f| format!("{}: {}", f.rel_path, f.message))
                .collect(),
        })
    })
}

pub fn list_journal_batches(limit: u32) -> Result<Vec<JournalBatchSummaryDto>, String> {
    with_session(|session| {
        let rows = core_list_journal_batches(&session.db, limit).map_err(|e| e.to_string())?;
        Ok(rows
            .into_iter()
            .map(|b| JournalBatchSummaryDto {
                id: b.id,
                kind: b.kind,
                status: b.status.as_str().to_string(),
                description: b.description,
                created_at: b.created_at,
                entry_count: b.entry_count,
            })
            .collect())
    })
}

pub fn list_playlists() -> Result<Vec<PlaylistDto>, String> {
    with_session(|session| {
        let rows = session.db.list_playlists().map_err(|e| e.to_string())?;
        Ok(rows
            .into_iter()
            .map(|p| PlaylistDto {
                id: p.id,
                name: p.name,
                is_staging: p.is_staging,
                track_count: p.track_count,
            })
            .collect())
    })
}

pub fn create_playlist(name: String, is_staging: bool) -> Result<PlaylistDto, String> {
    with_session(|session| {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("Playlist name cannot be empty".to_string());
        }
        let id = session
            .db
            .create_playlist(trimmed, is_staging)
            .map_err(|e| e.to_string())?;
        Ok(PlaylistDto {
            id,
            name: trimmed.to_string(),
            is_staging,
            track_count: 0,
        })
    })
}

pub fn delete_playlist(playlist_id: i64) -> Result<(), String> {
    with_session(|session| {
        session
            .db
            .delete_playlist(playlist_id)
            .map_err(|e| e.to_string())
    })
}

pub fn set_server_library_root(
    server_library_root: Option<String>,
) -> Result<LibraryStatusDto, String> {
    with_session(|session| {
        session.config.server_library_root = server_library_root
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        build_library_status(session)
    })
}

pub fn detect_fpcalc(custom_path: Option<String>) -> FpcalcStatusDto {
    core_detect_fpcalc(custom_path.as_deref()).into()
}

pub fn detect_ffmpeg(custom_path: Option<String>) -> FfmpegStatusDto {
    core_detect_ffmpeg(custom_path.as_deref()).into()
}

pub fn cloud_search_releases(
    request: CloudSearchRequestDto,
) -> Result<Vec<CloudReleaseSummaryDto>, String> {
    let cfg = CloudConfig {
        discogs_token: request.discogs_token,
        ..CloudConfig::default()
    };
    let query = CloudSearchQuery {
        artist: request.artist,
        album: request.album,
        catalog_number: request.catalog_number,
        query: request.query,
        limit: request.limit,
    };
    let res = match request.provider {
        CloudProviderDto::MusicBrainz | CloudProviderDto::AcoustId => {
            musicbrainz::search_releases(&cfg, &query)
        }
        CloudProviderDto::Discogs => discogs::search_releases(&cfg, &query),
    };
    res.map(|items| items.into_iter().map(Into::into).collect())
        .map_err(|e| e.to_string())
}

pub fn cloud_fetch_release(
    request: CloudFetchReleaseRequestDto,
) -> Result<CloudReleaseDetailDto, String> {
    let cfg = CloudConfig {
        discogs_token: request.discogs_token,
        ..CloudConfig::default()
    };
    let res = match request.provider {
        CloudProviderDto::MusicBrainz | CloudProviderDto::AcoustId => {
            musicbrainz::fetch_release_detail(&cfg, &request.release_id)
        }
        CloudProviderDto::Discogs => discogs::fetch_release_detail(&cfg, &request.release_id),
    };
    res.map(Into::into).map_err(|e| e.to_string())
}

pub fn cloud_identify_track_acoustid(
    track_id: i64,
    acoustid_api_key: String,
    fpcalc_path: Option<String>,
) -> Result<Vec<CloudReleaseSummaryDto>, String> {
    let abs_path = with_session(|session| {
        let track = session
            .db
            .get_track_by_id(track_id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("Track id {track_id} not found"))?;
        session
            .config
            .resolve_rel_path(&track.rel_path)
            .map_err(|e| e.to_string())
    })?;

    let cfg = CloudConfig {
        acoustid_api_key: Some(acoustid_api_key),
        fpcalc_path,
        ..CloudConfig::default()
    };
    identify_track_acoustid(&cfg, &abs_path)
        .map(|items| items.into_iter().map(Into::into).collect())
        .map_err(|e| e.to_string())
}

pub fn preview_cloud_merge_batch(
    items: Vec<PerTrackTagPatchDto>,
    description: String,
) -> Result<BatchPlanPreviewDto, String> {
    with_session(|session| {
        let mut patches = Vec::with_capacity(items.len());
        for item in items {
            let mut core_patch = TagPatch::try_from(item.patch)?;
            for extra in item.extra_set {
                let key = extra.key.trim().to_ascii_uppercase();
                if !key.is_empty() && !extra.values.is_empty() {
                    core_patch.extra_set.insert(key, extra.values);
                }
            }
            patches.push((item.track_id, core_patch));
        }
        let plan = plan_per_track_tag_batch(&session.db, &session.config, &patches, description)
            .map_err(|e| e.to_string())?;
        Ok(cache_and_build_preview(session, plan))
    })
}

pub fn fetch_cover_art_candidates(
    provider: CloudProviderDto,
    release_id: String,
    discogs_token: Option<String>,
) -> Result<Vec<CoverArtCandidateDto>, String> {
    let cfg = CloudConfig {
        discogs_token,
        ..CloudConfig::default()
    };
    core_fetch_cover_art_candidates(&cfg, provider.into(), &release_id)
        .map(|items| items.into_iter().map(Into::into).collect())
        .map_err(|e| e.to_string())
}

pub fn apply_cover_art_from_url(
    track_ids: Vec<i64>,
    image_url: String,
    mode: CoverArtModeDto,
    discogs_token: Option<String>,
) -> Result<CoverArtApplyReportDto, String> {
    let cfg = CloudConfig {
        discogs_token,
        ..CloudConfig::default()
    };
    let (mime, bytes) = download_cover_art(&cfg, &image_url).map_err(|e| e.to_string())?;
    with_session(|session| {
        apply_cover_art(
            &session.db,
            &session.config,
            &track_ids,
            &mime,
            &bytes,
            mode.into(),
            &TagWriteOptions::default(),
        )
        .map(Into::into)
        .map_err(|e| e.to_string())
    })
}

pub fn read_track_cover_art(track_id: i64) -> Result<Option<TrackCoverArtDto>, String> {
    with_session(|session| {
        core_read_track_cover_art(&session.db, &session.config, track_id)
            .map(|opt| opt.map(Into::into))
            .map_err(|e| e.to_string())
    })
}

pub fn lms_ping(config: LmsConfigDto) -> Result<LmsServerStatusDto, String> {
    let cfg: LmsConfig = config.into();
    core_lms_ping(&cfg)
        .map(Into::into)
        .map_err(|e| e.to_string())
}

pub fn lms_trigger_rescan(config: LmsConfigDto, wipe_cache: bool) -> Result<String, String> {
    let cfg: LmsConfig = config.into();
    let mode = if wipe_cache {
        LmsRescanMode::WipeCache
    } else {
        LmsRescanMode::Incremental
    };
    core_lms_trigger_rescan(&cfg, mode).map_err(|e| e.to_string())
}

pub fn export_playlist_m3u8(
    playlist_id: i64,
    dest_path: String,
    use_server_paths: bool,
) -> Result<M3u8ExportReportDto, String> {
    with_session(|session| {
        let tracks = session
            .db
            .list_tracks_in_playlist(playlist_id)
            .map_err(|e| e.to_string())?;
        export_tracks_to_m3u8(
            &session.config,
            &tracks,
            &PathBuf::from(dest_path.trim()),
            use_server_paths,
        )
        .map(Into::into)
        .map_err(|e| e.to_string())
    })
}

pub fn export_tracks_m3u8(
    track_ids: Vec<i64>,
    dest_path: String,
    use_server_paths: bool,
) -> Result<M3u8ExportReportDto, String> {
    with_session(|session| {
        let tracks = session
            .db
            .get_tracks_by_ids(&track_ids)
            .map_err(|e| e.to_string())?;
        export_tracks_to_m3u8(
            &session.config,
            &tracks,
            &PathBuf::from(dest_path.trim()),
            use_server_paths,
        )
        .map(Into::into)
        .map_err(|e| e.to_string())
    })
}

pub fn volumio_ping(config: VolumioConfigDto) -> Result<VolumioSystemInfoDto, String> {
    let cfg: VolumioConfig = config.into();
    core_volumio_ping(&cfg)
        .map(Into::into)
        .map_err(|e| e.to_string())
}

pub fn volumio_trigger_rescan(
    config: VolumioConfigDto,
    mode: VolumioRescanModeDto,
) -> Result<String, String> {
    let cfg: VolumioConfig = config.into();
    core_volumio_trigger_rescan(&cfg, mode.into()).map_err(|e| e.to_string())
}

pub fn export_playlist_volumio(
    playlist_id: i64,
    dest_path: String,
    uri_prefix: Option<String>,
) -> Result<VolumioPlaylistExportReportDto, String> {
    with_session(|session| {
        let tracks = session
            .db
            .list_tracks_in_playlist(playlist_id)
            .map_err(|e| e.to_string())?;
        export_tracks_to_volumio_playlist(
            &tracks,
            &PathBuf::from(dest_path.trim()),
            uri_prefix.as_deref(),
        )
        .map(Into::into)
        .map_err(|e| e.to_string())
    })
}

pub fn export_tracks_volumio(
    track_ids: Vec<i64>,
    dest_path: String,
    uri_prefix: Option<String>,
) -> Result<VolumioPlaylistExportReportDto, String> {
    with_session(|session| {
        let tracks = session
            .db
            .get_tracks_by_ids(&track_ids)
            .map_err(|e| e.to_string())?;
        export_tracks_to_volumio_playlist(
            &tracks,
            &PathBuf::from(dest_path.trim()),
            uri_prefix.as_deref(),
        )
        .map(Into::into)
        .map_err(|e| e.to_string())
    })
}

fn compute_metadata_diff(before: &TrackMetadata, after: &TrackMetadata) -> Vec<TagFieldDiffDto> {
    let mut diffs = Vec::new();
    push_diff(&mut diffs, "Title", before.title.clone(), after.title.clone());
    push_diff(&mut diffs, "Artist", before.artist.clone(), after.artist.clone());
    push_diff(
        &mut diffs,
        "Album Artist",
        before.album_artist.clone(),
        after.album_artist.clone(),
    );
    push_diff(&mut diffs, "Album", before.album.clone(), after.album.clone());
    push_diff(&mut diffs, "Genre", before.genre.clone(), after.genre.clone());
    push_diff(
        &mut diffs,
        "Year",
        before.year.map(|v| v.to_string()),
        after.year.map(|v| v.to_string()),
    );
    push_diff(&mut diffs, "Date", before.date.clone(), after.date.clone());
    push_diff(
        &mut diffs,
        "Track #",
        before.track_number.map(|v| v.to_string()),
        after.track_number.map(|v| v.to_string()),
    );
    push_diff(
        &mut diffs,
        "Total Tracks",
        before.total_tracks.map(|v| v.to_string()),
        after.total_tracks.map(|v| v.to_string()),
    );
    push_diff(
        &mut diffs,
        "Disc #",
        before.disc_number.map(|v| v.to_string()),
        after.disc_number.map(|v| v.to_string()),
    );
    push_diff(
        &mut diffs,
        "Total Discs",
        before.total_discs.map(|v| v.to_string()),
        after.total_discs.map(|v| v.to_string()),
    );
    push_diff(&mut diffs, "Composer", before.composer.clone(), after.composer.clone());
    push_diff(
        &mut diffs,
        "Conductor",
        before.conductor.clone(),
        after.conductor.clone(),
    );
    push_diff(
        &mut diffs,
        "Performer",
        before.performer.clone(),
        after.performer.clone(),
    );
    push_diff(
        &mut diffs,
        "Orchestra",
        before.orchestra.clone(),
        after.orchestra.clone(),
    );
    push_diff(&mut diffs, "Work", before.work.clone(), after.work.clone());
    push_diff(&mut diffs, "Movement", before.movement.clone(), after.movement.clone());
    push_diff(
        &mut diffs,
        "Disc Subtitle",
        before.disc_subtitle.clone(),
        after.disc_subtitle.clone(),
    );
    push_diff(&mut diffs, "Grouping", before.grouping.clone(), after.grouping.clone());
    push_diff(&mut diffs, "Label", before.label.clone(), after.label.clone());
    push_diff(
        &mut diffs,
        "Catalog #",
        before.catalog_number.clone(),
        after.catalog_number.clone(),
    );
    push_diff(&mut diffs, "Comment", before.comment.clone(), after.comment.clone());
    if before.compilation != after.compilation {
        push_diff(
            &mut diffs,
            "Compilation",
            Some(if before.compilation { "Yes" } else { "No" }.to_string()),
            Some(if after.compilation { "Yes" } else { "No" }.to_string()),
        );
    }

    for key in before
        .extra_tags
        .keys()
        .chain(after.extra_tags.keys())
        .collect::<std::collections::BTreeSet<_>>()
    {
        let b_val = before.extra_tags.get(key).map(|v| v.join("; "));
        let a_val = after.extra_tags.get(key).map(|v| v.join("; "));
        push_diff(&mut diffs, key, b_val, a_val);
    }

    diffs
}

fn push_diff(
    diffs: &mut Vec<TagFieldDiffDto>,
    field: &str,
    before: Option<String>,
    after: Option<String>,
) {
    if before != after {
        diffs.push(TagFieldDiffDto {
            field: field.to_string(),
            before,
            after,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;
    use tempfile::TempDir;

    fn empty_patch() -> TagPatchDto {
        let keep_s = || StringPatchDto {
            kind: PatchKindDto::Keep,
            value: None,
        };
        let keep_i = IntPatchDto {
            kind: PatchKindDto::Keep,
            value: None,
        };
        let keep_u = || UintPatchDto {
            kind: PatchKindDto::Keep,
            value: None,
        };
        TagPatchDto {
            title: keep_s(),
            artist: keep_s(),
            album_artist: keep_s(),
            album: keep_s(),
            genre: keep_s(),
            year: keep_i,
            date: keep_s(),
            track_number: keep_u(),
            total_tracks: keep_u(),
            disc_number: keep_u(),
            total_discs: keep_u(),
            composer: keep_s(),
            conductor: keep_s(),
            performer: keep_s(),
            orchestra: keep_s(),
            work: keep_s(),
            movement: keep_s(),
            disc_subtitle: keep_s(),
            grouping: keep_s(),
            label: keep_s(),
            catalog_number: keep_s(),
            comment: keep_s(),
            compilation: BoolPatchDto {
                kind: PatchKindDto::Keep,
                value: None,
            },
            lyrics: None,
        }
    }

    static TEST_SESSION_GUARD: Mutex<()> = Mutex::new(());

    #[test]
    fn frb_library_session_scan_query_preview_commit_and_rollback() {
        let _guard = TEST_SESSION_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        let lib_dir = TempDir::new().unwrap();
        let db_dir = TempDir::new().unwrap();
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tagdeck_core/tests/fixtures/padded.flac");
        fs::copy(fixture, lib_dir.path().join("01 - Spring.flac")).unwrap();

        let status = open_library(
            lib_dir.path().to_string_lossy().into_owned(),
            db_dir.path().join("library.sqlite").to_string_lossy().into_owned(),
            None,
        )
        .unwrap();
        assert_eq!(status.total_tracks, 0);

        let scan = scan_library_incremental(true).unwrap();
        assert_eq!(scan.added, 1);

        let page = query_tracks_page(TrackQueryDto {
            filters: vec![],
            search_fts: None,
            playlist_id: None,
            playlist_ids: None,
            include_staging: true,
            staging_only: false,
            duplicates_only: None,
            hygiene_filter: None,
            sort_by: TrackSortFieldDto::RelPath,
            sort_dir: SortDirectionDto::Asc,
            limit: 100,
            offset: 0,
        })
        .unwrap();
        assert_eq!(page.total_count, 1);
        let track_id = page.tracks[0].id;

        let mut patch = empty_patch();
        patch.composer = StringPatchDto {
            kind: PatchKindDto::Set,
            value: Some("Antonio Vivaldi".to_string()),
        };
        let preview =
            preview_tag_batch(vec![track_id], patch, "Set Composer".to_string()).unwrap();
        assert_eq!(preview.affected_tracks, 1);
        assert_eq!(preview.diffs[0].changes[0].field, "Composer");

        let commit = commit_tag_batch(preview.plan_id).unwrap();
        assert_eq!(commit.applied, 1);
        assert_eq!(commit.in_place_flac_writes, 1);

        let composers = query_browser_pane(
            BrowserDimensionDto::Composer,
            vec![],
            None,
            None,
            None,
            true,
            None,
        )
        .unwrap();
        assert_eq!(composers[0].value, "Antonio Vivaldi");

        let rb = rollback_journal_batch(commit.batch_id).unwrap();
        assert_eq!(rb.rolled_back, 1);
        let after_rb = get_tracks_by_ids(vec![track_id]).unwrap();
        assert_eq!(after_rb[0].composer, None);

        let lib_status = get_library_status().unwrap();
        assert_eq!(lib_status.total_tracks, 1);

        let mut bad_patch = empty_patch();
        bad_patch.year = IntPatchDto {
            kind: PatchKindDto::Set,
            value: None,
        };
        assert!(TagPatch::try_from(bad_patch).is_err());
    }

    #[test]
    fn frb_phase3_ingest_boxset_and_autofile_flow() {
        let _guard = TEST_SESSION_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        let lib_dir = TempDir::new().unwrap();
        let db_dir = TempDir::new().unwrap();
        let drop_dir = TempDir::new().unwrap();

        let src = drop_dir.path().join("Karajan Box");
        fs::create_dir_all(src.join("CD 1 - First")).unwrap();
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tagdeck_core/tests/fixtures/padded.flac");
        fs::copy(fixture, src.join("CD 1 - First/01.flac")).unwrap();

        open_library(
            lib_dir.path().to_string_lossy().into_owned(),
            db_dir.path().join("library.sqlite").to_string_lossy().into_owned(),
            None,
        )
        .unwrap();

        let ing = ingest_paths_to_staging(
            vec![src.to_string_lossy().into_owned()],
            None,
            None,
            false,
            vec![],
        )
        .unwrap();
        assert_eq!(ing.imported_count, 1);
        let pid = ing.playlist_id.unwrap();

        let page = query_tracks_page(TrackQueryDto {
            filters: vec![],
            search_fts: None,
            playlist_id: Some(pid),
            playlist_ids: None,
            include_staging: true,
            staging_only: false,
            duplicates_only: None,
            hygiene_filter: None,
            sort_by: TrackSortFieldDto::RelPath,
            sort_dir: SortDirectionDto::Asc,
            limit: 50,
            offset: 0,
        })
        .unwrap();
        let tid = page.tracks[0].id;

        let box_preview = preview_box_set_batch(BoxSetBatchRequestDto {
            box_title: "Complete Karajan".to_string(),
            grouping: Some("DG Box".to_string()),
            album_artist: Some("Herbert von Karajan".to_string()),
            composer: None,
            conductor: Some("Herbert von Karajan".to_string()),
            orchestra: None,
            genre: Some("Classical".to_string()),
            label: None,
            catalog_number: None,
            year: Some(1977),
            total_discs: 1,
            discs: vec![BoxSetDiscPlanDto {
                disc_number: 1,
                disc_subtitle: Some("First".to_string()),
                track_ids: vec![tid],
                set_total_tracks: true,
            }],
            description: "FRB Box Set".to_string(),
        })
        .unwrap();
        assert_eq!(box_preview.affected_tracks, 1);
        assert!(box_preview.blocking_issues.is_empty());
        commit_tag_batch(box_preview.plan_id).unwrap();

        let move_preview = preview_auto_file_batch(
            vec![tid],
            "FRB Auto-File".to_string(),
        )
        .unwrap();
        assert_eq!(move_preview.move_diffs.len(), 1);
        assert!(move_preview.move_diffs[0].leaves_staging);
        commit_tag_batch(move_preview.plan_id).unwrap();

        let st = get_library_status().unwrap();
        assert_eq!(st.staging_tracks, 0);
        assert_eq!(st.total_tracks, 1);
    }
}
