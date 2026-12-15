import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tagdeck/main.dart';
import 'package:tagdeck/state/inspector_model.dart';
import 'package:tagdeck/state/library_controller.dart';
import 'package:tagdeck/state/tagdeck_backend.dart';
import 'package:tagdeck/theme/tagdeck_theme.dart';
import 'package:tagdeck/widgets/column_browser.dart';

class FakeTagDeckBackend implements TagDeckBackend {
  final List<TrackRowDto> _tracks = <TrackRowDto>[
    TrackRowDto(
      id: 1,
      relPath: 'Vivaldi/Seasons/01.flac',
      inStaging: false,
      format: 'FLAC',
      durationMs: BigInt.from(205000),
      sampleRateHz: 96000,
      bitDepth: 24,
      channels: 2,
      fileSize: BigInt.from(18000000),
      title: 'Spring: I. Allegro',
      artist: 'Il Giardino Armonico',
      albumArtist: 'Giovanni Antonini',
      album: 'The Four Seasons',
      genre: 'Classical',
      year: 1994,
      trackNumber: 1,
      discNumber: 1,
      composer: 'Antonio Vivaldi',
      conductor: 'Giovanni Antonini',
      discSubtitle: 'Concertos 1-6',
      compilation: false,
      hasArtwork: true,
      artworkCount: 1,
    ),
    TrackRowDto(
      id: 2,
      relPath: 'Vivaldi/Seasons/02.flac',
      inStaging: false,
      format: 'FLAC',
      durationMs: BigInt.from(195000),
      sampleRateHz: 96000,
      bitDepth: 24,
      channels: 2,
      fileSize: BigInt.from(17000000),
      title: 'Summer: I. Allegro non molto',
      artist: 'Il Giardino Armonico',
      albumArtist: 'Giovanni Antonini',
      album: 'The Four Seasons',
      genre: 'Classical',
      year: 1994,
      trackNumber: 2,
      discNumber: 1,
      composer: 'A. Vivaldi',
      conductor: 'Giovanni Antonini',
      discSubtitle: 'Concertos 1-6',
      compilation: false,
      hasArtwork: true,
      artworkCount: 1,
    ),
    TrackRowDto(
      id: 3,
      relPath: 'Miles/KindOfBlue/01.m4a',
      inStaging: false,
      format: 'ALAC',
      durationMs: BigInt.from(542000),
      sampleRateHz: 44100,
      bitDepth: 16,
      channels: 2,
      fileSize: BigInt.from(42000000),
      title: 'So What',
      artist: 'Miles Davis',
      albumArtist: 'Miles Davis',
      album: 'Kind of Blue',
      genre: 'Jazz',
      year: 1959,
      trackNumber: 1,
      discNumber: 1,
      compilation: false,
      hasArtwork: false,
      artworkCount: 0,
    ),
  ];

  TagPatchDto? lastCommittedPatch;
  List<int>? lastPreviewTrackIds;
  List<int>? lastTrimTrackIds;
  bool? lastCollapseDoubleSpaces;
  final List<JournalBatchSummaryDto> _batches = <JournalBatchSummaryDto>[];

  List<TrackRowDto> _applyFilters(
    List<BrowserFilterDto> filters, {
    bool includeStaging = true,
    bool stagingOnly = false,
    HygieneIssueKindDto? hygieneFilter,
  }) {
    return _tracks.where((t) {
      if (stagingOnly && !t.inStaging) return false;
      if (!includeStaging && t.inStaging) return false;
      if (hygieneFilter != null && !_matchesHygiene(t, hygieneFilter)) {
        return false;
      }
      for (final f in filters) {
        if (f.values.isEmpty) continue;
        final val = _dimValue(t, f.dimension);
        if (!f.values.contains(val)) return false;
      }
      return true;
    }).toList();
  }

  bool _matchesHygiene(TrackRowDto t, HygieneIssueKindDto issue) {
    return switch (issue) {
      HygieneIssueKindDto.leadingTrailingWhitespace =>
        (t.artist != null && t.artist != t.artist!.trim()) ||
            (t.album != null && t.album != t.album!.trim()) ||
            (t.title != null && t.title != t.title!.trim()),
      HygieneIssueKindDto.doubleSpaces =>
        (t.title?.contains('  ') ?? false) ||
            (t.artist?.contains('  ') ?? false),
      HygieneIssueKindDto.duplicateArtistVariants => false,
      HygieneIssueKindDto.sameAlbumDuplicates => false,
      HygieneIssueKindDto.crossAlbumDuplicates => false,
      HygieneIssueKindDto.missingTitle => t.title == null || t.title!.trim().isEmpty,
      HygieneIssueKindDto.missingArtist =>
        t.artist == null || t.artist!.trim().isEmpty,
      HygieneIssueKindDto.missingGenre => t.genre == null || t.genre!.trim().isEmpty,
      HygieneIssueKindDto.missingTrackNumber => t.trackNumber == null,
      HygieneIssueKindDto.missingYear => t.year == null,
    };
  }

  String _dimValue(TrackRowDto t, BrowserDimensionDto dim) {
    return switch (dim) {
      BrowserDimensionDto.genre => t.genre ?? '',
      BrowserDimensionDto.artist =>
        t.compilation ? kCompilationsBucketSentinel : (t.artist ?? ''),
      BrowserDimensionDto.albumArtist =>
        t.compilation ? kCompilationsBucketSentinel : (t.albumArtist ?? ''),
      BrowserDimensionDto.composer => t.composer ?? '',
      BrowserDimensionDto.conductor => t.conductor ?? '',
      BrowserDimensionDto.performer => t.performer ?? '',
      BrowserDimensionDto.orchestra => t.orchestra ?? '',
      BrowserDimensionDto.work => t.work ?? '',
      BrowserDimensionDto.album => t.album ?? '',
      BrowserDimensionDto.discSubtitle => t.discSubtitle ?? '',
      BrowserDimensionDto.grouping => t.grouping ?? '',
      BrowserDimensionDto.year => t.year?.toString() ?? '',
      BrowserDimensionDto.format => t.format,
      BrowserDimensionDto.audioSpec => _audioSpec(t),
      BrowserDimensionDto.label => t.label ?? '',
      BrowserDimensionDto.catalogNumber => t.catalogNumber ?? '',
      BrowserDimensionDto.topFolder =>
        t.relPath.contains('/') ? t.relPath.split('/').first : '(Root)',
    };
  }

  String _audioSpec(TrackRowDto t) {
    if (t.sampleRateHz != null && t.bitDepth != null) {
      final khz = t.sampleRateHz! % 1000 == 0
          ? '${t.sampleRateHz! ~/ 1000}'
          : (t.sampleRateHz! / 1000.0).toStringAsFixed(1);
      return '${t.bitDepth}/${khz}kHz';
    }
    return '';
  }

  @override
  Future<LibraryStatusDto> openLibrary({
    required String localLibraryRoot,
    required String dbPath,
    String? serverLibraryRoot,
  }) async {
    _lastStatus = LibraryStatusDto(
      localLibraryRoot: localLibraryRoot,
      dbPath: dbPath,
      serverLibraryRoot: serverLibraryRoot,
      totalTracks: BigInt.from(_tracks.length),
      stagingTracks: BigInt.zero,
      duplicatesQuarantineTracks: BigInt.zero,
    );
    return _lastStatus!;
  }

  LibraryStatusDto? _lastStatus;

  @override
  Future<LibraryStatusDto> getLibraryStatus() async =>
      _lastStatus ??
      LibraryStatusDto(
        localLibraryRoot: '/tmp/fake_music',
        dbPath: '/tmp/tagdeck_test_index.sqlite',
        totalTracks: BigInt.from(_tracks.length),
        stagingTracks: BigInt.zero,
      duplicatesQuarantineTracks: BigInt.zero,
      );

  @override
  Future<ScanReportDto> scanLibraryIncremental({
    required bool includeStaging,
  }) async {
    return ScanReportDto(
      scannedFiles: BigInt.from(_tracks.length),
      added: BigInt.from(_tracks.length),
      updated: BigInt.zero,
      unchanged: BigInt.zero,
      removed: BigInt.zero,
      filesOpened: BigInt.from(_tracks.length),
      errorCount: BigInt.zero,
      firstErrors: const <String>[],
      elapsedMs: BigInt.from(4),
    );
  }

  @override
  ScanProgressDto getScanProgress() => ScanProgressDto(
        active: false,
        phase: 'done',
        discovered: BigInt.from(_tracks.length),
        totalToRead: BigInt.zero,
        processed: BigInt.zero,
        unchanged: BigInt.from(_tracks.length),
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
  }) async {
    final matched = _applyFilters(
      upstreamFilters,
      includeStaging: includeStaging,
      hygieneFilter: hygieneFilter,
    );
    final counts = <String, int>{};
    for (final t in matched) {
      final v = _dimValue(t, target);
      counts[v] = (counts[v] ?? 0) + 1;
    }
    final keys = counts.keys.toList()..sort();
    return keys
        .map((k) => BrowserBucketDto(value: k, trackCount: BigInt.from(counts[k]!)))
        .toList();
  }

  @override
  Future<HygieneSummaryDto> queryHygieneSummary({
    required bool includeStaging,
  }) async {
    int countIssue(HygieneIssueKindDto kind) =>
        _tracks.where((t) => _matchesHygiene(t, kind)).length;

    return HygieneSummaryDto(
      leadingTrailingWhitespace: BigInt.from(
        countIssue(HygieneIssueKindDto.leadingTrailingWhitespace),
      ),
      doubleSpaces: BigInt.from(countIssue(HygieneIssueKindDto.doubleSpaces)),
      duplicateArtistVariants: BigInt.zero,
      sameAlbumDuplicates: BigInt.zero,
      crossAlbumDuplicates: BigInt.zero,
      missingTitle: BigInt.from(countIssue(HygieneIssueKindDto.missingTitle)),
      missingArtist: BigInt.from(countIssue(HygieneIssueKindDto.missingArtist)),
      missingGenre: BigInt.from(countIssue(HygieneIssueKindDto.missingGenre)),
      missingTrackNumber: BigInt.from(
        countIssue(HygieneIssueKindDto.missingTrackNumber),
      ),
      missingYear: BigInt.from(countIssue(HygieneIssueKindDto.missingYear)),
    );
  }

  @override
  Future<TrackPageDto> queryTracksPage({required TrackQueryDto query}) async {
    final matched = _applyFilters(
      query.filters,
      includeStaging: query.includeStaging,
      stagingOnly: query.stagingOnly,
      hygieneFilter: query.hygieneFilter,
    );
    return TrackPageDto(
      totalCount: BigInt.from(matched.length),
      tracks: matched,
    );
  }

  @override
  Future<List<TrackRowDto>> getTracksByIds({
    required List<int> trackIds,
  }) async =>
      _tracks.where((t) => trackIds.contains(t.id)).toList();

  @override
  Future<BatchPlanPreviewDto> previewTagBatch({
    required List<int> trackIds,
    required TagPatchDto patch,
    required String description,
  }) async {
    lastPreviewTrackIds = trackIds;
    lastCommittedPatch = patch;
    return BatchPlanPreviewDto(
      planId: 'plan-1',
      description: description,
      affectedTracks: BigInt.from(trackIds.length),
      diffs: trackIds
          .map(
            (id) => PlannedTrackDiffDto(
              trackId: id,
              relPath: _tracks.firstWhere((t) => t.id == id).relPath,
              changes: [
                TagFieldDiffDto(
                  field: 'Composer',
                  before: _tracks.firstWhere((t) => t.id == id).composer,
                  after: patch.composer.value,
                ),
              ],
            ),
          )
          .toList(),
      moveDiffs: const <PlannedMoveDiffDto>[],
      warnings: const <String>[],
      blockingIssues: const <String>[],
    );
  }

  @override
  Future<BatchPlanPreviewDto> previewTrimWhitespaceBatch({
    List<int>? trackIds,
    bool collapseDoubleSpaces = false,
    required String description,
  }) async {
    lastTrimTrackIds = trackIds;
    lastCollapseDoubleSpaces = collapseDoubleSpaces;
    return BatchPlanPreviewDto(
      planId: 'plan-trim',
      description: description,
      affectedTracks: BigInt.from(trackIds?.length ?? 0),
      diffs: const <PlannedTrackDiffDto>[],
      moveDiffs: const <PlannedMoveDiffDto>[],
      warnings: const <String>[],
      blockingIssues: const <String>[],
    );
  }

  @override
  Future<BatchCommitReportDto> commitTagBatch({required String planId}) async {
    final patch = lastCommittedPatch!;
    for (var i = 0; i < _tracks.length; i++) {
      final t = _tracks[i];
      if (lastPreviewTrackIds!.contains(t.id) &&
          patch.composer.kind == PatchKindDto.set_) {
        _tracks[i] = TrackRowDto(
          id: t.id,
          relPath: t.relPath,
          inStaging: t.inStaging,
          format: t.format,
          durationMs: t.durationMs,
          sampleRateHz: t.sampleRateHz,
          bitDepth: t.bitDepth,
          channels: t.channels,
          fileSize: t.fileSize,
          title: t.title,
          artist: t.artist,
          albumArtist: t.albumArtist,
          album: t.album,
          genre: t.genre,
          year: t.year,
          trackNumber: t.trackNumber,
          discNumber: t.discNumber,
          composer: patch.composer.value,
          conductor: t.conductor,
          discSubtitle: t.discSubtitle,
          compilation: t.compilation,
          hasArtwork: t.hasArtwork,
          artworkCount: t.artworkCount,
        );
      }
    }
    _batches.add(
      JournalBatchSummaryDto(
        id: 'batch-1',
        kind: 'tag',
        status: 'committed',
        description: 'Bulk edit',
        createdAt: 1000,
        entryCount: BigInt.from(lastPreviewTrackIds!.length),
      ),
    );
    return BatchCommitReportDto(
      batchId: 'batch-1',
      status: 'committed',
      applied: BigInt.from(lastPreviewTrackIds!.length),
      failed: BigInt.zero,
      inPlaceFlacWrites: BigInt.from(lastPreviewTrackIds!.length),
      errors: const <String>[],
    );
  }

  @override
  Future<void> discardTagPlan({required String planId}) async {}

  @override
  Future<BatchRollbackReportDto> rollbackJournalBatch({
    required String batchId,
  }) async =>
      BatchRollbackReportDto(
        batchId: batchId,
        rolledBack: BigInt.from(2),
        failed: BigInt.zero,
        errors: const <String>[],
      );

  @override
  Future<List<JournalBatchSummaryDto>> listJournalBatches({
    required int limit,
  }) async =>
      _batches;

  @override
  Future<List<PlaylistDto>> listPlaylists() async => const <PlaylistDto>[];

  @override
  Future<PlaylistDto> createPlaylist({
    required String name,
    required bool isStaging,
  }) async =>
      PlaylistDto(
        id: 1,
        name: name,
        isStaging: isStaging,
        trackCount: BigInt.zero,
      );

  @override
  Future<void> deletePlaylist({required int playlistId}) async {}

  @override
  Future<IngestReportDto> ingestPathsToStaging({
    required List<String> sourcePaths,
    String? playlistName,
    String? ffmpegPath,
    bool moveSources = false,
    List<String> skipSourcePaths = const <String>[],
  }) async =>
      IngestReportDto(
        playlistId: 10,
        playlistName: playlistName ?? 'Untitled Playlist',
        stagingRelDir: '.tagdeck_staging/Untitled Playlist',
        importedCount: BigInt.zero,
        skippedCount: BigInt.zero,
        errorCount: BigInt.zero,
        firstErrors: const <String>[],
      );

  @override
  Future<IngestReportDto> scanWatchFolder({
    required String watchDir,
    String? ffmpegPath,
  }) async =>
      IngestReportDto(
        importedCount: BigInt.zero,
        skippedCount: BigInt.zero,
        errorCount: BigInt.zero,
        firstErrors: const <String>[],
      );

  @override
  Future<BatchPlanPreviewDto> previewQuarantineDuplicatesBatch({
    required List<int> trackIds,
    required String description,
  }) async =>
      BatchPlanPreviewDto(
        planId: 'plan-quarantine',
        description: description,
        affectedTracks: BigInt.zero,
        diffs: const [],
        moveDiffs: const [],
        warnings: const <String>[],
        blockingIssues: const <String>[],
      );

  @override
  Future<BatchPlanPreviewDto> previewRestoreDuplicatesBatch({
    required List<int> trackIds,
    required String description,
  }) async =>
      BatchPlanPreviewDto(
        planId: 'plan-restore',
        description: description,
        affectedTracks: BigInt.zero,
        diffs: const [],
        moveDiffs: const [],
        warnings: const <String>[],
        blockingIssues: const <String>[],
      );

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
  Future<BatchPlanPreviewDto> previewAutoFileBatch({
    required List<int> trackIds,
    required String description,
  }) async =>
      BatchPlanPreviewDto(
        planId: 'plan-autofile',
        description: description,
        affectedTracks: BigInt.from(trackIds.length),
        diffs: const <PlannedTrackDiffDto>[],
        moveDiffs: const <PlannedMoveDiffDto>[],
        warnings: const <String>[],
        blockingIssues: const <String>[],
      );

  @override
  Future<BatchPlanPreviewDto> previewBoxSetBatch({
    required BoxSetBatchRequestDto request,
  }) async =>
      BatchPlanPreviewDto(
        planId: 'plan-boxset',
        description: request.description,
        affectedTracks: BigInt.zero,
        diffs: const <PlannedTrackDiffDto>[],
        moveDiffs: const <PlannedMoveDiffDto>[],
        warnings: const <String>[],
        blockingIssues: const <String>[],
      );

  @override
  Future<LibraryStatusDto> setServerLibraryRoot({
    String? serverLibraryRoot,
  }) async =>
      _lastStatus!;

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
  }) async =>
      const <CloudReleaseSummaryDto>[];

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
  }) async =>
      const <CloudReleaseSummaryDto>[];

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
  }) async =>
      const <CoverArtCandidateDto>[];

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
  testWidgets('Cascading ColumnBrowser, multi-select <Keep Various> Inspector, and Dry-Run Commit flow', (
    WidgetTester tester,
  ) async {
    tester.view.physicalSize = const Size(1440, 900);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.reset);

    final backend = FakeTagDeckBackend();
    final controller = LibraryController(
      backend: backend,
      dbPathResolver: () => '/tmp/tagdeck_test_index.sqlite',
    );
    addTearDown(controller.dispose);

    await tester.pumpWidget(
      MaterialApp(home: TagDeckWorkspace(controller: controller)),
    );
    await controller.openAndScanLibrary('/tmp/fake_music');
    await tester.pumpAndSettle();

    // All 3 tracks initially visible; click 'Jazz' in Genre browser pane to cascade
    expect(find.text('So What'), findsOneWidget);
    expect(find.text('Spring: I. Allegro'), findsOneWidget);

    await tester.tap(
      find
          .descendant(
            of: find.byType(ColumnBrowser),
            matching: find.text('Classical'),
          )
          .last,
    );
    await tester.pumpAndSettle();
    expect(find.text('So What'), findsNothing);
    expect(find.text('Spring: I. Allegro'), findsOneWidget);
    expect(find.text('Summer: I. Allegro non molto'), findsOneWidget);

    // Shift-select both Classical tracks
    await tester.tap(find.text('Spring: I. Allegro'));
    await tester.pump();
    await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
    await tester.tap(find.text('Summer: I. Allegro non molto'));
    await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
    await tester.pumpAndSettle();

    expect(find.text('2 TRACKS SELECTED'), findsOneWidget);
    expect(find.text('<Keep Various>'), findsWidgets);

    // Edit Composer field in Inspector (currently <Keep Various>)
    final composerField = find.byKey(const ValueKey('inspector-composer'));
    await tester.ensureVisible(composerField);
    await tester.enterText(composerField, 'Antonio Vivaldi');
    await tester.pump();

    expect(find.text('Preview & Save (1) • Ctrl+S'), findsOneWidget);
    await tester.tap(find.text('Preview & Save (1) • Ctrl+S'));
    await tester.pumpAndSettle();

    expect(find.textContaining('Dry-Run Preview'), findsOneWidget);
    await tester.tap(find.text('Commit Changes'));
    await tester.pumpAndSettle();

    expect(backend.lastCommittedPatch?.composer.kind, PatchKindDto.set_);
    expect(backend.lastCommittedPatch?.composer.value, 'Antonio Vivaldi');
    expect(backend.lastCommittedPatch?.title.kind, PatchKindDto.keep);
    expect(backend.lastCommittedPatch?.genre.kind, PatchKindDto.keep);
  });

  testWidgets('PaneSplitter resizes browser, Columns menu reaches 8 panes, and Sidebar ALERTS filters tracks', (
    WidgetTester tester,
  ) async {
    tester.view.physicalSize = const Size(1440, 900);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.reset);

    final backend = FakeTagDeckBackend();
    backend._tracks.add(
      TrackRowDto(
        id: 4,
        relPath: 'Chef/01.flac',
        inStaging: false,
        format: 'FLAC',
        durationMs: BigInt.from(180000),
        sampleRateHz: 44100,
        bitDepth: 16,
        channels: 2,
        fileSize: BigInt.from(15000000),
        title: 'I Like It Like That',
        artist: ' Pete Rodriguez',
        album: 'Chef',
        genre: 'Soundtrack',
        year: 2014,
        trackNumber: 1,
        discNumber: 1,
        compilation: false,
        hasArtwork: false,
        artworkCount: 0,
      ),
    );

    final controller = LibraryController(
      backend: backend,
      dbPathResolver: () => '/tmp/tagdeck_test_index.sqlite',
    );
    addTearDown(controller.dispose);

    await tester.pumpWidget(
      MaterialApp(home: TagDeckWorkspace(controller: controller)),
    );
    await controller.openAndScanLibrary('/tmp/fake_music');
    await tester.pumpAndSettle();

    // 1. Draggable PaneSplitter resizes browserHeight
    final initialHeight = controller.browserHeight;
    await tester.drag(
      find.byKey(const ValueKey('splitter-browser-top')),
      const Offset(0, 60),
    );
    await tester.pumpAndSettle();
    expect(controller.browserHeight, closeTo(initialHeight + 60, 1.0));

    // 2. Classical preset switches to 5 panes; Columns menu can toggle up to 8 panes
    expect(controller.activeBrowserPreset, BrowserPresetMode.standard);
    await tester.tap(
      find
          .descendant(
            of: find.byType(ColumnBrowser),
            matching: find.text('Classical'),
          )
          .first,
    );
    await tester.pumpAndSettle();
    expect(controller.browserDimensions.length, 5);
    expect(controller.activeBrowserPreset, BrowserPresetMode.classical);
    expect(
      find.byKey(const ValueKey('active-col-pill-orchestra')),
      findsOneWidget,
    );

    for (final label in ['Performer', 'Work', 'Top Folder']) {
      await tester.tap(find.textContaining('Columns ('));
      await tester.pumpAndSettle();
      await tester.tap(find.text(label).last);
      await tester.pumpAndSettle();
    }
    expect(controller.browserDimensions.length, 8);
    expect(controller.activeBrowserPreset, BrowserPresetMode.custom);
    expect(
      find.byKey(const ValueKey('active-col-pill-topFolder')),
      findsOneWidget,
    );

    // 3. Sidebar ALERTS badge filters to dirty whitespace track and reveals Trim action
    expect(find.text('ALERTS'), findsOneWidget);
    await tester.tap(find.text('Leading/Trailing Spaces'));
    await tester.pumpAndSettle();
    expect(controller.totalTrackCount, 1);
    expect(find.text('Trim All Whitespace...'), findsOneWidget);

    // Selecting the dirty track reveals Inspector Fix Selected + inline Artist Fix
    await tester.tap(find.text('I Like It Like That'));
    await tester.pumpAndSettle();
    expect(find.byKey(const ValueKey('inspector-fix-selected')), findsOneWidget);
    expect(find.text('Spaces'), findsOneWidget);
    expect(find.byKey(const ValueKey('inspector-fix-artist')), findsOneWidget);

    await tester.tap(find.byKey(const ValueKey('inspector-fix-artist')));
    await tester.pumpAndSettle();
    expect(controller.inspectorDraft.displayText(TagFieldKey.artist), 'Pete Rodriguez');
  });

  testWidgets('Theme toggle cycles Dark -> Light -> System -> Dark cleanly', (
    WidgetTester tester,
  ) async {
    tester.view.physicalSize = const Size(1440, 900);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.reset);

    final backend = FakeTagDeckBackend();
    await tester.pumpWidget(TagDeckApp(backend: backend));
    await tester.pumpAndSettle();

    MaterialApp appWidget() =>
        tester.widget<MaterialApp>(find.byType(MaterialApp));

    expect(appWidget().themeMode, ThemeMode.dark);
    expect(
      TagDeckPalette.of(tester.element(find.byType(TagDeckWorkspace))).bgApp,
      TagDeckPalette.dark.bgApp,
    );

    await tester.tap(find.byKey(const ValueKey('theme-toggle-btn')));
    await tester.pumpAndSettle();
    expect(appWidget().themeMode, ThemeMode.light);
    expect(
      TagDeckPalette.of(tester.element(find.byType(TagDeckWorkspace))).bgApp,
      TagDeckPalette.light.bgApp,
    );

    await tester.tap(find.byKey(const ValueKey('theme-toggle-btn')));
    await tester.pumpAndSettle();
    expect(appWidget().themeMode, ThemeMode.system);

    await tester.tap(find.byKey(const ValueKey('theme-toggle-btn')));
    await tester.pumpAndSettle();
    expect(appWidget().themeMode, ThemeMode.dark);
  });

  test(
      'InspectorDraft tracks tri-state compilation flag without overwriting mixed selections',
      () {
    TrackRowDto makeTrack(int id, {required bool compilation}) => TrackRowDto(
          id: id,
          relPath: 'Album/$id.flac',
          inStaging: false,
          format: 'FLAC',
          durationMs: BigInt.from(1000),
          fileSize: BigInt.from(1000),
          title: 'Track $id',
          artist: 'Artist $id',
          album: 'Album',
          genre: 'Classical',
          compilation: compilation,
          hasArtwork: false,
          artworkCount: 0,
        );

    // Uniform false
    final uniformFalse = InspectorDraft([makeTrack(1, compilation: false)]);
    expect(uniformFalse.compilationValue, false);
    expect(uniformFalse.isCompilationEdited, false);
    expect(uniformFalse.isDirty, false);
    expect(uniformFalse.toTagPatchDto().compilation.kind, PatchKindDto.keep);

    uniformFalse.setCompilation(true);
    expect(uniformFalse.compilationValue, true);
    expect(uniformFalse.isCompilationEdited, true);
    expect(uniformFalse.dirtyFieldCount, 1);
    expect(uniformFalse.toTagPatchDto().compilation.kind, PatchKindDto.set_);
    expect(uniformFalse.toTagPatchDto().compilation.value, true);

    // Toggling back to original uniform value clears dirty state
    uniformFalse.setCompilation(false);
    expect(uniformFalse.isCompilationEdited, false);
    expect(uniformFalse.isDirty, false);

    // Mixed selection: indeterminate (null) and keeps untouched when editing another field
    final mixed = InspectorDraft([
      makeTrack(1, compilation: false),
      makeTrack(2, compilation: true),
    ]);
    expect(mixed.compilationValue, isNull);
    expect(mixed.isDirty, false);
    mixed.setField(TagFieldKey.genre, 'Jazz');
    expect(mixed.toTagPatchDto().compilation.kind, PatchKindDto.keep);

    // Explicitly setting compilation on mixed selection marks dirty
    mixed.setCompilation(true);
    expect(mixed.compilationValue, true);
    expect(mixed.dirtyFieldCount, 2);
    expect(mixed.toTagPatchDto().compilation.kind, PatchKindDto.set_);
    expect(mixed.toTagPatchDto().compilation.value, true);

    mixed.resetAll();
    expect(mixed.compilationValue, isNull);
    expect(mixed.isDirty, false);
  });

  testWidgets(
      'TagInspector Part of a Compilation checkbox and ColumnBrowser Compilations label work',
      (WidgetTester tester) async {
    tester.view.physicalSize = const Size(1440, 900);
    tester.view.devicePixelRatio = 1.0;
    addTearDown(tester.view.reset);

    final backend = FakeTagDeckBackend();
    backend._tracks.add(
      TrackRowDto(
        id: 99,
        relPath: 'Compilations/100 Best Adagios/01.flac',
        inStaging: false,
        format: 'FLAC',
        durationMs: BigInt.from(200000),
        fileSize: BigInt.from(15000000),
        title: 'Adagio',
        artist: 'Sviatoslav Richter',
        albumArtist: 'Various Artists',
        album: '100 Best Adagios',
        genre: 'Classical',
        compilation: true,
        hasArtwork: false,
        artworkCount: 0,
      ),
    );

    final controller = LibraryController(
      backend: backend,
      dbPathResolver: () => '/tmp/tagdeck_test_comp.sqlite',
    );
    addTearDown(controller.dispose);

    await tester.pumpWidget(
      MaterialApp(
        theme: TagDeckTheme.dark(),
        home: TagDeckWorkspace(controller: controller),
      ),
    );
    await controller.openAndScanLibrary('/tmp/fake_music');
    await tester.pumpAndSettle();

    // Column Browser renders sentinel as 'Compilations'
    expect(find.text('Compilations'), findsWidgets);
    expect(find.text('\x01COMPILATIONS'), findsNothing);

    // Select a non-compilation track and scroll Inspector to find Part of a Compilation checkbox
    await tester.tap(find.text('Spring: I. Allegro'));
    await tester.pumpAndSettle();

    final checkboxFinder =
        find.byKey(const ValueKey('inspector-compilation-checkbox'));
    await tester.scrollUntilVisible(
      checkboxFinder,
      200,
      scrollable: find
          .descendant(
            of: find.byType(ListView).last,
            matching: find.byType(Scrollable),
          )
          .first,
    );
    await tester.pumpAndSettle();

    expect(find.text('Part of a Compilation'), findsOneWidget);
    expect(tester.widget<Checkbox>(checkboxFinder).value, false);

    await tester.tap(checkboxFinder);
    await tester.pumpAndSettle();
    expect(tester.widget<Checkbox>(checkboxFinder).value, true);
    expect(controller.inspectorDraft.isDirty, true);
    expect(
      controller.inspectorDraft.toTagPatchDto().compilation,
      const BoolPatchDto(kind: PatchKindDto.set_, value: true),
    );
  });

  test(
      'LibraryController supports single, Ctrl-toggle, Shift-range, and Select All multi-playlist selection',
      () async {
    final backend = FakeTagDeckBackend();
    final controller = LibraryController(
      backend: backend,
      dbPathResolver: () => '/tmp/tagdeck_test_multi_pl.sqlite',
    );
    addTearDown(controller.dispose);
    await controller.openAndScanLibrary('/tmp/fake_music');

    controller.playlists = <PlaylistDto>[
      PlaylistDto(
        id: 10,
        name: 'CD 1',
        isStaging: true,
        trackCount: BigInt.from(5),
      ),
      PlaylistDto(
        id: 11,
        name: 'CD 2',
        isStaging: true,
        trackCount: BigInt.from(5),
      ),
      PlaylistDto(
        id: 12,
        name: 'CD 3',
        isStaging: true,
        trackCount: BigInt.from(5),
      ),
    ];

    // Single click
    await controller.selectPlaylist(10);
    expect(controller.viewSource, LibraryViewSource.playlist);
    expect(controller.activePlaylistIds, {10});

    // Shift+Click range from CD 1 to CD 3
    await controller.selectPlaylist(12, range: true);
    expect(controller.activePlaylistIds, {10, 11, 12});
    expect(controller.isViewingStagingPlaylist, true);

    // Ctrl+Click toggles CD 2 off
    await controller.selectPlaylist(11, additive: true);
    expect(controller.activePlaylistIds, {10, 12});

    // Select All grabs all 3
    await controller.selectAllPlaylists();
    expect(controller.activePlaylistIds, {10, 11, 12});
  });
}
