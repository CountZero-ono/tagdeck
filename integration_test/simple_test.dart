import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:tagdeck/main.dart';
import 'package:tagdeck/src/rust/frb_generated.dart';

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();
  setUpAll(() async => await RustLib.init());
  testWidgets('Can call rust spike FFI', (WidgetTester tester) async {
    await tester.pumpWidget(const TagDeckSpikeApp());
    await tester.pumpAndSettle();
    expect(find.textContaining('tagdeck_core Rust FFI online'), findsOneWidget);
  });
}
