import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tagdeck/main.dart';
import 'package:tagdeck/state/box_set_model.dart';
import 'package:tagdeck/state/library_controller.dart';
import 'package:tagdeck/state/tagdeck_backend.dart';
import 'package:tagdeck/state/ui_prefs.dart';
import 'package:tagdeck/widgets/box_set_wizard_dialog.dart';
import 'package:tagdeck/widgets/dry_run_preview_dialog.dart';

class _Phase3FakeBackend implements TagDeckBackend {
  final List<TrackRowDto> tracks = <TrackRowDto>[
    TrackRowDto(
      id: 101,
      relPath: '.tagdeck_staging/MahlerBox/CD 10 - Das Lied/01.flac',
      inStaging: true,
      format: 'FLAC',
      durationMs: BigInt.from(310000),
      fileSize: BigInt.from(30000000),
      title: 'Das Trinklied',
      artist: 'Berliner Philharmoniker',
      composer: 'Gustav Mahler',
      trackNumber: 1,
      compilation: false,
      hasArtwork: false,
      artworkCount: 0,
    ),
    TrackRowDto(
      id: 102,
      relPath: '.tagdeck_staging/MahlerBox/CD 2 - Symphony No. 2/01.flac',
      inStaging: true,
      format: 'FLAC',
      durationMs: BigInt.from(400000),
      fileSize: BigInt.from(36000000),
      title: 'Allegro maestoso',
      artist: 'Berliner Philharmoniker',
      composer: 'Gustav Mahler',
      trackNumber: 1,
      compilation: false,
      hasArtwork: false,
      artworkCount: 0,
    ),
  ];

  BoxSetBatchRequestDto? lastBoxSetRequest;
  String? lastCommittedPlanId;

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
        stagingTracks: BigInt.from(tracks.length),
        duplicatesQuarantineTracks: BigInt.zero,
      );

  @override
  Future<LibraryStatusDto> getLibraryStatus() async => LibraryStatusDto(
        localLibraryRoot: '/tmp/fake_lib',
        dbPath: '/tmp/fake.sqlite',
        totalTracks: BigInt.from(tracks.length),
        stagingTracks: BigInt.from(tracks.length),
        duplicatesQuarantineTracks: BigInt.zero,
      );

  @override
  Future<ScanReportDto> scanLibraryIncremental({
    required bool includeStaging,
  }) async =>
      ScanReportDto(
        scannedFiles: BigInt.from(tracks.length),
        added: BigInt.from(tracks.length),
        updated: BigInt.zero,
        unchanged: BigInt.zero,
        removed: BigInt.zero,
        filesOpened: BigInt.from(tracks.length),
        errorCount: BigInt.zero,
        firstErrors: const <String>[],
        elapsedMs: BigInt.from(2),
      );

  @override
  ScanProgressDto getScanProgress() => ScanProgressDto(
        active: false,
        phase: 'done',
        discovered: BigInt.from(tracks.length),
        totalToRead: BigInt.zero,
        processed: BigInt.zero,
        unchanged: BigInt.from(tracks.length),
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
  Future<BatchPlanPreviewDto> previewBoxSetBatch({
    required BoxSetBatchRequestDto request,
  }) async {
    lastBoxSetRequest = request;
    return BatchPlanPreviewDto(
      planId: 'boxset-plan-1',
      description: request.description,
      affectedTracks: BigInt.from(tracks.length),
      diffs: <PlannedTrackDiffDto>[
        PlannedTrackDiffDto(
          trackId: 102,
          relPath: tracks[1].relPath,
          changes: <TagFieldDiffDto>[
            TagFieldDiffDto(
              field: 'Album',
              before: null,
              after: request.boxTitle,
            ),
          ],
        ),
      ],
      moveDiffs: const <PlannedMoveDiffDto>[],
      warnings: const <String>[],
      blockingIssues: const <String>[],
    );
  }

  @override
  Future<BatchCommitReportDto> commitTagBatch({required String planId}) async {
    lastCommittedPlanId = planId;
    return BatchCommitReportDto(
      batchId: 'batch-p3',
      status: 'committed',
      applied: BigInt.from(tracks.length),
      failed: BigInt.zero,
      inPlaceFlacWrites: BigInt.from(tracks.length),
      errors: const <String>[],
    );
  }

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
  Future<List<PlaylistDto>> listPlaylists() async => <PlaylistDto>[
        PlaylistDto(
          id: 7,
          name: 'MahlerBox',
          isStaging: true,
          trackCount: BigInt.from(tracks.length),
        ),
      ];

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
  Future<LibraryStatusDto> setServerLibraryRoot({
    String? serverLibraryRoot,
  }) =>
      throw UnimplementedError();

  @override
  Future<FpcalcStatusDto> detectFpcalc({String? customPath}) async =>
      const FpcalcStatusDto(
        available: false,
        message: 'unavailable',
      );

  @override
  Future<FfmpegStatusDto> detectFfmpeg({String? customPath}) async =>
      const FfmpegStatusDto(
        available: false,
        message: 'unavailable',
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
  test('BoxSetDraft sorts folders naturally (CD 2 < CD 10) and strips disc prefixes', () {
    final rows = _Phase3FakeBackend().tracks;
    final draft = BoxSetDraft.fromTracks(rows);

    expect(draft.discs.length, 2);
    expect(draft.discs[0].discNumber, 1);
    expect(draft.discs[0].sourceFolder, 'CD 2 - Symphony No. 2');
    expect(draft.discs[0].subtitle, 'Symphony No. 2');
    expect(draft.discs[1].discNumber, 2);
    expect(draft.discs[1].sourceFolder, 'CD 10 - Das Lied');
    expect(draft.discs[1].subtitle, 'Das Lied');
    expect(draft.composer, 'Gustav Mahler');
    expect(draft.boxTitle, 'MahlerBox');
    expect(draft.validate(), isNull);
  });

  test('UiPrefs round-trips stagingWatchFolder and watchFolderAutoPoll', () {
    final prefs = UiPrefs(
      stagingWatchFolder: '/home/tester/IncomingMusic',
      watchFolderAutoPoll: true,
    );
    final decoded = UiPrefs.fromJson(prefs.toJson());
    expect(decoded.stagingWatchFolder, '/home/tester/IncomingMusic');
    expect(decoded.watchFolderAutoPoll, isTrue);
  });

  testWidgets('DryRunPreviewDialog displays move diffs and blocks commit on collisions', (
    WidgetTester tester,
  ) async {
    final blockedPreview = BatchPlanPreviewDto(
      planId: 'move-1',
      description: 'Auto-file Staging tracks',
      affectedTracks: BigInt.from(1),
      diffs: const <PlannedTrackDiffDto>[],
      moveDiffs: <PlannedMoveDiffDto>[
        PlannedMoveDiffDto(
          trackId: 1,
          fromRelPath: '.tagdeck_staging/Box/01.flac',
          toRelPath: 'Artist/Box/1-01 - Aria.flac',
          caseOnly: false,
          leavesStaging: true,
        ),
      ],
      warnings: const <String>[],
      blockingIssues: const <String>[
        'Target already exists on disk: .tagdeck_staging/Box/02.flac -> Artist/Box/1-02.flac',
      ],
    );

    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(body: DryRunPreviewDialog(preview: blockedPreview)),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.text('MOVE'), findsOneWidget);
    expect(find.text('LEAVES STAGING'), findsOneWidget);
    expect(find.textContaining('Blocked'), findsOneWidget);

    final commitBtn = tester.widget<FilledButton>(
      find.widgetWithText(FilledButton, 'Commit Moves'),
    );
    expect(commitBtn.onPressed, isNull);
  });

  testWidgets('BoxSetWizardDialog previews and commits box set plan from staging view', (
    WidgetTester tester,
  ) async {
    tester.view.physicalSize = const Size(1440, 900);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.reset);

    final backend = _Phase3FakeBackend();
    final controller = LibraryController(
      backend: backend,
      dbPathResolver: () => '/tmp/tagdeck_p3_test.sqlite',
    );
    addTearDown(controller.dispose);

    await tester.pumpWidget(
      MaterialApp(home: TagDeckWorkspace(controller: controller)),
    );
    await controller.openCachedLibrary('/tmp/fake_lib');
    await controller.setViewSource(LibraryViewSource.staging);
    await tester.pumpAndSettle();

    expect(find.byKey(const ValueKey('staging-boxset-btn')), findsOneWidget);
    await tester.tap(find.byKey(const ValueKey('staging-boxset-btn')));
    await tester.pumpAndSettle();

    expect(find.byType(BoxSetWizardDialog), findsOneWidget);
    await tester.enterText(
      find.byKey(const ValueKey('boxset-title')),
      'Mahler: Complete Edition',
    );
    await tester.pumpAndSettle();

    await tester.tap(find.byKey(const ValueKey('boxset-preview-btn')));
    await tester.pumpAndSettle();

    expect(find.byType(DryRunPreviewDialog), findsOneWidget);
    await tester.tap(find.text('Commit Changes'));
    await tester.pumpAndSettle();

    expect(backend.lastBoxSetRequest?.boxTitle, 'Mahler: Complete Edition');
    expect(backend.lastBoxSetRequest?.discs.length, 2);
    expect(backend.lastCommittedPlanId, 'boxset-plan-1');
  });

  test('stripBoxTitlePrefix and deriveSubtitlesFromAlbums strip repeated box prefix', () {
    expect(
      stripBoxTitlePrefix(
        'The Complete Sony Recordings - Johann Sebastian Bach: Brandenburg Concertos',
        'The Complete Sony Recordings',
      ),
      'Johann Sebastian Bach: Brandenburg Concertos',
    );
    expect(
      stripBoxTitlePrefix(
        'The Complete Sony Recordings',
        'The Complete Sony Recordings',
      ),
      '',
    );
    expect(
      stripBoxTitlePrefix(
        'Brandenburg Concertos',
        'The Complete Sony Recordings',
      ),
      'Brandenburg Concertos',
    );

    final tracks = <TrackRowDto>[
      TrackRowDto(
        id: 1,
        relPath: 'Bach/The Complete Sony Recordings - Bach/01.flac',
        inStaging: false,
        format: 'FLAC',
        durationMs: BigInt.from(200000),
        fileSize: BigInt.from(10000000),
        title: 'Allegro',
        artist: 'Tafelmusik',
        album: 'The Complete Sony Recordings - J.S. Bach: Brandenburg Concertos',
        discNumber: 1,
        trackNumber: 1,
        compilation: false,
        hasArtwork: false,
        artworkCount: 0,
      ),
      TrackRowDto(
        id: 2,
        relPath: 'Handel/The Complete Sony Recordings - Handel/01.flac',
        inStaging: false,
        format: 'FLAC',
        durationMs: BigInt.from(210000),
        fileSize: BigInt.from(11000000),
        title: 'Overture',
        artist: 'Tafelmusik',
        album: 'The Complete Sony Recordings - Handel: Water Music',
        discNumber: 2,
        trackNumber: 1,
        compilation: false,
        hasArtwork: false,
        artworkCount: 0,
      ),
    ];

    final draft = BoxSetDraft.fromTracks(tracks);
    draft.boxTitle = 'The Complete Sony Recordings';
    draft.deriveSubtitlesFromAlbums();

    expect(draft.discs[0].subtitle, 'J.S. Bach: Brandenburg Concertos');
    expect(draft.discs[1].subtitle, 'Handel: Water Music');
  });

  test('BoxSetDraft groups by folder when a disc has discNumber 0 and strips trailing CD markers', () {
    TrackRowDto makeTrack(int id, String folder, int? discNum, String title) {
      return TrackRowDto(
        id: id,
        relPath: 'Dexter Gordon/$folder/01 $title.flac',
        inStaging: false,
        format: 'FLAC',
        durationMs: BigInt.from(240000),
        fileSize: BigInt.from(15000000),
        title: title,
        artist: 'Dexter Gordon',
        albumArtist: 'Dexter Gordon',
        album: 'Milestones of a Jazz Legend',
        discNumber: discNum,
        trackNumber: 1,
        compilation: false,
        hasArtwork: false,
        artworkCount: 0,
      );
    }

    final tracks = <TrackRowDto>[
      makeTrack(1, 'Milestones of a Jazz Legend CD01', 1, 'Dexter Riff'),
      makeTrack(2, 'Milestones of a Jazz Legend CD02', 2, 'Daddy Plays'),
      makeTrack(3, 'Milestones of a Jazz Legend CD03', 0, 'Zero Disc Track'),
      makeTrack(4, 'Milestones of a Jazz Legend CD04', 4, 'Cheese Cake'),
    ];

    final draft = BoxSetDraft.fromTracks(tracks);

    expect(draft.discs.length, 4);
    expect(draft.discs.map((d) => d.discNumber).toList(), [1, 2, 3, 4]);
    expect(draft.discs[2].tracks.single.id, 3);
    expect(draft.discs[0].tracks.length, 1);
    for (final d in draft.discs) {
      expect(d.subtitle, isEmpty);
    }
    expect(stripDiscFolderPrefix('CD01'), '');
    expect(stripDiscFolderPrefix('Milestones of a Jazz Legend CD06'), 'Milestones of a Jazz Legend');
    expect(stripDiscFolderPrefix('Kind of Blue (Disc 2)'), 'Kind of Blue');
  });

  testWidgets('BoxSetWizardDialog Clear Subtitles button clears all disc subtitles', (
    WidgetTester tester,
  ) async {
    tester.view.physicalSize = const Size(1200, 900);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.reset);

    final rows = _Phase3FakeBackend().tracks;
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(body: BoxSetWizardDialog(tracks: rows)),
      ),
    );
    await tester.pumpAndSettle();

    final sub1 = find.byKey(const ValueKey('boxset-disc-subtitle-1'));
    final sub2 = find.byKey(const ValueKey('boxset-disc-subtitle-2'));
    expect(tester.widget<TextField>(sub1).controller?.text, 'Symphony No. 2');
    expect(tester.widget<TextField>(sub2).controller?.text, 'Das Lied');

    await tester.tap(find.byKey(const ValueKey('boxset-clear-subtitles-btn')));
    await tester.pumpAndSettle();

    expect(tester.widget<TextField>(sub1).controller?.text, '');
    expect(tester.widget<TextField>(sub2).controller?.text, '');
  });
}
