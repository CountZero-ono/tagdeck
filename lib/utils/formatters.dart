/// Formats elapsed durations cleanly for toolbar & scan status readouts.
String formatDurationMs(int ms) {
  if (ms < 0) ms = 0;
  if (ms < 1000) {
    return '${ms}ms';
  }
  if (ms < 60000) {
    return '${(ms / 1000.0).toStringAsFixed(1)}s';
  }
  if (ms < 3600000) {
    final m = ms ~/ 60000;
    final s = (ms % 60000) / 1000.0;
    return '${m}m ${s.toStringAsFixed(1)}s';
  }
  final h = ms ~/ 3600000;
  final m = (ms % 3600000) ~/ 60000;
  return '${h}h ${m.toString().padLeft(2, '0')}m';
}

/// Formats integers with thousands separators (`46387` -> `46,387`).
String formatCount(int n) {
  final negative = n < 0;
  final digits = (negative ? -n : n).toString();
  final buf = StringBuffer();
  for (var i = 0; i < digits.length; i++) {
    final fromRight = digits.length - i;
    if (i > 0 && fromRight % 3 == 0) {
      buf.write(',');
    }
    buf.write(digits[i]);
  }
  return negative ? '-$buf' : buf.toString();
}
