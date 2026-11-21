import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:tagdeck/main.dart';
import 'package:tagdeck/src/rust/frb_generated.dart';

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();
  setUpAll(() async => await RustLib.init());
  testWidgets('App boots with initialized RustLib', (WidgetTester tester) async {
    await tester.pumpWidget(const TagDeckApp());
    await tester.pumpAndSettle();
    expect(find.text('Open a Music Folder to Begin'), findsOneWidget);
  });
}
