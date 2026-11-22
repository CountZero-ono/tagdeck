import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tagdeck/main.dart';
import 'package:tagdeck/state/library_controller.dart';
import 'package:tagdeck/state/tagdeck_backend.dart';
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
      hasArtwork: false,
      artworkCount: 0,
    ),
  ];

  TagPatchDto? lastCommittedPatch;
  List<int>? lastPreviewTrackIds;
  final List<JournalBatchSummaryDto> _batches = <JournalBatchSummaryDto>[];

  List<TrackRowDto> _applyFilters(
    List<BrowserFilterDto> filters, {
    bool includeStaging = true,
    bool stagingOnly = false,
  }) {
    return _tracks.where((t) {
      if (stagingOnly && !t.inStaging) return false;
      if (!includeStaging && t.inStaging) return false;
      for (final f in filters) {
        if (f.values.isEmpty) continue;
        final val = _dimValue(t, f.dimension);
        if (!f.values.contains(val)) return false;
      }
      return true;
    }).toList();
  }

  String _dimValue(TrackRowDto t, BrowserDimensionDto dim) {
    return switch (dim) {
      BrowserDimensionDto.genre => t.genre ?? '',
      BrowserDimensionDto.artist => t.artist ?? '',
      BrowserDimensionDto.albumArtist => t.albumArtist ?? '',
      BrowserDimensionDto.composer => t.composer ?? '',
      BrowserDimensionDto.conductor => t.conductor ?? '',
      BrowserDimensionDto.album => t.album ?? '',
      BrowserDimensionDto.discSubtitle => t.discSubtitle ?? '',
      BrowserDimensionDto.grouping => t.grouping ?? '',
      BrowserDimensionDto.year => t.year?.toString() ?? '',
      BrowserDimensionDto.format => t.format,
      BrowserDimensionDto.label => t.label ?? '',
    };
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
    required bool includeStaging,
  }) async {
    final matched = _applyFilters(
      upstreamFilters,
      includeStaging: includeStaging,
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
  Future<TrackPageDto> queryTracksPage({required TrackQueryDto query}) async {
    final matched = _applyFilters(
      query.filters,
      includeStaging: query.includeStaging,
      stagingOnly: query.stagingOnly,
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
      warnings: const <String>[],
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
}
