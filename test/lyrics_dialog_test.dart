import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tagdeck/state/library_controller.dart';
import 'package:tagdeck/state/tagdeck_backend.dart';
import 'package:tagdeck/theme/tagdeck_theme.dart';
import 'package:tagdeck/widgets/lyrics_dialog.dart';

import 'inspector_and_browser_test.dart' show FakeTagDeckBackend;

class _LyricsFakeBackend extends FakeTagDeckBackend {
  _LyricsFakeBackend(this._lyricsResults);

  final List<LyricsLookupResultDto> _lyricsResults;

  @override
  Future<List<LyricsLookupResultDto>> fetchTrackLyrics({
    required List<int> trackIds,
  }) async =>
      _lyricsResults;
}

TrackRowDto _makeTrack(int id, String title, String artist) => TrackRowDto(
  id: id,
  relPath: 'Artist/Album/$id.flac',
  inStaging: false,
  format: 'FLAC',
  durationMs: BigInt.from(180000),
  fileSize: BigInt.from(1000000),
  title: title,
  artist: artist,
  album: 'Test Album',
  compilation: false,
  hasArtwork: false,
  artworkCount: 0,
);

void main() {
  testWidgets(
    'LyricsDialog defaults to fill-empty-only and emits lyrics patches + optional .lrc sidecars',
    (WidgetTester tester) async {
      final results = <LyricsLookupResultDto>[
        const LyricsLookupResultDto(
          trackId: 1,
          status: LyricsMatchStatusDto.synced,
          syncedLyrics: '[00:01.00] Hello synced',
          plainLyrics: 'Hello synced',
          matchedArtist: 'Miles',
          matchedTitle: 'Track One',
          matchedAlbum: 'Test Album',
          existingLyricsPresent: false,
        ),
        const LyricsLookupResultDto(
          trackId: 2,
          status: LyricsMatchStatusDto.plain,
          plainLyrics: 'Existing track lyrics',
          matchedArtist: 'Miles',
          matchedTitle: 'Track Two',
          matchedAlbum: 'Test Album',
          existingLyricsPresent: true,
        ),
        const LyricsLookupResultDto(
          trackId: 3,
          status: LyricsMatchStatusDto.notFound,
          existingLyricsPresent: false,
        ),
      ];

      final backend = _LyricsFakeBackend(results);
      final controller = LibraryController(backend: backend);
      final tracks = <TrackRowDto>[
        _makeTrack(1, 'Track One', 'Miles'),
        _makeTrack(2, 'Track Two', 'Miles'),
        _makeTrack(3, 'Track Three', 'Miles'),
      ];

      LyricsApplyResult? applied;

      await tester.pumpWidget(
        MaterialApp(
          theme: TagDeckTheme.dark(),
          home: Scaffold(
            body: Builder(
              builder: (ctx) => Center(
                child: ElevatedButton(
                  onPressed: () async {
                    applied = await showDialog<LyricsApplyResult>(
                      context: ctx,
                      builder: (_) => LyricsDialog(
                        controller: controller,
                        tracks: tracks,
                      ),
                    );
                  },
                  child: const Text('Open Lyrics'),
                ),
              ),
            ),
          ),
        ),
      );

      await tester.tap(find.text('Open Lyrics'));
      await tester.pumpAndSettle();

      // Track 1 (no existing lyrics) is pre-checked; Track 2 (existing) is unchecked -> (1)
      expect(find.text('Synced'), findsOneWidget);
      expect(find.text('Plain'), findsOneWidget);
      expect(find.text('Not Found'), findsOneWidget);
      expect(find.text('Preview & Apply (1)...'), findsOneWidget);

      // Enable .lrc sidecar export
      await tester.tap(find.byKey(const ValueKey('lyrics-save-lrc-cb')));
      await tester.pumpAndSettle();

      // Apply
      await tester.tap(find.byKey(const ValueKey('lyrics-apply-btn')));
      await tester.pumpAndSettle();

      expect(applied, isNotNull);
      expect(applied!.patches.length, 1);
      expect(applied!.patches.first.trackId, 1);
      expect(
        applied!.patches.first.patch.lyrics?.value,
        '[00:01.00] Hello synced',
      );
      expect(applied!.lrcSidecars.length, 1);
      expect(applied!.lrcSidecars.first.trackId, 1);
      expect(applied!.lrcSidecars.first.syncedLyrics, '[00:01.00] Hello synced');

      controller.dispose();
    },
  );
}
