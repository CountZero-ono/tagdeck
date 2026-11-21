import 'package:material_ui/material_ui.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:tagdeck/spike/virtual_track_table.dart';
import 'package:tagdeck/src/rust/api/spike.dart';

void main() {
  test('TableSelectionState supports single, range, toggle, and O(1) selectAll', () {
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

    state.toggle(42);
    expect(state.selectedCount(100000), 99999);
    expect(state.isSelected(42), isFalse);

    state.clear();
    expect(state.selectedCount(100000), 0);
  });

  testWidgets('VirtualTrackTable renders synthetic tracks and selects row on tap', (
    WidgetTester tester,
  ) async {
    final tracks = List<SpikeTrack>.generate(
      50,
      (i) => SpikeTrack(
        id: i + 1,
        trackNumber: i + 1,
        title: 'Vivaldi: Track ${i + 1}',
        artist: 'Il Giardino Armonico',
        album: 'The Four Seasons',
        genre: 'Classical',
        year: 1994,
        format: 'FLAC 24/96',
        durationSecs: 210,
      ),
    );

    var reportedCount = 0;
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: VirtualTrackTable(
            tracks: tracks,
            onSelectionChanged: (count, _) => reportedCount = count,
          ),
        ),
      ),
    );

    expect(find.text('Vivaldi: Track 1'), findsOneWidget);
    await tester.tap(find.text('Vivaldi: Track 1'));
    await tester.pump();
    expect(reportedCount, 1);
  });
}
