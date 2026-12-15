pub mod cloud;
pub mod cue;
pub mod cue_split;
pub mod db;
pub mod error;
pub mod ingest;
pub mod journal;
pub mod lms;
pub mod model;
pub mod path_engine;
pub mod scanner;
pub mod tagging;
pub mod volumio;

pub use cloud::{
    CloudConfig, CloudProvider, CloudReleaseDetail, CloudReleaseSummary, CloudSearchQuery,
    CloudTrackCandidate, CoverArtApplyReport, CoverArtCandidate, CoverArtMode, FpcalcStatus,
    TrackCoverArt,
};
pub use cue::{
    parse_cue_file, parse_cue_str, resolve_cue_audio_file, CueFileEntry, CueSheet, CueTimestamp,
    CueTrack,
};
pub use cue_split::{
    carry_over_cover_art, detect_ffmpeg, split_cue_entry_to_dir, FfmpegStatus,
};
pub use db::{LibraryDb, PlaylistRecord, ScanIndexEntry, UpsertTrackInput};
pub use error::{Result, TagDeckError};
pub use ingest::{
    ingest_paths_to_staging, ingest_paths_to_staging_with_options, inspect_ingest_candidates,
    reject_overlapping_root, scan_watch_folder_to_staging,
    scan_watch_folder_to_staging_with_options, IngestDuplicateMatch, IngestError, IngestOptions,
    IngestPrecheckReport, IngestReport,
};
pub use journal::{
    append_auto_organize_moves, commit_plan, empty_duplicates_quarantine, list_journal_batches,
    permanently_delete_staged_or_quarantined_tracks, plan_auto_file_batch, plan_box_set_batch,
    plan_clean_whitespace_batch, plan_move_batch, plan_per_track_tag_batch,
    plan_quarantine_duplicates_batch, plan_restore_duplicates_batch, plan_tag_batch,
    plan_trim_whitespace_batch, rollback_batch, BatchCommitReport, BatchOperation, BatchPlan,
    BatchRollbackReport, BatchStatus, BoxSetBatchSpec, BoxSetDiscSpec, JournalBatchSummary,
    OpFailure, PermanentDeleteReport, PlannedMoveOp, PlannedTagOp,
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
pub use volumio::{
    export_tracks_to_volumio_playlist, format_volumio_uri, normalize_volumio_base_url,
    volumio_ping, volumio_push_playlist, volumio_trigger_rescan, VolumioConfig,
    VolumioPlaylistExportReport, VolumioRescanMode, VolumioSystemInfo,
};
