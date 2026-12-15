import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tagdeck/state/library_controller.dart';
import 'package:tagdeck/state/tagdeck_backend.dart';
import 'package:tagdeck/state/ui_prefs.dart';
import 'package:tagdeck/theme/tagdeck_theme.dart';
import 'package:tagdeck/widgets/integrations_dialog.dart';

class _CueFfmpegFakeBackend implements TagDeckBackend {
  String? lastFfmpegPathQueried;
  String? lastIngestFfmpegPath;
  bool shouldReturnIngestError = false;

  @override
  Future<LibraryStatusDto> openLibrary({
    required String localLibraryRoot,
    required String dbPath,
    String? serverLibraryRoot,
  }) async =>
      LibraryStatusDto(
        localLibraryRoot: localLibraryRoot,
        dbPath: dbPath,
        serverLibraryRoot: serverLibraryRoot,
        totalTracks: BigInt.zero,
        stagingTracks: BigInt.zero,
        duplicatesQuarantineTracks: BigInt.zero,
      );

  @override
  Future<LibraryStatusDto> getLibraryStatus() async => LibraryStatusDto(
        localLibraryRoot: '/tmp/lib',
        dbPath: '/tmp/lib.sqlite',
        totalTracks: BigInt.zero,
        stagingTracks: BigInt.zero,
        duplicatesQuarantineTracks: BigInt.zero,
      );

  @override
  Future<LibraryStatusDto> setServerLibraryRoot({
    String? serverLibraryRoot,
  }) async =>
      getLibraryStatus();

  @override
  Future<ScanReportDto> scanLibraryIncremental({
    required bool includeStaging,
  }) async =>
      throw UnimplementedError();

  @override
  ScanProgressDto getScanProgress() => throw UnimplementedError();

  @override
  Future<List<BrowserBucketDto>> queryBrowserPane({
    required BrowserDimensionDto target,
    required List<BrowserFilterDto> upstreamFilters,
    String? searchFts,
    int? playlistId,
    List<int>? playlistIds,
    required bool includeStaging,
    HygieneIssueKindDto? hygieneFilter,
  }) async =>
      const <BrowserBucketDto>[];

  @override
  Future<HygieneSummaryDto> queryHygieneSummary({
    required bool includeStaging,
  }) async =>
      HygieneSummaryDto(
        leadingTrailingWhitespace: BigInt.zero,
        doubleSpaces: BigInt.zero,
        duplicateArtistVariants: BigInt.zero,
        sameAlbumDuplicates: BigInt.zero,
        crossAlbumDuplicates: BigInt.zero,
        missingTitle: BigInt.zero,
        missingArtist: BigInt.zero,
        missingGenre: BigInt.zero,
        missingTrackNumber: BigInt.zero,
        missingYear: BigInt.zero,
      );

  @override
  Future<TrackPageDto> queryTracksPage({required TrackQueryDto query}) async =>
      TrackPageDto(totalCount: BigInt.zero, tracks: const <TrackRowDto>[]);

  @override
  Future<List<TrackRowDto>> getTracksByIds({
    required List<int> trackIds,
  }) async =>
      const <TrackRowDto>[];

  @override
  Future<BatchPlanPreviewDto> previewTagBatch({
    required List<int> trackIds,
    required TagPatchDto patch,
    required String description,
  }) =>
      throw UnimplementedError();

  @override
  Future<BatchPlanPreviewDto> previewTrimWhitespaceBatch({
    List<int>? trackIds,
    bool collapseDoubleSpaces = false,
    required String description,
  }) =>
      throw UnimplementedError();

  @override
  Future<BatchCommitReportDto> commitTagBatch({required String planId}) =>
      throw UnimplementedError();

  @override
  Future<void> discardTagPlan({required String planId}) async {}

  @override
  Future<BatchRollbackReportDto> rollbackJournalBatch({
    required String batchId,
  }) =>
      throw UnimplementedError();

  @override
  Future<List<JournalBatchSummaryDto>> listJournalBatches({
    required int limit,
  }) async =>
      const <JournalBatchSummaryDto>[];

  @override
  Future<List<PlaylistDto>> listPlaylists() async => const <PlaylistDto>[];

  @override
  Future<PlaylistDto> createPlaylist({
    required String name,
    required bool isStaging,
  }) =>
      throw UnimplementedError();

  @override
  Future<void> deletePlaylist({required int playlistId}) async {}

  @override
  Future<IngestReportDto> ingestPathsToStaging({
    required List<String> sourcePaths,
    String? playlistName,
    String? ffmpegPath,
    bool moveSources = false,
    List<String> skipSourcePaths = const <String>[],
  }) async {
    lastIngestFfmpegPath = ffmpegPath;
    if (shouldReturnIngestError) {
      return IngestReportDto(
        importedCount: BigInt.zero,
        skippedCount: BigInt.zero,
        errorCount: BigInt.one,
        firstErrors: const <String>['album.cue: ffmpeg not found'],
      );
    }
    return IngestReportDto(
      playlistId: 1,
      playlistName: playlistName ?? 'Staged CUE',
      stagingRelDir: '.tagdeck_staging/Staged CUE',
      importedCount: BigInt.from(2),
      skippedCount: BigInt.zero,
      errorCount: BigInt.zero,
      firstErrors: const <String>[],
    );
  }

  @override
  Future<IngestReportDto> scanWatchFolder({
    required String watchDir,
    String? ffmpegPath,
  }) async {
    lastIngestFfmpegPath = ffmpegPath;
    return IngestReportDto(
      importedCount: BigInt.zero,
      skippedCount: BigInt.zero,
      errorCount: BigInt.zero,
      firstErrors: const <String>[],
    );
  }

  @override
  Future<BatchPlanPreviewDto> previewAutoFileBatch({
    required List<int> trackIds,
    required String description,
  }) =>
      throw UnimplementedError();

  @override
  Future<BatchPlanPreviewDto> previewQuarantineDuplicatesBatch({
    required List<int> trackIds,
    required String description,
  }) =>
      throw UnimplementedError();

  @override
  Future<BatchPlanPreviewDto> previewRestoreDuplicatesBatch({
    required List<int> trackIds,
    required String description,
  }) =>
      throw UnimplementedError();

  @override
  Future<int> emptyDuplicatesQuarantine() async => 0;

  @override
  Future<PermanentDeleteReportDto> permanentlyDeleteStagedOrQuarantinedTracks({
    required List<int> trackIds,
  }) async =>
      PermanentDeleteReportDto(
        deletedCount: BigInt.from(trackIds.length),
        missingOnDisk: BigInt.zero,
        prunedPlaylists: BigInt.zero,
      );

  @override
  Future<IngestPrecheckReportDto> inspectIngestCandidates({
    required List<String> sourcePaths,
    String? ffmpegPath,
  }) async =>
      IngestPrecheckReportDto(
        totalCandidates: BigInt.zero,
        newCandidates: BigInt.zero,
        duplicateMatches: const <IngestDuplicateMatchDto>[],
        matchingFolders: const <String>[],
      );

  @override
  Future<List<LyricsLookupResultDto>> fetchTrackLyrics({
    required List<int> trackIds,
  }) async =>
      const <LyricsLookupResultDto>[];

  @override
  Future<LrcSidecarReportDto> writeTrackLrcSidecars({
    required List<LrcSidecarWriteDto> items,
  }) async =>
      LrcSidecarReportDto(
        writtenCount: BigInt.zero,
        failedCount: BigInt.zero,
        errors: const <String>[],
      );

  @override
  Future<void> setKeepLibraryOrganized({required bool enabled}) async {}

  @override
  Future<BatchPlanPreviewDto> previewBoxSetBatch({
    required BoxSetBatchRequestDto request,
  }) =>
      throw UnimplementedError();

  @override
  Future<FpcalcStatusDto> detectFpcalc({String? customPath}) async =>
      const FpcalcStatusDto(available: false, message: 'unavailable');

  @override
  Future<FfmpegStatusDto> detectFfmpeg({String? customPath}) async {
    lastFfmpegPathQueried = customPath;
    if (customPath == '/bad/ffmpeg') {
      return const FfmpegStatusDto(
        available: false,
        message: 'Configured ffmpeg path not executable: /bad/ffmpeg',
      );
    }
    return FfmpegStatusDto(
      available: true,
      resolvedPath: customPath ?? '/usr/bin/ffmpeg',
      version: 'ffmpeg version n9.1',
      message: 'ffmpeg ready',
    );
  }

  @override
  Future<List<CloudReleaseSummaryDto>> cloudSearchReleases({
    required CloudSearchRequestDto request,
  }) =>
      throw UnimplementedError();

  @override
  Future<CloudReleaseDetailDto> cloudFetchRelease({
    required CloudFetchReleaseRequestDto request,
  }) =>
      throw UnimplementedError();

  @override
  Future<List<CloudReleaseSummaryDto>> cloudIdentifyTrackAcoustid({
    required int trackId,
    required String acoustidApiKey,
    String? fpcalcPath,
  }) =>
      throw UnimplementedError();

  @override
  Future<BatchPlanPreviewDto> previewCloudMergeBatch({
    required List<PerTrackTagPatchDto> items,
    required String description,
  }) =>
      throw UnimplementedError();

  @override
  Future<List<CoverArtCandidateDto>> fetchCoverArtCandidates({
    required CloudProviderDto provider,
    required String releaseId,
    String? discogsToken,
  }) =>
      throw UnimplementedError();

  @override
  Future<CoverArtApplyReportDto> applyCoverArtFromUrl({
    required List<int> trackIds,
    required String imageUrl,
    required CoverArtModeDto mode,
    String? discogsToken,
  }) =>
      throw UnimplementedError();

  @override
  Future<TrackCoverArtDto?> readTrackCoverArt({required int trackId}) async =>
      null;

  @override
  Future<LmsServerStatusDto> lmsPing({required LmsConfigDto config}) =>
      throw UnimplementedError();

  @override
  Future<String> lmsTriggerRescan({
    required LmsConfigDto config,
    required bool wipeCache,
  }) =>
      throw UnimplementedError();

  @override
  Future<M3u8ExportReportDto> exportPlaylistM3u8({
    required int playlistId,
    required String destPath,
    required bool useServerPaths,
  }) =>
      throw UnimplementedError();

  @override
  Future<M3u8ExportReportDto> exportTracksM3u8({
    required List<int> trackIds,
    required String destPath,
    required bool useServerPaths,
  }) =>
      throw UnimplementedError();

  @override
  Future<VolumioSystemInfoDto> volumioPing({
    required VolumioConfigDto config,
  }) =>
      throw UnimplementedError();

  @override
  Future<String> volumioTriggerRescan({
    required VolumioConfigDto config,
    required VolumioRescanModeDto mode,
  }) =>
      throw UnimplementedError();

  @override
  Future<VolumioPlaylistExportReportDto> exportPlaylistVolumio({
    required int playlistId,
    required String destPath,
    String? uriPrefix,
  }) =>
      throw UnimplementedError();

  @override
  Future<VolumioPlaylistExportReportDto> exportTracksVolumio({
    required List<int> trackIds,
    required String destPath,
    String? uriPrefix,
  }) =>
      throw UnimplementedError();
}

void main() {
  test('UiPrefs round-trips ffmpegPath with null default', () {
    final dir = Directory.systemTemp.createTempSync('tagdeck_ffmpeg_prefs_');
    try {
      final path = '${dir.path}/ui_prefs.json';
      final prefs = UiPrefs(ffmpegPath: '/opt/bin/ffmpeg');
      saveUiPrefsSync(path, prefs);
      final loaded = loadUiPrefsSync(path);
      expect(loaded.ffmpegPath, '/opt/bin/ffmpeg');

      expect(UiPrefs().ffmpegPath, isNull);
    } finally {
      dir.deleteSync(recursive: true);
    }
  });

  test('LibraryController forwards ffmpegPath on ingest and surfaces ingest errors', () async {
    final backend = _CueFfmpegFakeBackend();
    final ctrl = LibraryController(backend: backend);
    addTearDown(ctrl.dispose);
    await ctrl.openCachedLibrary('/tmp/lib');
    await ctrl.updateIntegrationsSettings(
      lmsAutoRescan: false,
      ffmpegPath: '/custom/ffmpeg',
      defaultCoverArtMode: CoverArtModeDto.sidecarFrontFile,
    );

    final rep = await ctrl.ingestPathsToStaging(const <String>['/tmp/cue_album']);
    expect(rep, isNotNull);
    expect(backend.lastIngestFfmpegPath, '/custom/ffmpeg');
    expect(ctrl.errorMessage, isNull);

    backend.shouldReturnIngestError = true;
    await ctrl.ingestPathsToStaging(const <String>['/tmp/cue_album']);
    expect(ctrl.errorMessage, 'album.cue: ffmpeg not found');
  });

  testWidgets('IntegrationsDialog detects ffmpeg, edits ffmpegPath, and saves', (tester) async {
    tester.view.physicalSize = const Size(1280, 900);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.reset);

    final backend = _CueFfmpegFakeBackend();
    final ctrl = LibraryController(backend: backend);
    addTearDown(ctrl.dispose);
    await ctrl.openCachedLibrary('/tmp/lib');

    await tester.pumpWidget(
      MaterialApp(
        theme: TagDeckTheme.dark(),
        home: Scaffold(
          body: Builder(
            builder: (ctx) => TextButton(
              onPressed: () => showDialog<bool>(
                context: ctx,
                builder: (_) => IntegrationsDialog(controller: ctrl),
              ),
              child: const Text('OpenSettings'),
            ),
          ),
        ),
      ),
    );

    await tester.tap(find.text('OpenSettings'));
    await tester.pumpAndSettle();

    expect(
      find.text('Detected: /usr/bin/ffmpeg (ffmpeg version n9.1)'),
      findsOneWidget,
    );

    final ffField = find.byKey(const ValueKey('ffmpeg-path-field'));
    await tester.ensureVisible(ffField);
    await tester.enterText(ffField, '/bad/ffmpeg');
    await tester.pumpAndSettle();
    expect(
      find.text('Configured ffmpeg path not executable: /bad/ffmpeg'),
      findsOneWidget,
    );

    await tester.enterText(ffField, '/usr/local/bin/ffmpeg');
    await tester.pumpAndSettle();
    expect(backend.lastFfmpegPathQueried, '/usr/local/bin/ffmpeg');

    await tester.tap(find.byKey(const ValueKey('integrations-save-btn')));
    await tester.pumpAndSettle();
    expect(ctrl.ffmpegPath, '/usr/local/bin/ffmpeg');
  });
}
