import 'package:flutter/services.dart';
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
            matchedLibraryTrackId: 101,
            matchedLibraryRelPath: 'Miles Davis/Kind of Blue/01 - So What.mp3',
            matchReason: 'Same artist, album, title & duration',
            incomingSpec: 'FLAC • 16-bit/44.1kHz',
            existingSpec: 'MP3 • 320 kbps',
            isQualityUpgrade: true,
          ),
          IngestDuplicateMatchDto(
            sourcePath: '/tmp/drop/02.flac',
            displayLabel: '02 - Freddie Freeloader.flac',
            matchedLibraryTrackId: 102,
            matchedLibraryRelPath:
                'Miles Davis/Kind of Blue/02 - Freddie Freeloader.mp3',
            matchReason: 'Same artist, album, title & duration',
            incomingSpec: 'FLAC • 16-bit/44.1kHz',
            existingSpec: 'MP3 • 320 kbps',
            isQualityUpgrade: true,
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
      expect(find.text('Upgrade'), findsNWidgets(2));
      expect(find.text('Skip Existing (1 new)'), findsOneWidget);
      expect(find.text('Replace (Quarantine 2 Old)'), findsOneWidget);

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
            matchedLibraryTrackId: 201,
            matchedLibraryRelPath: 'Miles Davis/Kind of Blue/01.mp3',
            matchReason: 'Same artist, album, title & duration',
            incomingSpec: 'FLAC • 16-bit/44.1kHz',
            existingSpec: 'MP3 • 320 kbps',
            isQualityUpgrade: true,
          ),
          IngestDuplicateMatchDto(
            sourcePath: '/tmp/drop/02.flac',
            displayLabel: '02.flac',
            matchedLibraryTrackId: 202,
            matchedLibraryRelPath: 'Miles Davis/Kind of Blue/02.mp3',
            matchReason: 'Same artist, album, title & duration',
            incomingSpec: 'FLAC • 16-bit/44.1kHz',
            existingSpec: 'MP3 • 320 kbps',
            isQualityUpgrade: true,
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

  testWidgets(
    'Delete key edits text inside focused TextField instead of being swallowed by workspace Focus handler',
    (WidgetTester tester) async {
      var workspaceDeleteTriggered = false;
      final ctrl = TextEditingController(text: 'Hello World');
      addTearDown(ctrl.dispose);

      bool isTextFieldFocused() {
        final focus = FocusManager.instance.primaryFocus;
        final ctx = focus?.context;
        if (ctx == null) return false;
        if (ctx.widget is EditableText) return true;
        return ctx.findAncestorWidgetOfExactType<EditableText>() != null;
      }

      await tester.pumpWidget(
        MaterialApp(
          theme: TagDeckTheme.dark(),
          home: Focus(
            canRequestFocus: false,
            skipTraversal: true,
            onKeyEvent: (node, event) {
              if (event is KeyDownEvent &&
                  event.logicalKey == LogicalKeyboardKey.delete &&
                  !isTextFieldFocused()) {
                workspaceDeleteTriggered = true;
                return KeyEventResult.handled;
              }
              return KeyEventResult.ignored;
            },
            child: Scaffold(
              body: TextField(
                key: const ValueKey('test-field'),
                controller: ctrl,
              ),
            ),
          ),
        ),
      );

      await tester.tap(find.byKey(const ValueKey('test-field')));
      await tester.pumpAndSettle();
      ctrl.selection = const TextSelection(baseOffset: 0, extentOffset: 6);
      await tester.pump();

      await tester.sendKeyEvent(LogicalKeyboardKey.delete);
      await tester.pumpAndSettle();

      expect(workspaceDeleteTriggered, isFalse);
      expect(ctrl.text, 'World');
    },
  );
}
