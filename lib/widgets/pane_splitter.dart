import 'package:flutter/gestures.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tagdeck/theme/tagdeck_theme.dart';

/// Draggable 6px splitter bar between adjacent panes.
///
/// `Axis.horizontal` draws a horizontal divider dragged vertically to resize
/// stacked panes (e.g. Column Browser above Track Table).
/// `Axis.vertical` draws a vertical divider dragged horizontally to resize
/// side-by-side panes (e.g. Sidebar, Inspector, or individual browser panes).
class PaneSplitter extends StatefulWidget {
  const PaneSplitter({
    super.key,
    required this.axis,
    required this.onDelta,
    this.onDragEnd,
  });

  final Axis axis;
  final ValueChanged<double> onDelta;
  final VoidCallback? onDragEnd;

  @override
  State<PaneSplitter> createState() => _PaneSplitterState();
}

class _PaneSplitterState extends State<PaneSplitter> {
  bool _hovered = false;
  bool _dragging = false;

  @override
  Widget build(BuildContext context) {
    final p = TagDeckPalette.of(context);
    final isHorizontalBar = widget.axis == Axis.horizontal;
    final active = _hovered || _dragging;

    return MouseRegion(
      cursor: isHorizontalBar
          ? SystemMouseCursors.resizeRow
          : SystemMouseCursors.resizeColumn,
      onEnter: (_) => setState(() => _hovered = true),
      onExit: (_) => setState(() => _hovered = false),
      child: GestureDetector(
        behavior: HitTestBehavior.translucent,
        dragStartBehavior: DragStartBehavior.down,
        onVerticalDragStart: isHorizontalBar
            ? (_) => setState(() => _dragging = true)
            : null,
        onVerticalDragUpdate: isHorizontalBar
            ? (details) => widget.onDelta(details.delta.dy)
            : null,
        onVerticalDragEnd: isHorizontalBar
            ? (_) {
                setState(() => _dragging = false);
                widget.onDragEnd?.call();
              }
            : null,
        onVerticalDragCancel: isHorizontalBar
            ? () {
                setState(() => _dragging = false);
                widget.onDragEnd?.call();
              }
            : null,
        onHorizontalDragStart: !isHorizontalBar
            ? (_) => setState(() => _dragging = true)
            : null,
        onHorizontalDragUpdate: !isHorizontalBar
            ? (details) => widget.onDelta(details.delta.dx)
            : null,
        onHorizontalDragEnd: !isHorizontalBar
            ? (_) {
                setState(() => _dragging = false);
                widget.onDragEnd?.call();
              }
            : null,
        onHorizontalDragCancel: !isHorizontalBar
            ? () {
                setState(() => _dragging = false);
                widget.onDragEnd?.call();
              }
            : null,
        child: SizedBox(
          height: isHorizontalBar ? 6 : double.infinity,
          width: isHorizontalBar ? double.infinity : 6,
          child: Center(
            child: AnimatedContainer(
              duration: const Duration(milliseconds: 90),
              height: isHorizontalBar ? (active ? 2 : 1) : double.infinity,
              width: isHorizontalBar ? double.infinity : (active ? 2 : 1),
              color: active ? p.accent : p.border,
            ),
          ),
        ),
      ),
    );
  }
}
