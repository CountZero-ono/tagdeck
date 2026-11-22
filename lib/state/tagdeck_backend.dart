import 'dart:io';

import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart';
import 'package:tagdeck/src/rust/api/library.dart' as frb;

export 'package:tagdeck/src/rust/api/library.dart'
    show
        BatchCommitReportDto,
        BatchPlanPreviewDto,
        BatchRollbackReportDto,
        BoxSetBatchRequestDto,
        BoxSetDiscPlanDto,
        BrowserBucketDto,
        BrowserDimensionDto,
        BrowserFilterDto,
        HygieneIssueKindDto,
        HygieneSummaryDto,
        IngestReportDto,
        IntPatchDto,
        JournalBatchSummaryDto,
        LibraryStatusDto,
        PatchKindDto,
        PlannedMoveDiffDto,
        PlannedTrackDiffDto,
        PlaylistDto,
        ScanProgressDto,
        ScanReportDto,
        SortDirectionDto,
        StringPatchDto,
        TagFieldDiffDto,
        TagPatchDto,
        TrackPageDto,
        TrackQueryDto,
        TrackRowDto,
        TrackSortFieldDto,
        UintPatchDto;

abstract class TagDeckBackend {
  Future<frb.LibraryStatusDto> openLibrary({
    required String localLibraryRoot,
    required String dbPath,
    String? serverLibraryRoot,
  });

  Future<frb.LibraryStatusDto> getLibraryStatus();

  Future<frb.ScanReportDto> scanLibraryIncremental({
    required bool includeStaging,
  });

  frb.ScanProgressDto getScanProgress();

  Future<List<frb.BrowserBucketDto>> queryBrowserPane({
    required frb.BrowserDimensionDto target,
    required List<frb.BrowserFilterDto> upstreamFilters,
    String? searchFts,
    int? playlistId,
    required bool includeStaging,
    frb.HygieneIssueKindDto? hygieneFilter,
  });

  Future<frb.HygieneSummaryDto> queryHygieneSummary({
    required bool includeStaging,
  });

  Future<frb.TrackPageDto> queryTracksPage({
    required frb.TrackQueryDto query,
  });

  Future<List<frb.TrackRowDto>> getTracksByIds({
    required List<int> trackIds,
  });

  Future<frb.BatchPlanPreviewDto> previewTagBatch({
    required List<int> trackIds,
    required frb.TagPatchDto patch,
    required String description,
  });

  Future<frb.BatchPlanPreviewDto> previewTrimWhitespaceBatch({
    List<int>? trackIds,
    bool collapseDoubleSpaces = false,
    required String description,
  });

  Future<frb.BatchCommitReportDto> commitTagBatch({
    required String planId,
  });

  Future<void> discardTagPlan({
    required String planId,
  });

  Future<frb.BatchRollbackReportDto> rollbackJournalBatch({
    required String batchId,
  });

  Future<List<frb.JournalBatchSummaryDto>> listJournalBatches({
    required int limit,
  });

  Future<List<frb.PlaylistDto>> listPlaylists();

  Future<frb.PlaylistDto> createPlaylist({
    required String name,
    required bool isStaging,
  });

  Future<void> deletePlaylist({
    required int playlistId,
  });

  Future<frb.IngestReportDto> ingestPathsToStaging({
    required List<String> sourcePaths,
    String? playlistName,
  });

  Future<frb.IngestReportDto> scanWatchFolder({
    required String watchDir,
  });

  Future<frb.BatchPlanPreviewDto> previewAutoFileBatch({
    required List<int> trackIds,
    required String description,
  });

  Future<frb.BatchPlanPreviewDto> previewBoxSetBatch({
    required frb.BoxSetBatchRequestDto request,
  });
}

class FrbTagDeckBackend implements TagDeckBackend {
  const FrbTagDeckBackend();

  @override
  Future<frb.LibraryStatusDto> openLibrary({
    required String localLibraryRoot,
    required String dbPath,
    String? serverLibraryRoot,
  }) =>
      frb.openLibrary(
        localLibraryRoot: localLibraryRoot,
        dbPath: dbPath,
        serverLibraryRoot: serverLibraryRoot,
      );

  @override
  Future<frb.LibraryStatusDto> getLibraryStatus() => frb.getLibraryStatus();

  @override
  Future<frb.ScanReportDto> scanLibraryIncremental({
    required bool includeStaging,
  }) =>
      frb.scanLibraryIncremental(includeStaging: includeStaging);

  @override
  frb.ScanProgressDto getScanProgress() => frb.getScanProgress();

  @override
  Future<List<frb.BrowserBucketDto>> queryBrowserPane({
    required frb.BrowserDimensionDto target,
    required List<frb.BrowserFilterDto> upstreamFilters,
    String? searchFts,
    int? playlistId,
    required bool includeStaging,
    frb.HygieneIssueKindDto? hygieneFilter,
  }) =>
      frb.queryBrowserPane(
        target: target,
        upstreamFilters: upstreamFilters,
        searchFts: searchFts,
        playlistId: playlistId,
        includeStaging: includeStaging,
        hygieneFilter: hygieneFilter,
      );

  @override
  Future<frb.HygieneSummaryDto> queryHygieneSummary({
    required bool includeStaging,
  }) =>
      frb.queryHygieneSummary(includeStaging: includeStaging);

  @override
  Future<frb.TrackPageDto> queryTracksPage({
    required frb.TrackQueryDto query,
  }) =>
      frb.queryTracksPage(query: query);

  @override
  Future<List<frb.TrackRowDto>> getTracksByIds({
    required List<int> trackIds,
  }) =>
      frb.getTracksByIds(trackIds: Int64List.fromList(trackIds));

  @override
  Future<frb.BatchPlanPreviewDto> previewTagBatch({
    required List<int> trackIds,
    required frb.TagPatchDto patch,
    required String description,
  }) =>
      frb.previewTagBatch(
        trackIds: Int64List.fromList(trackIds),
        patch: patch,
        description: description,
      );

  @override
  Future<frb.BatchPlanPreviewDto> previewTrimWhitespaceBatch({
    List<int>? trackIds,
    bool collapseDoubleSpaces = false,
    required String description,
  }) =>
      frb.previewTrimWhitespaceBatch(
        trackIds: trackIds == null ? null : Int64List.fromList(trackIds),
        collapseDoubleSpaces: collapseDoubleSpaces,
        description: description,
      );

  @override
  Future<frb.BatchCommitReportDto> commitTagBatch({required String planId}) =>
      frb.commitTagBatch(planId: planId);

  @override
  Future<void> discardTagPlan({required String planId}) =>
      frb.discardTagPlan(planId: planId);

  @override
  Future<frb.BatchRollbackReportDto> rollbackJournalBatch({
    required String batchId,
  }) =>
      frb.rollbackJournalBatch(batchId: batchId);

  @override
  Future<List<frb.JournalBatchSummaryDto>> listJournalBatches({
    required int limit,
  }) =>
      frb.listJournalBatches(limit: limit);

  @override
  Future<List<frb.PlaylistDto>> listPlaylists() => frb.listPlaylists();

  @override
  Future<frb.PlaylistDto> createPlaylist({
    required String name,
    required bool isStaging,
  }) =>
      frb.createPlaylist(name: name, isStaging: isStaging);

  @override
  Future<void> deletePlaylist({required int playlistId}) =>
      frb.deletePlaylist(playlistId: playlistId);

  @override
  Future<frb.IngestReportDto> ingestPathsToStaging({
    required List<String> sourcePaths,
    String? playlistName,
  }) =>
      frb.ingestPathsToStaging(
        sourcePaths: sourcePaths,
        playlistName: playlistName,
      );

  @override
  Future<frb.IngestReportDto> scanWatchFolder({
    required String watchDir,
  }) =>
      frb.scanWatchFolder(watchDir: watchDir);

  @override
  Future<frb.BatchPlanPreviewDto> previewAutoFileBatch({
    required List<int> trackIds,
    required String description,
  }) =>
      frb.previewAutoFileBatch(
        trackIds: Int64List.fromList(trackIds),
        description: description,
      );

  @override
  Future<frb.BatchPlanPreviewDto> previewBoxSetBatch({
    required frb.BoxSetBatchRequestDto request,
  }) =>
      frb.previewBoxSetBatch(request: request);
}

/// Resolves the local-SSD SQLite index path strictly in OS user app-data
/// (never on SMB/NAS shares).
String resolveLocalDbPath({
  Map<String, String>? environment,
  bool? isWindows,
  bool? isMacOS,
}) {
  final env = environment ?? Platform.environment;
  final win = isWindows ?? Platform.isWindows;
  final mac = isMacOS ?? Platform.isMacOS;

  if (win) {
    final base = env['LOCALAPPDATA'] ?? env['USERPROFILE'] ?? '.';
    final cleanBase = base.endsWith('\\') ? base.substring(0, base.length - 1) : base;
    return '$cleanBase\\TagDeck\\library.sqlite';
  }
  if (mac) {
    final home = env['HOME'] ?? '.';
    final cleanHome = home.endsWith('/') ? home.substring(0, home.length - 1) : home;
    return '$cleanHome/Library/Application Support/TagDeck/library.sqlite';
  }
  final xdg = env['XDG_DATA_HOME'];
  if (xdg != null && xdg.trim().isNotEmpty) {
    final clean = xdg.endsWith('/') ? xdg.substring(0, xdg.length - 1) : xdg;
    return '$clean/tagdeck/library.sqlite';
  }
  final home = env['HOME'] ?? '.';
  final cleanHome = home.endsWith('/') ? home.substring(0, home.length - 1) : home;
  return '$cleanHome/.local/share/tagdeck/library.sqlite';
}
