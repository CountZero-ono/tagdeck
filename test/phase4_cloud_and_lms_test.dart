import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tagdeck/state/cloud_merge_model.dart';
import 'package:tagdeck/state/library_controller.dart';
import 'package:tagdeck/state/tagdeck_backend.dart';
import 'package:tagdeck/state/ui_prefs.dart';
import 'package:tagdeck/theme/tagdeck_theme.dart';
import 'package:tagdeck/widgets/cloud_tag_dialog.dart';
import 'package:tagdeck/widgets/cover_art_dialog.dart';
import 'package:tagdeck/widgets/integrations_dialog.dart';

class _Phase4FakeBackend implements TagDeckBackend {
  final List<TrackRowDto> tracks = <TrackRowDto>[
    TrackRowDto(
      id: 1,
      relPath: 'Vivaldi/Seasons/01.flac',
      inStaging: false,
      format: 'FLAC',
      durationMs: BigInt.from(205000),
      fileSize: BigInt.from(18000000),
      title: 'Spring Old',
      artist: 'Il Giardino Armonico',
      album: 'The Four Seasons',
      trackNumber: 1,
      discNumber: 1,
      composer: 'A. Vivaldi (Curated)',
      conductor: null,
      compilation: false,
      hasArtwork: false,
      artworkCount: 0,
    ),
    TrackRowDto(
      id: 2,
      relPath: 'Vivaldi/Seasons/02.flac',
      inStaging: false,
      format: 'FLAC',
      durationMs: BigInt.from(195000),
      fileSize: BigInt.from(17000000),
      title: 'Summer Old',
      artist: 'Il Giardino Armonico',
      album: 'The Four Seasons',
      trackNumber: 2,
      discNumber: 1,
      composer: 'A. Vivaldi (Curated)',
      conductor: null,
      compilation: false,
      hasArtwork: false,
      artworkCount: 0,
    ),
  ];

  bool lmsShouldFail = false;
  int lmsRescanCalls = 0;
  String? updatedServerRoot;
  CoverArtModeDto? lastAppliedCoverMode;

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
        serverLibraryRoot: updatedServerRoot,
        totalTracks: BigInt.from(tracks.length),
        stagingTracks: BigInt.zero,
        duplicatesQuarantineTracks: BigInt.zero,
      );

  @override
  Future<LibraryStatusDto> setServerLibraryRoot({
    String? serverLibraryRoot,
  }) async {
    updatedServerRoot = serverLibraryRoot;
    return getLibraryStatus();
  }

  @override
  Future<ScanReportDto> scanLibraryIncremental({
    required bool includeStaging,
  }) async =>
      ScanReportDto(
        scannedFiles: BigInt.from(2),
        added: BigInt.zero,
        updated: BigInt.zero,
        unchanged: BigInt.from(2),
        removed: BigInt.zero,
        filesOpened: BigInt.zero,
        errorCount: BigInt.zero,
        firstErrors: const <String>[],
        elapsedMs: BigInt.from(1),
      );

  @override
  ScanProgressDto getScanProgress() => ScanProgressDto(
        active: false,
        phase: 'done',
        discovered: BigInt.zero,
        totalToRead: BigInt.zero,
        processed: BigInt.zero,
        unchanged: BigInt.zero,
        added: BigInt.zero,
        updated: BigInt.zero,
        elapsedMs: BigInt.zero,
      );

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
        batchId: 'b-p4',
        status: 'committed',
        applied: BigInt.from(2),
        failed: BigInt.zero,
        inPlaceFlacWrites: BigInt.from(2),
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
        available: true,
        resolvedPath: '/usr/bin/fpcalc',
        version: '1.5.1',
        message: 'ready',
      );

  @override
  Future<FfmpegStatusDto> detectFfmpeg({String? customPath}) async =>
      const FfmpegStatusDto(
        available: true,
        resolvedPath: '/usr/bin/ffmpeg',
        version: 'ffmpeg version n9.1',
        message: 'ffmpeg ready',
      );

  @override
  Future<List<CloudReleaseSummaryDto>> cloudSearchReleases({
    required CloudSearchRequestDto request,
  }) async =>
      const <CloudReleaseSummaryDto>[
        CloudReleaseSummaryDto(
          provider: CloudProviderDto.musicBrainz,
          releaseId: 'mb-rel-1',
          title: 'The Four Seasons',
          artist: 'Il Giardino Armonico',
          date: '1994',
          country: 'DE',
          label: 'Teldec',
          catalogNumber: '4509-97671-2',
          discCount: 1,
          trackCount: 2,
          score: 99,
        ),
      ];

  @override
  Future<CloudReleaseDetailDto> cloudFetchRelease({
    required CloudFetchReleaseRequestDto request,
  }) async =>
      const CloudReleaseDetailDto(
        provider: CloudProviderDto.musicBrainz,
        releaseId: 'mb-rel-1',
        title: 'The Four Seasons',
        albumArtist: 'Il Giardino Armonico',
        date: '1994-05-01',
        year: 1994,
        genre: 'Classical',
        label: 'Teldec',
        catalogNumber: '4509-97671-2',
        totalDiscs: 1,
        country: 'DE',
        releaseMbid: 'mb-rel-1',
        artistMbid: 'mb-art-1',
        tracks: <CloudTrackCandidateDto>[
          CloudTrackCandidateDto(
            discNumber: 1,
            trackNumber: 1,
            totalTracksOnDisc: 2,
            discSubtitle: 'Concerti Op. 8',
            title: 'Spring: I. Allegro',
            artist: 'Il Giardino Armonico',
            composer: 'Antonio Vivaldi',
            conductor: 'Giovanni Antonini',
            orchestra: 'Il Giardino Armonico',
            work: 'Le quattro stagioni',
            recordingMbid: 'mb-rec-1',
          ),
          CloudTrackCandidateDto(
            discNumber: 1,
            trackNumber: 2,
            totalTracksOnDisc: 2,
            discSubtitle: 'Concerti Op. 8',
            title: 'Summer: I. Allegro non molto',
            artist: 'Il Giardino Armonico',
            composer: 'Antonio Vivaldi',
            conductor: 'Giovanni Antonini',
            orchestra: 'Il Giardino Armonico',
            work: 'Le quattro stagioni',
            recordingMbid: 'mb-rec-2',
          ),
        ],
        coverArtUrls: <CoverArtCandidateDto>[],
      );

  @override
  Future<List<CloudReleaseSummaryDto>> cloudIdentifyTrackAcoustid({
    required int trackId,
    required String acoustidApiKey,
    String? fpcalcPath,
  }) async =>
      const <CloudReleaseSummaryDto>[];

  @override
  Future<BatchPlanPreviewDto> previewCloudMergeBatch({
    required List<PerTrackTagPatchDto> items,
    required String description,
  }) async =>
      BatchPlanPreviewDto(
        planId: 'cloud-plan-1',
        description: description,
        affectedTracks: BigInt.from(items.length),
        diffs: const <PlannedTrackDiffDto>[],
        moveDiffs: const <PlannedMoveDiffDto>[],
        warnings: const <String>[],
        blockingIssues: const <String>[],
      );

  @override
  Future<List<CoverArtCandidateDto>> fetchCoverArtCandidates({
    required CloudProviderDto provider,
    required String releaseId,
    String? discogsToken,
  }) async =>
      const <CoverArtCandidateDto>[
        CoverArtCandidateDto(
          provider: CloudProviderDto.musicBrainz,
          imageUrl: 'http://127.0.0.1:9999/front.jpg',
          thumbnailUrl: null,
          isFront: true,
          types: <String>['Front'],
        ),
      ];

  @override
  Future<CoverArtApplyReportDto> applyCoverArtFromUrl({
    required List<int> trackIds,
    required String imageUrl,
    required CoverArtModeDto mode,
    String? discogsToken,
  }) async {
    lastAppliedCoverMode = mode;
    return CoverArtApplyReportDto(
      mode: mode,
      filesWritten: BigInt.one,
      tracksUpdated: mode == CoverArtModeDto.embedInAudio
          ? BigInt.from(trackIds.length)
          : BigInt.zero,
      inPlaceFlacWrites: BigInt.zero,
      outputPaths: const <String>['/tmp/lib/Vivaldi/Seasons/front.jpg'],
    );
  }

  @override
  Future<TrackCoverArtDto?> readTrackCoverArt({required int trackId}) async =>
      null;

  @override
  Future<LmsServerStatusDto> lmsPing({required LmsConfigDto config}) async =>
      const LmsServerStatusDto(
        version: '9.0.1',
        totalSongs: null,
        totalAlbums: null,
        totalArtists: null,
        rescanning: false,
      );

  @override
  Future<String> lmsTriggerRescan({
    required LmsConfigDto config,
    required bool wipeCache,
  }) async {
    lmsRescanCalls++;
    if (lmsShouldFail) {
      throw Exception('LMS offline');
    }
    return 'Triggered LMS rescan';
  }

  @override
  Future<M3u8ExportReportDto> exportPlaylistM3u8({
    required int playlistId,
    required String destPath,
    required bool useServerPaths,
  }) async =>
      M3u8ExportReportDto(
        outputPath: destPath,
        trackCount: BigInt.from(2),
        usedServerPaths: useServerPaths,
      );

  @override
  Future<M3u8ExportReportDto> exportTracksM3u8({
    required List<int> trackIds,
    required String destPath,
    required bool useServerPaths,
  }) async =>
      M3u8ExportReportDto(
        outputPath: destPath,
        trackCount: BigInt.from(trackIds.length),
        usedServerPaths: useServerPaths,
      );

  @override
  Future<VolumioSystemInfoDto> volumioPing({
    required VolumioConfigDto config,
  }) async =>
      VolumioSystemInfoDto(
        name: 'Volumio Test',
        systemVersion: '3.749',
        artists: BigInt.from(100),
        albums: BigInt.from(200),
        songs: BigInt.from(2000),
      );

  @override
  Future<String> volumioTriggerRescan({
    required VolumioConfigDto config,
    required VolumioRescanModeDto mode,
  }) async =>
      'Triggered Volumio ${mode == VolumioRescanModeDto.updateDb ? 'updateDb' : 'rescanDb'}';

  @override
  Future<VolumioPlaylistExportReportDto> exportPlaylistVolumio({
    required int playlistId,
    required String destPath,
    String? uriPrefix,
  }) async =>
      VolumioPlaylistExportReportDto(
        outputPath: destPath,
        trackCount: BigInt.from(2),
        pushedToServer: false,
      );

  @override
  Future<VolumioPlaylistExportReportDto> exportTracksVolumio({
    required List<int> trackIds,
    required String destPath,
    String? uriPrefix,
  }) async =>
      VolumioPlaylistExportReportDto(
        outputPath: destPath,
        trackCount: BigInt.from(trackIds.length),
        pushedToServer: false,
      );
}

void main() {
  test('CloudMergeModel protects non-empty classical tags while filling empty ones', () async {
    final backend = _Phase4FakeBackend();
    final detail = await backend.cloudFetchRelease(
      request: const CloudFetchReleaseRequestDto(
        provider: CloudProviderDto.musicBrainz,
        releaseId: 'mb-rel-1',
      ),
    );
    final model = CloudMergeModel(
      localTracks: backend.tracks,
      release: detail,
    );

    // Track 1 has curated composer 'A. Vivaldi (Curated)' -> protected (kept)!
    expect(model.isProtectedLocalKept(0, CloudMergeField.composer), isTrue);
    expect(model.rows[0].checkedFields.contains(CloudMergeField.composer), isFalse);

    // Track 1 has empty conductor -> filled!
    expect(model.rows[0].checkedFields.contains(CloudMergeField.conductor), isTrue);
    // Title differs -> updated!
    expect(model.rows[0].checkedFields.contains(CloudMergeField.title), isTrue);

    final patches = model.buildPerTrackPatches(includeProviderIds: true);
    expect(patches.length, 2);
    expect(patches[0].patch.composer.kind, PatchKindDto.keep);
    expect(patches[0].patch.conductor.kind, PatchKindDto.set_);
    expect(patches[0].patch.conductor.value, 'Giovanni Antonini');
    expect(patches[0].patch.title.value, 'Spring: I. Allegro');
    expect(
      patches[0].extraSet.any(
        (e) => e.key == 'MUSICBRAINZ_ALBUMID' && e.values.first == 'mb-rel-1',
      ),
      isTrue,
    );
    expect(
      patches[0].extraSet.any(
        (e) => e.key == 'MUSICBRAINZ_TRACKID' && e.values.first == 'mb-rec-1',
      ),
      isTrue,
    );

    // Explicit selectAll allows overwriting composer if user chooses
    model.applyPreset(CloudMergePreset.selectAll);
    expect(model.rows[0].checkedFields.contains(CloudMergeField.composer), isTrue);
    expect(model.isProtectedLocalKept(0, CloudMergeField.composer), isFalse);
  });

  test('UiPrefs Phase 4 fields round-trip with safe defaults', () {
    final dir = Directory.systemTemp.createTempSync('tagdeck_p4_prefs_');
    try {
      final path = '${dir.path}/ui_prefs.json';
      final prefs = UiPrefs(
        serverLibraryRoot: '/srv/music',
        lmsUrl: 'http://lms.local:9000',
        lmsUsername: 'fuad',
        lmsPassword: 'pw',
        lmsAutoRescan: true,
        discogsToken: 'dtok',
        acoustidApiKey: 'akey',
        fpcalcPath: '/usr/bin/fpcalc',
        defaultCoverArtMode: CoverArtModeDto.embedInAudio,
      );
      saveUiPrefsSync(path, prefs);
      final loaded = loadUiPrefsSync(path);
      expect(loaded.serverLibraryRoot, '/srv/music');
      expect(loaded.lmsUrl, 'http://lms.local:9000');
      expect(loaded.lmsUsername, 'fuad');
      expect(loaded.lmsPassword, 'pw');
      expect(loaded.lmsAutoRescan, isTrue);
      expect(loaded.discogsToken, 'dtok');
      expect(loaded.acoustidApiKey, 'akey');
      expect(loaded.fpcalcPath, '/usr/bin/fpcalc');
      expect(loaded.defaultCoverArtMode, CoverArtModeDto.embedInAudio);

      final defaults = UiPrefs();
      expect(defaults.lmsAutoRescan, isFalse);
      expect(defaults.defaultCoverArtMode, CoverArtModeDto.sidecarFrontFile);
    } finally {
      dir.deleteSync(recursive: true);
    }
  });

  test('LibraryController commitPlan triggers non-blocking LMS rescan when enabled', () async {
    final backend = _Phase4FakeBackend();
    final ctrl = LibraryController(backend: backend);
    await ctrl.openCachedLibrary('/tmp/lib');
    await ctrl.updateIntegrationsSettings(
      serverLibraryRoot: '/srv/music',
      lmsUrl: 'http://127.0.0.1:9000',
      lmsAutoRescan: true,
      defaultCoverArtMode: CoverArtModeDto.sidecarFrontFile,
    );

    backend.lmsShouldFail = true;
    final rep = await ctrl.commitPlan('plan-1');
    await Future<void>.delayed(const Duration(milliseconds: 20));
    expect(rep, isNotNull);
    expect(backend.lmsRescanCalls, 1);
    expect(ctrl.errorMessage, isNull);
    expect(ctrl.statusBanner, contains('LMS rescan skipped'));
  });

  testWidgets('CloudTagDialog searches, opens diff-merge with protected badge, and returns patches', (tester) async {
    tester.view.physicalSize = const Size(1280, 800);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.reset);

    final backend = _Phase4FakeBackend();
    final ctrl = LibraryController(backend: backend);
    List<PerTrackTagPatchDto>? returned;

    await tester.pumpWidget(
      MaterialApp(
        theme: TagDeckTheme.dark(),
        home: Scaffold(
          body: Builder(
            builder: (ctx) => TextButton(
              onPressed: () async {
                returned = await showDialog<List<PerTrackTagPatchDto>>(
                  context: ctx,
                  builder: (_) =>
                      CloudTagDialog(controller: ctrl, tracks: backend.tracks),
                );
              },
              child: const Text('OpenCloud'),
            ),
          ),
        ),
      ),
    );

    await tester.tap(find.text('OpenCloud'));
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(const ValueKey('cloud-search-btn')));
    await tester.pumpAndSettle();
    expect(find.textContaining('The Four Seasons'), findsWidgets);

    await tester.tap(find.textContaining('The Four Seasons').last);
    await tester.pumpAndSettle();
    expect(find.textContaining('Protected: A. Vivaldi (Curated)'), findsWidgets);

    await tester.tap(find.byKey(const ValueKey('cloud-preview-merge-btn')));
    await tester.pumpAndSettle();
    expect(returned, isNotNull);
    expect(returned!.length, 2);
  });

  testWidgets('CoverArtDialog defaults to Save front.jpg and applies candidate', (tester) async {
    tester.view.physicalSize = const Size(1280, 800);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.reset);

    final backend = _Phase4FakeBackend();
    final ctrl = LibraryController(backend: backend);
    await ctrl.openCachedLibrary('/tmp/lib');

    await tester.pumpWidget(
      MaterialApp(
        theme: TagDeckTheme.dark(),
        home: Scaffold(
          body: Builder(
            builder: (ctx) => TextButton(
              onPressed: () => showDialog<CoverArtApplyReportDto>(
                context: ctx,
                builder: (_) =>
                    CoverArtDialog(controller: ctrl, tracks: backend.tracks),
              ),
              child: const Text('OpenArt'),
            ),
          ),
        ),
      ),
    );

    await tester.tap(find.text('OpenArt'));
    await tester.pumpAndSettle();
    await tester.enterText(find.byType(TextField).at(2), 'mb-rel-1');
    await tester.tap(find.text('Load Art'));
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(const ValueKey('cover-art-apply-btn')));
    await tester.pumpAndSettle();
    expect(backend.lastAppliedCoverMode, CoverArtModeDto.sidecarFrontFile);
  });

  testWidgets('IntegrationsDialog tests LMS connection and saves server_library_root', (tester) async {
    tester.view.physicalSize = const Size(1280, 800);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.reset);

    final backend = _Phase4FakeBackend();
    final ctrl = LibraryController(backend: backend);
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

    await tester.enterText(find.byType(TextField).at(0), '/srv/music');
    await tester.enterText(find.byType(TextField).at(1), 'http://lms.local:9000');
    await tester.tap(find.byKey(const ValueKey('lms-test-btn')));
    await tester.pumpAndSettle();
    expect(find.textContaining('LMS 9.0.1'), findsOneWidget);

    await tester.tap(find.byKey(const ValueKey('integrations-save-btn')));
    await tester.pumpAndSettle();
    expect(ctrl.serverLibraryRoot, '/srv/music');
    expect(backend.updatedServerRoot, '/srv/music');
  });
}
