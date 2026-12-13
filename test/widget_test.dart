import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tagdeck/state/inspector_model.dart';
import 'package:tagdeck/state/tagdeck_backend.dart';
import 'package:tagdeck/state/ui_prefs.dart';
import 'package:tagdeck/utils/formatters.dart';
import 'package:tagdeck/widgets/track_table.dart';

TrackRowDto _makeRow({
  required int id,
  required String title,
  String artist = 'Il Giardino Armonico',
  String album = 'The Four Seasons',
  String genre = 'Classical',
  String? composer,
  int year = 1994,
}) {
  return TrackRowDto(
    id: id,
    relPath: 'Artist/Album/$id.flac',
    inStaging: false,
    format: 'FLAC',
    durationMs: BigInt.from(210000),
    bitrateKbps: 900,
    sampleRateHz: 96000,
    bitDepth: 24,
    channels: 2,
    fileSize: BigInt.from(25 * 1024 * 1024),
    title: title,
    artist: artist,
    albumArtist: artist,
    album: album,
    genre: genre,
    year: year,
    date: '$year',
    trackNumber: id,
    totalTracks: 12,
    discNumber: 1,
    totalDiscs: 1,
    composer: composer,
    conductor: 'Giovanni Antonini',
    compilation: false,
    hasArtwork: true,
    artworkCount: 1,
  );
}

void main() {
  test('TableSelectionState supports single, range, toggle, O(1) selectAll, and post-selectAll range', () {
    final state = TableSelectionState();
    expect(state.selectedCount(100000), 0);

    state.selectSingle(5);
    expect(state.selectedCount(100000), 1);
    expect(state.isSelected(5), isTrue);

    state.selectRange(5, 10, 100000);
    expect(state.selectedCount(100000), 6);
    expect(state.isSelected(7), isTrue);

    state.toggle(7);
    expect(state.selectedCount(100000), 5);
    expect(state.isSelected(7), isFalse);

    state.selectAll(100000);
    expect(state.selectedCount(100000), 100000);
    expect(state.isSelected(99999), isTrue);

    // Non-additive range after selectAll cleanly narrows selection to range
    state.selectRange(2, 4, 10, additive: false);
    expect(state.selectedCount(10), 3);
    expect(state.selectedIndices(10), <int>[2, 3, 4]);

    state.selectAll(10);
    state.toggle(4);
    expect(state.selectedCount(10), 9);
    expect(state.isSelected(4), isFalse);

    state.clear();
    expect(state.selectedCount(10), 0);
  });

  test('InspectorDraft computes <Keep Various> tri-state and emits surgical TagPatchDto', () {
    final rows = <TrackRowDto>[
      _makeRow(id: 1, title: 'Spring', composer: 'Antonio Vivaldi'),
      _makeRow(id: 2, title: 'Summer', composer: 'A. Vivaldi'),
      _makeRow(id: 3, title: 'Autumn', composer: 'Vivaldi'),
    ];

    final draft = InspectorDraft(rows);
    expect(draft.initialOf(TagFieldKey.genre).kind, TriStateKind.uniform);
    expect(draft.initialOf(TagFieldKey.genre).uniformValue, 'Classical');
    expect(draft.initialOf(TagFieldKey.title).kind, TriStateKind.various);
    expect(draft.initialOf(TagFieldKey.composer).kind, TriStateKind.various);
    expect(draft.initialOf(TagFieldKey.work).kind, TriStateKind.empty);
    expect(draft.isDirty, isFalse);

    draft.setField(TagFieldKey.composer, 'Antonio Vivaldi');
    draft.clearField(TagFieldKey.conductor);

    expect(draft.isDirty, isTrue);
    expect(draft.dirtyFieldCount, 2);

    final patch = draft.toTagPatchDto();
    expect(patch.composer.kind, PatchKindDto.set_);
    expect(patch.composer.value, 'Antonio Vivaldi');
    expect(patch.conductor.kind, PatchKindDto.clear);
    expect(patch.title.kind, PatchKindDto.keep);
    expect(patch.genre.kind, PatchKindDto.keep);
    expect(patch.year.kind, PatchKindDto.keep);
  });

  test('resolveLocalDbPath stays in local OS app-data outside any library root', () {
    final linuxPath = resolveLocalDbPath(
      environment: {'XDG_DATA_HOME': '/home/tester/.local/share'},
      isMacOS: false,
      isWindows: false,
    );
    expect(linuxPath, '/home/tester/.local/share/tagdeck/library.sqlite');

    final macPath = resolveLocalDbPath(
      environment: {'HOME': '/Users/tester'},
      isMacOS: true,
      isWindows: false,
    );
    expect(
      macPath,
      '/Users/tester/Library/Application Support/TagDeck/library.sqlite',
    );

    final winPath = resolveLocalDbPath(
      environment: {'LOCALAPPDATA': r'C:\Users\tester\AppData\Local'},
      isMacOS: false,
      isWindows: true,
    );
    expect(winPath, r'C:\Users\tester\AppData\Local\TagDeck\library.sqlite');
  });

  testWidgets('TrackTable renders rows, sorts on header click, and selects rows', (
    WidgetTester tester,
  ) async {
    final tracks = List<TrackRowDto>.generate(
      20,
      (i) => _makeRow(id: i + 1, title: 'Vivaldi: Track ${i + 1}'),
    );

    List<int> selectedIndices = const <int>[];
    TrackSortFieldDto? sortedBy;

    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: TrackTable(
            tracks: tracks,
            sortBy: TrackSortFieldDto.relPath,
            sortDir: SortDirectionDto.asc,
            onSortChanged: (f) => sortedBy = f,
            onSelectionChanged: (indices, _) => selectedIndices = indices,
          ),
        ),
      ),
    );

    expect(find.text('Vivaldi: Track 1'), findsOneWidget);
    await tester.tap(find.text('Vivaldi: Track 1'));
    await tester.pump();
    expect(selectedIndices, <int>[0]);

    await tester.tap(find.text('Title'));
    await tester.pump();
    expect(sortedBy, TrackSortFieldDto.title);
  });

  test('formatDurationMs and formatCount format scan readouts cleanly', () {
    expect(formatDurationMs(420), '420ms');
    expect(formatDurationMs(12400), '12.4s');
    expect(formatDurationMs(298715), '4m 58.7s');
    expect(formatDurationMs(3720000), '1h 02m');
    expect(formatCount(0), '0');
    expect(formatCount(999), '999');
    expect(formatCount(46387), '46,387');
    expect(formatCount(1234567), '1,234,567');
  });

  test('InspectorDraft detects and fixes per-field and selection whitespace issues', () {
    final dirtyRow = _makeRow(
      id: 1,
      title: 'I Like  It Like That',
      artist: ' Pete Rodriguez ',
    );
    final cleanRow = _makeRow(id: 2, title: 'So What', artist: 'Miles Davis');

    final single = InspectorDraft(<TrackRowDto>[dirtyRow]);
    expect(single.hasSelectionWhitespaceIssues, isTrue);
    expect(single.tracksWithWhitespaceIssues, 1);
    expect(single.fieldHasWhitespaceIssue(TagFieldKey.artist), isTrue);
    expect(single.fieldHasWhitespaceIssue(TagFieldKey.title), isTrue);
    expect(single.fieldHasWhitespaceIssue(TagFieldKey.album), isFalse);

    expect(single.fixFieldWhitespace(TagFieldKey.artist), isTrue);
    expect(single.displayText(TagFieldKey.artist), 'Pete Rodriguez');
    expect(single.fieldHasWhitespaceIssue(TagFieldKey.artist), isFalse);
    expect(single.isDirty, isTrue);

    expect(single.fixFieldWhitespace(TagFieldKey.title), isTrue);
    expect(single.displayText(TagFieldKey.title), 'I Like It Like That');

    final multi = InspectorDraft(<TrackRowDto>[dirtyRow, cleanRow]);
    expect(multi.hasSelectionWhitespaceIssues, isTrue);
    expect(multi.tracksWithWhitespaceIssues, 1);
    // Multi-selection shows <Keep Various>, so per-field inline Fix stays false until edited
    expect(multi.fieldHasWhitespaceIssue(TagFieldKey.artist), isFalse);
  });

  test('UiPrefs.fromJson deduplicates browserDimensions and caps at 8', () {
    final prefs = UiPrefs.fromJson(<String, dynamic>{
      'browserDimensions': <String>[
        'genre',
        'artist',
        'genre',
        'album',
        'artist',
        'composer',
        'conductor',
        'orchestra',
        'work',
        'label',
        'year',
      ],
    });
    expect(prefs.browserDimensions.length, 8);
    expect(prefs.browserDimensions.toSet().length, 8);
    expect(prefs.browserDimensions.first, BrowserDimensionDto.genre);
    expect(prefs.browserDimensions.last, BrowserDimensionDto.label);
  });
}
