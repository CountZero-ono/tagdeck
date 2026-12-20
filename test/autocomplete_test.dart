import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tagdeck/theme/tagdeck_theme.dart';
import 'package:tagdeck/widgets/tag_autocomplete_field.dart';

void main() {
  test('foldDiacritics and rankAutocompleteCandidates rank prefix matches first', () {
    final candidates = <String>[
      'Johann Sebastian Bach',
      'Carl Philipp Emanuel Bach',
      'András Schiff',
      'Heinrich Schütz',
      'Friedrich Gulda',
    ];

    expect(
      rankAutocompleteCandidates(candidates, 'andras'),
      <String>['András Schiff'],
    );
    expect(
      rankAutocompleteCandidates(candidates, 'schutz'),
      <String>['Heinrich Schütz'],
    );
    // Prefix match ('Johann...') comes before substring match, and 'bach' matches both
    expect(
      rankAutocompleteCandidates(candidates, 'bach'),
      <String>['Johann Sebastian Bach', 'Carl Philipp Emanuel Bach'],
    );
    // Exact single match closes dropdown cleanly
    expect(
      rankAutocompleteCandidates(candidates, 'András Schiff'),
      isEmpty,
    );
  });

  test('multiValueSemicolon matches and replaces only the active segment', () {
    final candidates = <String>[
      'András Schiff',
      'Friedrich Gulda',
      'Tafelmusik',
    ];

    expect(
      rankAutocompleteCandidates(
        candidates,
        'Johann Sebastian Bach; andras',
        multiValueSemicolon: true,
      ),
      <String>['András Schiff'],
    );

    expect(
      applyAutocompleteSuggestion(
        'Johann Sebastian Bach; andras',
        'András Schiff',
        multiValueSemicolon: true,
      ),
      'Johann Sebastian Bach; András Schiff',
    );
  });

  testWidgets('TagAutocompleteField shows suggestions and applies selection on tap', (
    WidgetTester tester,
  ) async {
    final controller = TextEditingController();
    addTearDown(controller.dispose);
    String? lastChanged;
    var prefetched = false;

    await tester.pumpWidget(
      MaterialApp(
        theme: TagDeckTheme.dark(),
        home: Scaffold(
          body: SizedBox(
            width: 300,
            child: TagAutocompleteField(
              fieldKey: const ValueKey('ac-composer'),
              controller: controller,
              suggestionsProvider: () => const <String>[
                'Johann Sebastian Bach',
                'András Schiff',
                'Heinrich Schütz',
              ],
              onFocusPrefetch: () => prefetched = true,
              onChanged: (v) => lastChanged = v,
            ),
          ),
        ),
      ),
    );

    await tester.tap(find.byKey(const ValueKey('ac-composer')));
    await tester.pumpAndSettle();
    expect(prefetched, isTrue);

    await tester.enterText(find.byKey(const ValueKey('ac-composer')), 'johann');
    await tester.pumpAndSettle();

    expect(find.text('Johann Sebastian Bach'), findsOneWidget);
    await tester.tap(find.text('Johann Sebastian Bach'));
    await tester.pumpAndSettle();

    expect(controller.text, 'Johann Sebastian Bach');
    expect(lastChanged, 'Johann Sebastian Bach');
  });
}
