import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tagdeck/state/library_controller.dart';
import 'package:tagdeck/state/tagdeck_backend.dart';
import 'package:tagdeck/state/ui_prefs.dart';
import 'package:tagdeck/theme/tagdeck_theme.dart';
import 'package:tagdeck/widgets/integrations_dialog.dart';

class _VolumioFakeBackend implements TagDeckBackend {
  final List<TrackRowDto> tracks = <TrackRowDto>[
    TrackRowDto(
      id: 1,
      relPath: 'Vivaldi/Seasons/01.flac',
      inStaging: false,
      format: 'FLAC',
      durationMs: BigInt.from(205000),
      fileSize: BigInt.from(18000000),
      title: 'Spring',
      artist: 'Il Giardino Armonico',
      album: 'The Four Seasons',
      trackNumber: 1,
      discNumber: 1,
      compilation: false,
      hasArtwork: false,
      artworkCount: 0,
    ),
  ];

  bool volumioShouldFail = false;
  final List<VolumioRescanModeDto> rescanCalls = <VolumioRescanModeDto>[];
  VolumioConfigDto? lastConfig;
  String? lastExportedDest;
  String? lastExportedUriPrefix;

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
        totalTracks: BigInt.from(tracks.length),
        stagingTracks: BigInt.zero,
        duplicatesQuarantineTracks: BigInt.zero,
      );

  @override
  Future<LibraryStatusDto> getLibraryStatus() async => LibraryStatusDto(
        localLibraryRoot: '/tmp/lib',
        dbPath: '/tmp/lib.sqlite',
        totalTracks: BigInt.from(tracks.length),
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
      TrackPageDto(totalCount: BigInt.from(tracks.length), tracks: tracks);

  @override
  Future<List<TrackRowDto>> getTracksByIds({
    required List<int> trackIds,
  }) async =>
      tracks.where((t) => trackIds.contains(t.id)).toList();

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
  Future<BatchCommitReportDto> commitTagBatch({required String planId}) async =>
      BatchCommitReportDto(
        batchId: 'b-vol-1',
        status: 'committed',
        applied: BigInt.from(1),
        failed: BigInt.zero,
        inPlaceFlacWrites: BigInt.from(1),
        errors: const <String>[],
      );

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
  }) =>
      throw UnimplementedError();

  @override
  Future<IngestReportDto> scanWatchFolder({
    required String watchDir,
    String? ffmpegPath,
  }) =>
      throw UnimplementedError();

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
      const FpcalcStatusDto(
        available: false,
        message: 'not needed',
      );

  @override
  Future<FfmpegStatusDto> detectFfmpeg({String? customPath}) async =>
      const FfmpegStatusDto(
        available: false,
        message: 'not needed',
      );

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
  }) async {
    lastConfig = config;
    if (volumioShouldFail) {
      throw Exception('Volumio unreachable');
    }
    return VolumioSystemInfoDto(
      name: 'Living Room',
      systemVersion: '3.749',
      artists: BigInt.from(310),
      albums: BigInt.from(840),
      songs: BigInt.from(9200),
    );
  }

  @override
  Future<String> volumioTriggerRescan({
    required VolumioConfigDto config,
    required VolumioRescanModeDto mode,
  }) async {
    lastConfig = config;
    rescanCalls.add(mode);
    if (volumioShouldFail) {
      throw Exception('Volumio offline');
    }
    return 'Triggered Volumio ${mode == VolumioRescanModeDto.updateDb ? 'updateDb' : 'rescanDb'}';
  }

  @override
  Future<VolumioPlaylistExportReportDto> exportPlaylistVolumio({
    required int playlistId,
    required String destPath,
    String? uriPrefix,
  }) async {
    lastExportedDest = destPath;
    lastExportedUriPrefix = uriPrefix;
    return VolumioPlaylistExportReportDto(
      outputPath: destPath,
      trackCount: BigInt.from(tracks.length),
      pushedToServer: false,
    );
  }

  @override
  Future<VolumioPlaylistExportReportDto> exportTracksVolumio({
    required List<int> trackIds,
    required String destPath,
    String? uriPrefix,
  }) async {
    lastExportedDest = destPath;
    lastExportedUriPrefix = uriPrefix;
    return VolumioPlaylistExportReportDto(
      outputPath: destPath,
      trackCount: BigInt.from(trackIds.length),
      pushedToServer: false,
    );
  }
}

void main() {
  test('UiPrefs Volumio fields round-trip with safe defaults', () {
    final dir = Directory.systemTemp.createTempSync('tagdeck_volumio_prefs_');
    try {
      final path = '${dir.path}/ui_prefs.json';
      final prefs = UiPrefs(
        volumioUrl: 'http://volumio.local',
        volumioUriPrefix: 'mnt/NAS/Music',
        volumioAutoRescan: true,
      );
      saveUiPrefsSync(path, prefs);
      final loaded = loadUiPrefsSync(path);
      expect(loaded.volumioUrl, 'http://volumio.local');
      expect(loaded.volumioUriPrefix, 'mnt/NAS/Music');
      expect(loaded.volumioAutoRescan, isTrue);

      final defaults = UiPrefs();
      expect(defaults.volumioUrl, isNull);
      expect(defaults.volumioUriPrefix, isNull);
      expect(defaults.volumioAutoRescan, isFalse);
    } finally {
      dir.deleteSync(recursive: true);
    }
  });

  test('LibraryController commitPlan triggers non-blocking Volumio update when enabled', () async {
    final backend = _VolumioFakeBackend();
    final ctrl = LibraryController(backend: backend);
    addTearDown(ctrl.dispose);
    await ctrl.openCachedLibrary('/tmp/lib');
    await ctrl.updateIntegrationsSettings(
      lmsAutoRescan: false,
      volumioUrl: 'http://127.0.0.1:3000',
      volumioUriPrefix: 'mnt/NAS/Music',
      volumioAutoRescan: true,
      defaultCoverArtMode: CoverArtModeDto.sidecarFrontFile,
    );

    final rep1 = await ctrl.commitPlan('plan-ok');
    await Future<void>.delayed(const Duration(milliseconds: 20));
    expect(rep1, isNotNull);
    expect(backend.rescanCalls, <VolumioRescanModeDto>[
      VolumioRescanModeDto.updateDb,
    ]);
    expect(ctrl.errorMessage, isNull);
    expect(ctrl.statusBanner, contains('Volumio update triggered'));

    backend.volumioShouldFail = true;
    final rep2 = await ctrl.commitPlan('plan-fail');
    await Future<void>.delayed(const Duration(milliseconds: 20));
    expect(rep2, isNotNull);
    expect(backend.rescanCalls.length, 2);
    expect(ctrl.errorMessage, isNull);
    expect(ctrl.statusBanner, contains('Volumio update skipped'));
  });

  test('LibraryController exports Volumio playlist using controller prefix', () async {
    final backend = _VolumioFakeBackend();
    final ctrl = LibraryController(backend: backend);
    addTearDown(ctrl.dispose);
    await ctrl.openCachedLibrary('/tmp/lib');
    await ctrl.updateIntegrationsSettings(
      lmsAutoRescan: false,
      volumioUriPrefix: 'mnt/NAS/Music',
      defaultCoverArtMode: CoverArtModeDto.sidecarFrontFile,
    );

    final rep = await ctrl.exportTracksVolumio(
      trackIds: const <int>[1],
      destPath: '/tmp/favorites.json',
    );
    expect(rep, isNotNull);
    expect(rep!.outputPath, '/tmp/favorites.json');
    expect(backend.lastExportedUriPrefix, 'mnt/NAS/Music');
    expect(ctrl.statusBanner, contains('/tmp/favorites.json'));
  });

  testWidgets('IntegrationsDialog tests Volumio, triggers updates, and saves config', (tester) async {
    tester.view.physicalSize = const Size(1280, 900);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.reset);

    final backend = _VolumioFakeBackend();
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

    final urlField = find.byKey(const ValueKey('volumio-url-field'));
    final prefixField = find.byKey(const ValueKey('volumio-uri-prefix-field'));

    await tester.ensureVisible(urlField);
    await tester.enterText(urlField, 'http://volumio.local');
    await tester.ensureVisible(prefixField);
    await tester.enterText(prefixField, '/mnt/NAS/Classical/');
    await tester.pumpAndSettle();

    expect(
      find.text('Example Volumio URI: mnt/NAS/Classical/Artist/Album/01 - Track.flac'),
      findsOneWidget,
    );

    final testBtn = find.byKey(const ValueKey('volumio-test-btn'));
    await tester.ensureVisible(testBtn);
    await tester.tap(testBtn);
    await tester.pumpAndSettle();
    expect(find.textContaining('Living Room 3.749'), findsOneWidget);
    expect(find.textContaining('9200 songs, 840 albums'), findsOneWidget);

    final updateBtn = find.byKey(const ValueKey('volumio-update-btn'));
    await tester.ensureVisible(updateBtn);
    await tester.tap(updateBtn);
    await tester.pumpAndSettle();
    expect(find.text('Triggered Volumio updateDb'), findsOneWidget);

    final rescanBtn = find.byKey(const ValueKey('volumio-rescan-btn'));
    await tester.ensureVisible(rescanBtn);
    await tester.tap(rescanBtn);
    await tester.pumpAndSettle();
    expect(find.text('Triggered Volumio rescanDb'), findsOneWidget);
    expect(backend.rescanCalls, <VolumioRescanModeDto>[
      VolumioRescanModeDto.updateDb,
      VolumioRescanModeDto.rescanDb,
    ]);

    final autoSwitch = find.byKey(const ValueKey('volumio-auto-rescan-switch'));
    await tester.ensureVisible(autoSwitch);
    await tester.tap(autoSwitch);
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(const ValueKey('integrations-save-btn')));
    await tester.pumpAndSettle();

    expect(ctrl.volumioUrl, 'http://volumio.local');
    expect(ctrl.volumioUriPrefix, '/mnt/NAS/Classical/');
    expect(ctrl.volumioAutoRescan, isTrue);
  });
}
