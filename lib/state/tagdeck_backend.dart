import 'dart:io';

import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart';
import 'package:tagdeck/src/rust/api/library.dart' as frb;

export 'package:tagdeck/src/rust/api/library.dart'
    show
        BatchCommitReportDto,
        BatchPlanPreviewDto,
        BatchRollbackReportDto,
        BoolPatchDto,
        BoxSetBatchRequestDto,
        BoxSetDiscPlanDto,
        BrowserBucketDto,
        BrowserDimensionDto,
        BrowserFilterDto,
        CloudFetchReleaseRequestDto,
        CloudProviderDto,
        CloudReleaseDetailDto,
        CloudReleaseSummaryDto,
        CloudSearchRequestDto,
        CloudTrackCandidateDto,
        CoverArtApplyReportDto,
        CoverArtCandidateDto,
        CoverArtModeDto,
        ExtraTagEntryDto,
        FfmpegStatusDto,
        FpcalcStatusDto,
        HygieneIssueKindDto,
        HygieneSummaryDto,
        IngestDuplicateMatchDto,
        IngestPrecheckReportDto,
        IngestReportDto,
        IntPatchDto,
        JournalBatchSummaryDto,
        LibraryStatusDto,
        LmsConfigDto,
        LmsServerStatusDto,
        LrcSidecarReportDto,
        LrcSidecarWriteDto,
        LyricsLookupResultDto,
        LyricsMatchStatusDto,
        M3u8ExportReportDto,
        PatchKindDto,
        PerTrackTagPatchDto,
        PermanentDeleteReportDto,
        PlannedMoveDiffDto,
        PlannedTrackDiffDto,
        PlaylistDto,
        ScanProgressDto,
        ScanReportDto,
        SortDirectionDto,
        StringPatchDto,
        TagFieldDiffDto,
        TagPatchDto,
        TrackCoverArtDto,
        TrackPageDto,
        TrackQueryDto,
        TrackRowDto,
        TrackSortFieldDto,
        UintPatchDto,
        VolumioConfigDto,
        VolumioPlaylistExportReportDto,
        VolumioRescanModeDto,
        VolumioSystemInfoDto;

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
    List<int>? playlistIds,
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

  Future<frb.IngestPrecheckReportDto> inspectIngestCandidates({
    required List<String> sourcePaths,
    String? ffmpegPath,
  });

  Future<frb.IngestReportDto> ingestPathsToStaging({
    required List<String> sourcePaths,
    String? playlistName,
    String? ffmpegPath,
    bool moveSources = false,
    List<String> skipSourcePaths = const <String>[],
  });

  Future<frb.IngestReportDto> scanWatchFolder({
    required String watchDir,
    String? ffmpegPath,
  });

  Future<frb.BatchPlanPreviewDto> previewAutoFileBatch({
    required List<int> trackIds,
    required String description,
  });

  Future<frb.BatchPlanPreviewDto> previewQuarantineDuplicatesBatch({
    required List<int> trackIds,
    required String description,
  });

  Future<frb.BatchPlanPreviewDto> previewRestoreDuplicatesBatch({
    required List<int> trackIds,
    required String description,
  });

  Future<int> emptyDuplicatesQuarantine();

  Future<frb.PermanentDeleteReportDto>
  permanentlyDeleteStagedOrQuarantinedTracks({required List<int> trackIds});

  Future<List<frb.LyricsLookupResultDto>> fetchTrackLyrics({
    required List<int> trackIds,
  });

  Future<frb.LrcSidecarReportDto> writeTrackLrcSidecars({
    required List<frb.LrcSidecarWriteDto> items,
  });

  Future<void> setKeepLibraryOrganized({required bool enabled});

  Future<frb.BatchPlanPreviewDto> previewBoxSetBatch({
    required frb.BoxSetBatchRequestDto request,
  });

  Future<frb.LibraryStatusDto> setServerLibraryRoot({
    String? serverLibraryRoot,
  });

  Future<frb.FpcalcStatusDto> detectFpcalc({String? customPath});

  Future<frb.FfmpegStatusDto> detectFfmpeg({String? customPath});

  Future<List<frb.CloudReleaseSummaryDto>> cloudSearchReleases({
    required frb.CloudSearchRequestDto request,
  });

  Future<frb.CloudReleaseDetailDto> cloudFetchRelease({
    required frb.CloudFetchReleaseRequestDto request,
  });

  Future<List<frb.CloudReleaseSummaryDto>> cloudIdentifyTrackAcoustid({
    required int trackId,
    required String acoustidApiKey,
    String? fpcalcPath,
  });

  Future<frb.BatchPlanPreviewDto> previewCloudMergeBatch({
    required List<frb.PerTrackTagPatchDto> items,
    required String description,
  });

  Future<List<frb.CoverArtCandidateDto>> fetchCoverArtCandidates({
    required frb.CloudProviderDto provider,
    required String releaseId,
    String? discogsToken,
  });

  Future<frb.CoverArtApplyReportDto> applyCoverArtFromUrl({
    required List<int> trackIds,
    required String imageUrl,
    required frb.CoverArtModeDto mode,
    String? discogsToken,
  });

  Future<frb.TrackCoverArtDto?> readTrackCoverArt({required int trackId});

  Future<frb.LmsServerStatusDto> lmsPing({required frb.LmsConfigDto config});

  Future<String> lmsTriggerRescan({
    required frb.LmsConfigDto config,
    required bool wipeCache,
  });

  Future<frb.M3u8ExportReportDto> exportPlaylistM3u8({
    required int playlistId,
    required String destPath,
    required bool useServerPaths,
  });

  Future<frb.M3u8ExportReportDto> exportTracksM3u8({
    required List<int> trackIds,
    required String destPath,
    required bool useServerPaths,
  });

  Future<frb.VolumioSystemInfoDto> volumioPing({
    required frb.VolumioConfigDto config,
  });

  Future<String> volumioTriggerRescan({
    required frb.VolumioConfigDto config,
    required frb.VolumioRescanModeDto mode,
  });

  Future<frb.VolumioPlaylistExportReportDto> exportPlaylistVolumio({
    required int playlistId,
    required String destPath,
    String? uriPrefix,
  });

  Future<frb.VolumioPlaylistExportReportDto> exportTracksVolumio({
    required List<int> trackIds,
    required String destPath,
    String? uriPrefix,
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
    List<int>? playlistIds,
    required bool includeStaging,
    frb.HygieneIssueKindDto? hygieneFilter,
  }) =>
      frb.queryBrowserPane(
        target: target,
        upstreamFilters: upstreamFilters,
        searchFts: searchFts,
        playlistId: playlistId,
        playlistIds:
            playlistIds == null ? null : Int64List.fromList(playlistIds),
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
  Future<frb.IngestPrecheckReportDto> inspectIngestCandidates({
    required List<String> sourcePaths,
    String? ffmpegPath,
  }) =>
      frb.inspectIngestCandidates(
        sourcePaths: sourcePaths,
        ffmpegPath: ffmpegPath,
      );

  @override
  Future<frb.IngestReportDto> ingestPathsToStaging({
    required List<String> sourcePaths,
    String? playlistName,
    String? ffmpegPath,
    bool moveSources = false,
    List<String> skipSourcePaths = const <String>[],
  }) =>
      frb.ingestPathsToStaging(
        sourcePaths: sourcePaths,
        playlistName: playlistName,
        ffmpegPath: ffmpegPath,
        moveSources: moveSources,
        skipSourcePaths: skipSourcePaths,
      );

  @override
  Future<frb.IngestReportDto> scanWatchFolder({
    required String watchDir,
    String? ffmpegPath,
  }) =>
      frb.scanWatchFolder(
        watchDir: watchDir,
        ffmpegPath: ffmpegPath,
      );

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
  Future<frb.BatchPlanPreviewDto> previewQuarantineDuplicatesBatch({
    required List<int> trackIds,
    required String description,
  }) =>
      frb.previewQuarantineDuplicatesBatch(
        trackIds: Int64List.fromList(trackIds),
        description: description,
      );

  @override
  Future<frb.BatchPlanPreviewDto> previewRestoreDuplicatesBatch({
    required List<int> trackIds,
    required String description,
  }) =>
      frb.previewRestoreDuplicatesBatch(
        trackIds: Int64List.fromList(trackIds),
        description: description,
      );

  @override
  Future<int> emptyDuplicatesQuarantine() async =>
      (await frb.emptyDuplicatesQuarantine()).toInt();

  @override
  Future<frb.PermanentDeleteReportDto>
  permanentlyDeleteStagedOrQuarantinedTracks({required List<int> trackIds}) =>
      frb.permanentlyDeleteStagedOrQuarantinedTracks(
        trackIds: Int64List.fromList(trackIds),
      );

  @override
  Future<List<frb.LyricsLookupResultDto>> fetchTrackLyrics({
    required List<int> trackIds,
  }) =>
      frb.fetchTrackLyrics(trackIds: Int64List.fromList(trackIds));

  @override
  Future<frb.LrcSidecarReportDto> writeTrackLrcSidecars({
    required List<frb.LrcSidecarWriteDto> items,
  }) =>
      frb.writeTrackLrcSidecars(items: items);

  @override
  Future<void> setKeepLibraryOrganized({required bool enabled}) =>
      frb.setKeepLibraryOrganized(enabled: enabled);

  @override
  Future<frb.BatchPlanPreviewDto> previewBoxSetBatch({
    required frb.BoxSetBatchRequestDto request,
  }) =>
      frb.previewBoxSetBatch(request: request);

  @override
  Future<frb.LibraryStatusDto> setServerLibraryRoot({
    String? serverLibraryRoot,
  }) =>
      frb.setServerLibraryRoot(serverLibraryRoot: serverLibraryRoot);

  @override
  Future<frb.FpcalcStatusDto> detectFpcalc({String? customPath}) =>
      frb.detectFpcalc(customPath: customPath);

  @override
  Future<frb.FfmpegStatusDto> detectFfmpeg({String? customPath}) =>
      frb.detectFfmpeg(customPath: customPath);

  @override
  Future<List<frb.CloudReleaseSummaryDto>> cloudSearchReleases({
    required frb.CloudSearchRequestDto request,
  }) =>
      frb.cloudSearchReleases(request: request);

  @override
  Future<frb.CloudReleaseDetailDto> cloudFetchRelease({
    required frb.CloudFetchReleaseRequestDto request,
  }) =>
      frb.cloudFetchRelease(request: request);

  @override
  Future<List<frb.CloudReleaseSummaryDto>> cloudIdentifyTrackAcoustid({
    required int trackId,
    required String acoustidApiKey,
    String? fpcalcPath,
  }) =>
      frb.cloudIdentifyTrackAcoustid(
        trackId: trackId,
        acoustidApiKey: acoustidApiKey,
        fpcalcPath: fpcalcPath,
      );

  @override
  Future<frb.BatchPlanPreviewDto> previewCloudMergeBatch({
    required List<frb.PerTrackTagPatchDto> items,
    required String description,
  }) =>
      frb.previewCloudMergeBatch(items: items, description: description);

  @override
  Future<List<frb.CoverArtCandidateDto>> fetchCoverArtCandidates({
    required frb.CloudProviderDto provider,
    required String releaseId,
    String? discogsToken,
  }) =>
      frb.fetchCoverArtCandidates(
        provider: provider,
        releaseId: releaseId,
        discogsToken: discogsToken,
      );

  @override
  Future<frb.CoverArtApplyReportDto> applyCoverArtFromUrl({
    required List<int> trackIds,
    required String imageUrl,
    required frb.CoverArtModeDto mode,
    String? discogsToken,
  }) =>
      frb.applyCoverArtFromUrl(
        trackIds: Int64List.fromList(trackIds),
        imageUrl: imageUrl,
        mode: mode,
        discogsToken: discogsToken,
      );

  @override
  Future<frb.TrackCoverArtDto?> readTrackCoverArt({required int trackId}) =>
      frb.readTrackCoverArt(trackId: trackId);

  @override
  Future<frb.LmsServerStatusDto> lmsPing({required frb.LmsConfigDto config}) =>
      frb.lmsPing(config: config);

  @override
  Future<String> lmsTriggerRescan({
    required frb.LmsConfigDto config,
    required bool wipeCache,
  }) =>
      frb.lmsTriggerRescan(config: config, wipeCache: wipeCache);

  @override
  Future<frb.M3u8ExportReportDto> exportPlaylistM3u8({
    required int playlistId,
    required String destPath,
    required bool useServerPaths,
  }) =>
      frb.exportPlaylistM3U8(
        playlistId: playlistId,
        destPath: destPath,
        useServerPaths: useServerPaths,
      );

  @override
  Future<frb.M3u8ExportReportDto> exportTracksM3u8({
    required List<int> trackIds,
    required String destPath,
    required bool useServerPaths,
  }) =>
      frb.exportTracksM3U8(
        trackIds: Int64List.fromList(trackIds),
        destPath: destPath,
        useServerPaths: useServerPaths,
      );

  @override
  Future<frb.VolumioSystemInfoDto> volumioPing({
    required frb.VolumioConfigDto config,
  }) =>
      frb.volumioPing(config: config);

  @override
  Future<String> volumioTriggerRescan({
    required frb.VolumioConfigDto config,
    required frb.VolumioRescanModeDto mode,
  }) =>
      frb.volumioTriggerRescan(config: config, mode: mode);

  @override
  Future<frb.VolumioPlaylistExportReportDto> exportPlaylistVolumio({
    required int playlistId,
    required String destPath,
    String? uriPrefix,
  }) =>
      frb.exportPlaylistVolumio(
        playlistId: playlistId,
        destPath: destPath,
        uriPrefix: uriPrefix,
      );

  @override
  Future<frb.VolumioPlaylistExportReportDto> exportTracksVolumio({
    required List<int> trackIds,
    required String destPath,
    String? uriPrefix,
  }) =>
      frb.exportTracksVolumio(
        trackIds: Int64List.fromList(trackIds),
        destPath: destPath,
        uriPrefix: uriPrefix,
      );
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
