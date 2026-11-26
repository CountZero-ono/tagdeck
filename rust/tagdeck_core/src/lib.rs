pub mod cloud;
pub mod db;
pub mod error;
pub mod ingest;
pub mod journal;
pub mod lms;
pub mod model;
pub mod path_engine;
pub mod scanner;
pub mod tagging;

pub use cloud::{
    CloudConfig, CloudProvider, CloudReleaseDetail, CloudReleaseSummary, CloudSearchQuery,
    CloudTrackCandidate, CoverArtApplyReport, CoverArtCandidate, CoverArtMode, FpcalcStatus,
    TrackCoverArt,
};
pub use db::{LibraryDb, PlaylistRecord, ScanIndexEntry, UpsertTrackInput};
pub use error::{Result, TagDeckError};
pub use ingest::{
    ingest_paths_to_staging, reject_overlapping_root, scan_watch_folder_to_staging, IngestError,
    IngestReport,
};
pub use journal::{
    commit_plan, list_journal_batches, plan_auto_file_batch, plan_box_set_batch,
    plan_clean_whitespace_batch, plan_move_batch, plan_per_track_tag_batch, plan_tag_batch,
    plan_trim_whitespace_batch, rollback_batch, BatchCommitReport, BatchOperation, BatchPlan,
    BatchRollbackReport, BatchStatus, BoxSetBatchSpec, BoxSetDiscSpec, JournalBatchSummary,
    OpFailure, PlannedMoveOp, PlannedTagOp,
};
pub use lms::{
    export_tracks_to_m3u8, lms_ping, lms_trigger_rescan, LmsConfig, LmsRescanMode, LmsServerStatus,
    M3u8ExportReport,
};
pub use model::{
    AudioFormat, AudioProperties, BrowserBucket, BrowserDimension, BrowserFilter, FieldPatch,
    HygieneIssueKind, HygieneSummary, SortDirection, TagPatch, TrackMetadata, TrackQuery,
    TrackRecord, TrackSortField,
};
pub use path_engine::{
    is_case_only_rename, normalize_nfc, render_auto_file_rel_path, safe_rename,
    sanitize_component, to_server_m3u8_path, CollisionPolicy, LibraryConfig, RenameOutcome,
    SanitizeOptions, DEFAULT_STAGING_DIR,
};
pub use scanner::{scan_library, ScanError, ScanOptions, ScanProgress, ScanReport};
pub use tagging::{is_supported_audio_extension, read_track, write_track_patch, TagWriteOptions, TagWriteOutcome};
