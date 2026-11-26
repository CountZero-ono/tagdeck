// Generates the README screenshots in docs/screenshots/.
//
// Run (Linux):
//   TAGDECK_SHOT_DB=/path/to/copy-of-library.sqlite \
//   TAGDECK_SHOT_ROOT=/mnt/Music \
//   flutter test integration_test/readme_screenshots_test.dart -d linux
//
// Read-only by design: it never commits a tag batch. Point TAGDECK_SHOT_DB at
// a *copy* of your index so the real one is untouched as well.
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tagdeck/main.dart';
import 'package:tagdeck/src/rust/frb_generated.dart';
import 'package:tagdeck/state/inspector_model.dart';
import 'package:tagdeck/state/library_controller.dart';
import 'package:tagdeck/state/tagdeck_backend.dart';
import 'package:tagdeck/theme/tagdeck_theme.dart';
import 'package:tagdeck/widgets/column_browser.dart';
import 'package:tagdeck/widgets/dry_run_preview_dialog.dart';
import 'package:tagdeck/widgets/track_table.dart';

final _boundaryKey = GlobalKey();
final _outDir = Directory('docs/screenshots');

Future<void> _wait(WidgetTester tester, [int ms = 800]) async {
  final steps = (ms / 100).ceil();
  for (var i = 0; i < steps; i++) {
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 100)),
    );
    await tester.pump();
  }
}

Future<void> _waitFor(
  WidgetTester tester,
  bool Function() done, {
  int timeoutMs = 20000,
}) async {
  final end = DateTime.now().add(Duration(milliseconds: timeoutMs));
  while (!done() && DateTime.now().isBefore(end)) {
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 150)),
    );
    await tester.pump();
  }
}

Future<void> _shot(WidgetTester tester, String name) async {
  await _wait(tester, 900);
  final boundary = _boundaryKey.currentContext!.findRenderObject()!
      as RenderRepaintBoundary;
  await tester.runAsync(() async {
    final image = await boundary.toImage(pixelRatio: 2);
    final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
    _outDir.createSync(recursive: true);
    File('${_outDir.path}/$name.png')
        .writeAsBytesSync(bytes!.buffer.asUint8List());
  });
  // ignore: avoid_print
  print('saved $name.png');
}

/// Selects [value] in browser pane [pane] and centers the highlighted row.
Future<void> _pick(
  WidgetTester tester,
  LibraryController c,
  int pane,
  String value,
) async {
  await c.selectPaneBucket(pane, value);
  await _wait(tester, 400);
  final idx = c.paneBuckets[pane].indexWhere((b) => b.value == value);
  final list = find
      .descendant(
        of: find.byType(ColumnBrowser),
        matching: find.byType(ListView),
      )
      .at(pane);
  final scrollable =
      find.descendant(of: list, matching: find.byType(Scrollable)).first;
  if (idx >= 0) {
    final state = tester.state<ScrollableState>(scrollable);
    final target =
        ((idx - 3) * 23.0).clamp(0.0, state.position.maxScrollExtent);
    state.position.jumpTo(target);
    await tester.pump();
  }
  await _wait(tester, 250);
}

Future<void> _tapRow(
  WidgetTester tester,
  String title, {
  bool shift = false,
}) async {
  final row = find
      .descendant(of: find.byType(TrackTable), matching: find.text(title))
      .first;
  if (shift) await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
  await tester.tap(row);
  if (shift) await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
  await _wait(tester, 1200); // let cover art load from the share
}

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();
  setUpAll(() async => RustLib.init());

  testWidgets('README screenshots', (tester) async {
    final db = Platform.environment['TAGDECK_SHOT_DB'];
    final root = Platform.environment['TAGDECK_SHOT_ROOT'] ?? '/mnt/Music';
    expect(db, isNotNull, reason: 'Set TAGDECK_SHOT_DB to a copy of the index');

    final c = LibraryController(
      backend: const FrbTagDeckBackend(),
      dbPathResolver: () => db!,
    ); // no prefsPathResolver => real ui_prefs.json is never written

    await tester.pumpWidget(
      RepaintBoundary(
        key: _boundaryKey,
        child: ListenableBuilder(
          listenable: c,
          builder: (_, _) => MaterialApp(
            debugShowCheckedModeBanner: false,
            theme: TagDeckTheme.light(),
            darkTheme: TagDeckTheme.dark(),
            themeMode: c.themeMode,
            home: TagDeckWorkspace(controller: c),
          ),
        ),
      ),
    );
    c.setThemeMode(ThemeMode.dark);
    await c.openCachedLibrary(root);
    await _wait(tester, 1200);

    // 1. Hero: Jazz -> Wayne Shorter -> Speak No Evil
    await _pick(tester, c, 0, 'Jazz');
    await _pick(tester, c, 1, 'Wayne Shorter');
    await _pick(tester, c, 2, 'Speak No Evil');
    await _tapRow(tester, c.tracks.first.title!);
    await _shot(tester, '01-library');

    // 2. Cloud lookup on the whole album
    c.updateSelectionByIndices(
      List<int>.generate(c.tracks.length, (i) => i),
      0,
    );
    await _wait(tester, 400);
    await tester.tap(find.byKey(const ValueKey('toolbar-cloud-tag-btn')));
    await _wait(tester, 600);
    await tester.tap(find.byKey(const ValueKey('cloud-search-btn')));
    final dialog = find.byType(Dialog);
    final results =
        find.descendant(of: dialog, matching: find.byType(ListTile));
    await _waitFor(tester, () => results.evaluate().isNotEmpty);
    if (results.evaluate().isNotEmpty) {
      await tester.tap(results.first);
      await _waitFor(
        tester,
        () => find.text('Protect Classical').evaluate().isNotEmpty,
      );
      await _shot(tester, '03-catalogue-lookup');
    }
    await tester.tap(find.text('Cancel').last);
    await _wait(tester, 500);

    // 3. Classical 4-pane: Genre -> Composer -> Album Artist -> Album
    await c.clearAllBrowserFilters();
    await c.changeBrowserDimension(1, BrowserDimensionDto.composer);
    await c.changeBrowserDimension(2, BrowserDimensionDto.albumArtist);
    await c.addBrowserPane(BrowserDimensionDto.album);
    await _wait(tester, 500);
    await _pick(tester, c, 0, 'Opera');
    await _pick(tester, c, 1, 'Giuseppe Verdi');
    final karajanBucket = c.paneBuckets[2]
        .firstWhere((b) => b.value.contains('Karajan'))
        .value;
    await _pick(tester, c, 2, karajanBucket);
    await _pick(tester, c, 3, 'Aida');
    await _tapRow(tester, c.tracks.first.title!);
    await _shot(tester, '02-classical');

    // 4. Preview a bulk fix (never committed)
    await c.applyStandardPreset();
    await _wait(tester, 500);
    await _pick(tester, c, 0, 'Jazz');
    await _pick(tester, c, 1, 'Grover Washington Jr');
    await _pick(tester, c, 2, 'Soulful Strut');
    await _tapRow(tester, c.tracks.first.title!);
    c.updateSelectionByIndices(
      List<int>.generate(c.tracks.length, (i) => i),
      0,
    );
    await _wait(tester, 400);
    c.inspectorDraft.setField(TagFieldKey.artist, 'Grover Washington, Jr.');
    c.inspectorDraft
        .setField(TagFieldKey.albumArtist, 'Grover Washington, Jr.');
    c.notifyListeners();
    await _wait(tester, 400);
    final preview = await c.previewInspectorChanges();
    expect(preview, isNotNull, reason: c.errorMessage);
    final ctx = tester.element(find.byType(TagDeckWorkspace));
    showDialog<bool>(
      context: ctx,
      builder: (_) => DryRunPreviewDialog(preview: preview!),
    );
    await _shot(tester, '04-preview');
    Navigator.of(ctx).pop(false);
    await c.discardPlan(preview!.planId);
    await _wait(tester, 300);
  });
}
