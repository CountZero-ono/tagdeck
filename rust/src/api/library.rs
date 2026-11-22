use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use tagdeck_core::{
    commit_plan, ingest_paths_to_staging as core_ingest_paths_to_staging,
    list_journal_batches as core_list_journal_batches, plan_auto_file_batch, plan_box_set_batch,
    plan_clean_whitespace_batch, plan_tag_batch, rollback_batch, scan_library,
    scan_watch_folder_to_staging as core_scan_watch_folder, BatchOperation, BatchPlan,
    BoxSetBatchSpec, BoxSetDiscSpec, BrowserDimension, BrowserFilter, FieldPatch, HygieneIssueKind,
    HygieneSummary, LibraryConfig, LibraryDb, SanitizeOptions, ScanOptions, ScanProgress,
    SortDirection, TagPatch, TagWriteOptions, TrackMetadata, TrackQuery, TrackRecord,
    TrackSortField,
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
    pub include_staging: bool,
    pub staging_only: bool,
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
            include_staging: q.include_staging,
            staging_only: q.staging_only,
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
}

impl TryFrom<TagPatchDto> for TagPatch {
    type Error = String;

    fn try_from(p: TagPatchDto) -> Result<Self, String> {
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
            extra_set: BTreeMap::new(),
            extra_remove: Vec::new(),
        })
    }
}

#[derive(Debug, Clone)]
pub struct LibraryStatusDto {
    pub local_library_root: String,
    pub db_path: String,
    pub server_library_root: Option<String>,
    pub total_tracks: u64,
    pub staging_tracks: u64,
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

    Ok(LibraryStatusDto {
        local_library_root: session.config.local_library_root.to_string_lossy().into_owned(),
        db_path: session.db_path.clone(),
        server_library_root: session.config.server_library_root.clone(),
        total_tracks,
        staging_tracks,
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
        let buckets = session
            .db
            .query_browser_pane(
                target.into(),
                &core_filters,
                search_fts.as_deref(),
                playlist_id,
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
                diffs.push(PlannedTrackDiffDto {
                    track_id: t.track_id,
                    rel_path: t.rel_path.clone(),
                    changes: compute_metadata_diff(&t.before, &t.after),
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
        let plan = plan_tag_batch(
            &session.db,
            &session.config,
            &track_ids,
            &core_patch,
            description,
        )
        .map_err(|e| e.to_string())?;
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
        let plan = plan_clean_whitespace_batch(
            &session.db,
            &session.config,
            &resolved_ids,
            collapse_double_spaces,
            description,
        )
        .map_err(|e| e.to_string())?;
        Ok(cache_and_build_preview(session, plan))
    })
}

pub fn ingest_paths_to_staging(
    source_paths: Vec<String>,
    playlist_name: Option<String>,
) -> Result<IngestReportDto, String> {
    with_session(|session| {
        let paths: Vec<PathBuf> = source_paths
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .collect();
        let rep = core_ingest_paths_to_staging(
            &mut session.db,
            &session.config,
            &paths,
            playlist_name.as_deref(),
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

pub fn scan_watch_folder(watch_dir: String) -> Result<IngestReportDto, String> {
    with_session(|session| {
        let trimmed = watch_dir.trim();
        if trimmed.is_empty() {
            return Err("Watch folder path cannot be empty".to_string());
        }
        let rep = core_scan_watch_folder(
            &mut session.db,
            &session.config,
            &PathBuf::from(trimmed),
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
        let plan =
            plan_box_set_batch(&session.db, &session.config, &spec).map_err(|e| e.to_string())?;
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
        }
    }

    #[test]
    fn frb_library_session_scan_query_preview_commit_and_rollback() {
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
            include_staging: true,
            staging_only: false,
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
        )
        .unwrap();
        assert_eq!(ing.imported_count, 1);
        let pid = ing.playlist_id.unwrap();

        let page = query_tracks_page(TrackQueryDto {
            filters: vec![],
            search_fts: None,
            playlist_id: Some(pid),
            include_staging: true,
            staging_only: false,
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
