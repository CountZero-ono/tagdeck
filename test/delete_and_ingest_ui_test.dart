import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tagdeck/state/tagdeck_backend.dart';
import 'package:tagdeck/theme/tagdeck_theme.dart';
import 'package:tagdeck/widgets/ingest_precheck_dialog.dart';

void main() {
  testWidgets(
    'IngestPrecheckDialog displays duplicate matches, toggles Move, and returns SkipExisting',
    (WidgetTester tester) async {
      IngestPrecheckDecision? result;
      final report = IngestPrecheckReportDto(
        totalCandidates: BigInt.from(3),
        newCandidates: BigInt.from(1),
        matchingFolders: const <String>['Miles Davis/Kind of Blue'],
        duplicateMatches: const <IngestDuplicateMatchDto>[
          IngestDuplicateMatchDto(
            sourcePath: '/tmp/drop/01.flac',
            displayLabel: '01 - So What.flac',
            matchedLibraryRelPath: 'Miles Davis/Kind of Blue/01 - So What.flac',
            matchReason: 'Same artist, album, title & duration',
          ),
          IngestDuplicateMatchDto(
            sourcePath: '/tmp/drop/02.flac',
            displayLabel: '02 - Freddie Freeloader.flac',
            matchedLibraryRelPath:
                'Miles Davis/Kind of Blue/02 - Freddie Freeloader.flac',
            matchReason: 'Same artist, album, title & duration',
          ),
        ],
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: TagDeckTheme.dark(),
          home: Scaffold(
            body: Builder(
              builder: (ctx) => Center(
                child: ElevatedButton(
                  onPressed: () async {
                    result = await showDialog<IngestPrecheckDecision>(
                      context: ctx,
                      builder: (_) => IngestPrecheckDialog(
                        report: report,
                        initialMoveSources: false,
                      ),
                    );
                  },
                  child: const Text('Open'),
                ),
              ),
            ),
          ),
        ),
      );

      await tester.tap(find.text('Open'));
      await tester.pumpAndSettle();

      expect(find.text('Already in Your Collection'), findsOneWidget);
      expect(find.text('01 - So What.flac'), findsOneWidget);
      expect(find.text('Skip Existing (1 new)'), findsOneWidget);

      // Switch transfer mode from Copy to Move
      await tester.tap(find.text('Move'));
      await tester.pumpAndSettle();

      // Click Skip Existing
      await tester.tap(find.byKey(const ValueKey('precheck-skip-btn')));
      await tester.pumpAndSettle();

      expect(result, isNotNull);
      expect(result!.action, IngestPrecheckAction.skipExisting);
      expect(result!.moveSources, isTrue);
    },
  );

  testWidgets(
    'IngestPrecheckDialog Cancel aborts import cleanly',
    (WidgetTester tester) async {
      IngestPrecheckDecision? result;
      final report = IngestPrecheckReportDto(
        totalCandidates: BigInt.from(2),
        newCandidates: BigInt.zero,
        matchingFolders: const <String>['Miles Davis/Kind of Blue'],
        duplicateMatches: const <IngestDuplicateMatchDto>[
          IngestDuplicateMatchDto(
            sourcePath: '/tmp/drop/01.flac',
            displayLabel: '01.flac',
            matchedLibraryRelPath: 'Miles Davis/Kind of Blue/01.flac',
            matchReason: 'Same artist, album, title & duration',
          ),
          IngestDuplicateMatchDto(
            sourcePath: '/tmp/drop/02.flac',
            displayLabel: '02.flac',
            matchedLibraryRelPath: 'Miles Davis/Kind of Blue/02.flac',
            matchReason: 'Same artist, album, title & duration',
          ),
        ],
      );

      await tester.pumpWidget(
        MaterialApp(
          theme: TagDeckTheme.dark(),
          home: Scaffold(
            body: Builder(
              builder: (ctx) => Center(
                child: ElevatedButton(
                  onPressed: () async {
                    result = await showDialog<IngestPrecheckDecision>(
                      context: ctx,
                      builder: (_) => IngestPrecheckDialog(
                        report: report,
                        initialMoveSources: true,
                      ),
                    );
                  },
                  child: const Text('Open'),
                ),
              ),
            ),
          ),
        ),
      );

      await tester.tap(find.text('Open'));
      await tester.pumpAndSettle();

      // No Skip Existing button when newCandidates == 0
      expect(find.byKey(const ValueKey('precheck-skip-btn')), findsNothing);

      await tester.tap(find.byKey(const ValueKey('precheck-cancel-btn')));
      await tester.pumpAndSettle();

      expect(result, isNotNull);
      expect(result!.action, IngestPrecheckAction.cancel);
    },
  );
}
