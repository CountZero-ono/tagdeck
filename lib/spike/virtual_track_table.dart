import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:tagdeck/src/rust/api/spike.dart';

class TableSelectionState {
  bool _allSelected = false;
  final Set<int> _exceptions = <int>{};
  int? anchorIndex;
  int? focusedIndex;

  bool isSelected(int index) =>
      _allSelected ? !_exceptions.contains(index) : _exceptions.contains(index);

  int selectedCount(int totalCount) =>
      _allSelected ? math.max(0, totalCount - _exceptions.length) : _exceptions.length;

  void selectSingle(int index) {
    _allSelected = false;
    _exceptions
      ..clear()
      ..add(index);
    anchorIndex = index;
    focusedIndex = index;
  }

  void toggle(int index) {
    if (!_exceptions.remove(index)) {
      _exceptions.add(index);
    }
    anchorIndex = index;
    focusedIndex = index;
  }

  void selectRange(int from, int to, int totalCount) {
    final start = math.max(0, math.min(from, to));
    final end = math.min(totalCount - 1, math.max(from, to));
    if (start > end || totalCount <= 0) {
      return;
    }
    if (start == 0 && end == totalCount - 1) {
      _allSelected = true;
      _exceptions.clear();
    } else {
      _allSelected = false;
      _exceptions.clear();
      for (var i = start; i <= end; i++) {
        _exceptions.add(i);
      }
    }
    focusedIndex = to.clamp(0, totalCount - 1);
  }

  void selectAll(int totalCount) {
    if (totalCount <= 0) return;
    _allSelected = true;
    _exceptions.clear();
    anchorIndex ??= 0;
    focusedIndex ??= 0;
  }

  void clear() {
    _allSelected = false;
    _exceptions.clear();
    anchorIndex = null;
    focusedIndex = null;
  }
}

class VirtualTrackTableController {
  _VirtualTrackTableState? _state;

  void _attach(_VirtualTrackTableState state) {
    _state = state;
  }

  void _detach(_VirtualTrackTableState state) {
    if (_state == state) {
      _state = null;
    }
  }

  void jumpToRow(int index) => _state?.jumpToRow(index);

  void clearSelection() => _state?.clearSelection();

  void selectAll() => _state?.selectAllRows();
}

class _ColumnSpec {
  _ColumnSpec({
    required this.label,
    required this.width,
    this.alignRight = false,
  });

  final String label;
  double width;
  final bool alignRight;
}

class VirtualTrackTable extends StatefulWidget {
  const VirtualTrackTable({
    super.key,
    required this.tracks,
    this.controller,
    this.onSelectionChanged,
  });

  final List<SpikeTrack> tracks;
  final VirtualTrackTableController? controller;
  final void Function(int selectedCount, int? focusedIndex)? onSelectionChanged;

  @override
  State<VirtualTrackTable> createState() => _VirtualTrackTableState();
}

class _VirtualTrackTableState extends State<VirtualTrackTable> {
  static const double _rowHeight = 26.0;
  static const double _headerHeight = 30.0;
  static const double _minColWidth = 48.0;

  final TableSelectionState _selection = TableSelectionState();
  final ScrollController _verticalController = ScrollController();
  final ScrollController _headerHController = ScrollController();
  final ScrollController _bodyHController = ScrollController();
  final FocusNode _focusNode = FocusNode(debugLabel: 'VirtualTrackTable');

  bool _syncingHorizontal = false;
  double _lastViewportHeight = 400.0;

  late final List<_ColumnSpec> _columns = [
    _ColumnSpec(label: '#', width: 56, alignRight: true),
    _ColumnSpec(label: 'Title', width: 360),
    _ColumnSpec(label: 'Artist', width: 240),
    _ColumnSpec(label: 'Album', width: 280),
    _ColumnSpec(label: 'Genre', width: 170),
    _ColumnSpec(label: 'Year', width: 64, alignRight: true),
    _ColumnSpec(label: 'Format', width: 108),
    _ColumnSpec(label: 'Duration', width: 84, alignRight: true),
  ];

  double get _totalColumnsWidth =>
      _columns.fold(0.0, (sum, col) => sum + col.width);

  @override
  void initState() {
    super.initState();
    widget.controller?._attach(this);
    _bodyHController.addListener(_syncHeaderToBody);
  }

  @override
  void didUpdateWidget(covariant VirtualTrackTable oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.controller != widget.controller) {
      oldWidget.controller?._detach(this);
      widget.controller?._attach(this);
    }
  }

  @override
  void dispose() {
    widget.controller?._detach(this);
    _bodyHController.removeListener(_syncHeaderToBody);
    _verticalController.dispose();
    _headerHController.dispose();
    _bodyHController.dispose();
    _focusNode.dispose();
    super.dispose();
  }

  void _syncHeaderToBody() {
    if (_syncingHorizontal || !_headerHController.hasClients) return;
    _syncingHorizontal = true;
    final target = _bodyHController.offset.clamp(
      _headerHController.position.minScrollExtent,
      _headerHController.position.maxScrollExtent,
    );
    _headerHController.jumpTo(target);
    _syncingHorizontal = false;
  }

  void _notifySelection() {
    widget.onSelectionChanged?.call(
      _selection.selectedCount(widget.tracks.length),
      _selection.focusedIndex,
    );
  }

  void jumpToRow(int index) {
    if (widget.tracks.isEmpty || !_verticalController.hasClients) return;
    final clamped = index.clamp(0, widget.tracks.length - 1);
    final maxExtent = _verticalController.position.maxScrollExtent;
    final targetOffset = (clamped * _rowHeight).clamp(0.0, maxExtent);
    _verticalController.jumpTo(targetOffset);
    setState(() {
      _selection.selectSingle(clamped);
    });
    _notifySelection();
    _focusNode.requestFocus();
  }

  void clearSelection() {
    setState(() {
      _selection.clear();
    });
    _notifySelection();
  }

  void selectAllRows() {
    setState(() {
      _selection.selectAll(widget.tracks.length);
    });
    _notifySelection();
  }

  void _ensureRowVisible(int index) {
    if (!_verticalController.hasClients) return;
    final rowTop = index * _rowHeight;
    final rowBottom = rowTop + _rowHeight;
    final currentOffset = _verticalController.offset;
    final viewportHeight = _verticalController.position.viewportDimension;

    if (rowTop < currentOffset) {
      _verticalController.jumpTo(rowTop);
    } else if (rowBottom > currentOffset + viewportHeight) {
      _verticalController.jumpTo(
        (rowBottom - viewportHeight)
            .clamp(0.0, _verticalController.position.maxScrollExtent),
      );
    }
  }

  void _handleRowTap(int index) {
    _focusNode.requestFocus();
    final keyboard = HardwareKeyboard.instance;
    final isShift = keyboard.isShiftPressed;
    final isCtrlOrMeta =
        keyboard.isControlPressed || keyboard.isMetaPressed;

    setState(() {
      if (isShift) {
        final anchor = _selection.anchorIndex ?? index;
        _selection.anchorIndex = anchor;
        _selection.selectRange(anchor, index, widget.tracks.length);
      } else if (isCtrlOrMeta) {
        _selection.toggle(index);
      } else {
        _selection.selectSingle(index);
      }
    });
    _notifySelection();
  }

  KeyEventResult _handleKeyEvent(FocusNode node, KeyEvent event) {
    if (event is! KeyDownEvent && event is! KeyRepeatEvent) {
      return KeyEventResult.ignored;
    }
    if (widget.tracks.isEmpty) {
      return KeyEventResult.ignored;
    }

    final keyboard = HardwareKeyboard.instance;
    final isCtrlOrMeta =
        keyboard.isControlPressed || keyboard.isMetaPressed;
    final isShift = keyboard.isShiftPressed;
    final total = widget.tracks.length;

    if (isCtrlOrMeta && event.logicalKey == LogicalKeyboardKey.keyA) {
      setState(() {
        _selection.selectAll(total);
      });
      _notifySelection();
      return KeyEventResult.handled;
    }

    final pageRows = math.max(1, (_lastViewportHeight / _rowHeight).floor() - 1);
    final current = _selection.focusedIndex ?? 0;
    int? next;

    if (event.logicalKey == LogicalKeyboardKey.arrowDown) {
      next = math.min(total - 1, current + 1);
    } else if (event.logicalKey == LogicalKeyboardKey.arrowUp) {
      next = math.max(0, current - 1);
    } else if (event.logicalKey == LogicalKeyboardKey.pageDown) {
      next = math.min(total - 1, current + pageRows);
    } else if (event.logicalKey == LogicalKeyboardKey.pageUp) {
      next = math.max(0, current - pageRows);
    } else if (event.logicalKey == LogicalKeyboardKey.home) {
      next = 0;
    } else if (event.logicalKey == LogicalKeyboardKey.end) {
      next = total - 1;
    } else if (event.logicalKey == LogicalKeyboardKey.escape) {
      clearSelection();
      return KeyEventResult.handled;
    }

    if (next == null) {
      return KeyEventResult.ignored;
    }

    setState(() {
      if (isShift) {
        final anchor = _selection.anchorIndex ?? current;
        _selection.anchorIndex = anchor;
        _selection.selectRange(anchor, next!, total);
      } else {
        _selection.selectSingle(next!);
      }
    });
    _ensureRowVisible(next);
    _notifySelection();
    return KeyEventResult.handled;
  }

  String _formatDuration(int totalSeconds) {
    final minutes = totalSeconds ~/ 60;
    final seconds = totalSeconds % 60;
    return '$minutes:${seconds.toString().padLeft(2, '0')}';
  }

  Widget _buildHeader(double contentWidth) {
    return Container(
      height: _headerHeight,
      width: contentWidth,
      decoration: const BoxDecoration(
        color: Color(0xFF1E222A),
        border: Border(
          bottom: BorderSide(color: Color(0xFF313844), width: 1),
        ),
      ),
      child: Row(
        children: [
          for (var i = 0; i < _columns.length; i++) _buildHeaderCell(i),
        ],
      ),
    );
  }

  Widget _buildHeaderCell(int colIndex) {
    final col = _columns[colIndex];
    return SizedBox(
      width: col.width,
      height: _headerHeight,
      child: Stack(
        children: [
          Align(
            alignment:
                col.alignRight ? Alignment.centerRight : Alignment.centerLeft,
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 8),
              child: Text(
                col.label,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: const TextStyle(
                  fontSize: 12,
                  fontWeight: FontWeight.w600,
                  color: Color(0xFFC9D1D9),
                  letterSpacing: 0.2,
                ),
              ),
            ),
          ),
          Positioned(
            right: 0,
            top: 0,
            bottom: 0,
            width: 8,
            child: MouseRegion(
              cursor: SystemMouseCursors.resizeColumn,
              child: GestureDetector(
                behavior: HitTestBehavior.opaque,
                onHorizontalDragUpdate: (details) {
                  setState(() {
                    col.width = math.max(
                      _minColWidth,
                      col.width + details.delta.dx,
                    );
                  });
                },
                child: Center(
                  child: Container(
                    width: 1,
                    height: 16,
                    color: const Color(0xFF39414E),
                  ),
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildCell(
    String text,
    _ColumnSpec col, {
    bool tabular = false,
    Color? color,
  }) {
    return SizedBox(
      width: col.width,
      height: _rowHeight,
      child: Align(
        alignment:
            col.alignRight ? Alignment.centerRight : Alignment.centerLeft,
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 8),
          child: Text(
            text,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            softWrap: false,
            style: TextStyle(
              fontSize: 12.5,
              color: color ?? const Color(0xFFE6EDF3),
              fontFeatures:
                  tabular ? const [FontFeature.tabularFigures()] : null,
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildRow(int index, double contentWidth) {
    final track = widget.tracks[index];
    final selected = _selection.isSelected(index);
    final focused = _selection.focusedIndex == index;

    final Color bgColor;
    if (selected) {
      bgColor = const Color(0xFF214A7A);
    } else if (index.isEven) {
      bgColor = const Color(0xFF14171D);
    } else {
      bgColor = const Color(0xFF181C23);
    }

    return GestureDetector(
      behavior: HitTestBehavior.opaque,
      onTap: () => _handleRowTap(index),
      child: Container(
        width: contentWidth,
        height: _rowHeight,
        decoration: BoxDecoration(
          color: bgColor,
          border: focused
              ? const Border(
                  top: BorderSide(color: Color(0xFF58A6FF), width: 0.75),
                  bottom: BorderSide(color: Color(0xFF58A6FF), width: 0.75),
                )
              : null,
        ),
        child: Row(
          children: [
            _buildCell(
              '${track.id}',
              _columns[0],
              tabular: true,
              color: const Color(0xFF8B949E),
            ),
            _buildCell(track.title, _columns[1]),
            _buildCell(track.artist, _columns[2], color: const Color(0xFFD0D7DE)),
            _buildCell(track.album, _columns[3], color: const Color(0xFFB1BAC4)),
            _buildCell(track.genre, _columns[4], color: const Color(0xFF9EA7B3)),
            _buildCell(
              '${track.year}',
              _columns[5],
              tabular: true,
              color: const Color(0xFF9EA7B3),
            ),
            _buildCell(
              track.format,
              _columns[6],
              color: const Color(0xFF79C0FF),
            ),
            _buildCell(
              _formatDuration(track.durationSecs),
              _columns[7],
              tabular: true,
              color: const Color(0xFF8B949E),
            ),
          ],
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return Focus(
      focusNode: _focusNode,
      autofocus: true,
      onKeyEvent: _handleKeyEvent,
      child: LayoutBuilder(
        builder: (context, constraints) {
          final viewportWidth = constraints.maxWidth;
          final bodyHeight = math.max(0.0, constraints.maxHeight - _headerHeight);
          _lastViewportHeight = bodyHeight;
          final contentWidth = math.max(viewportWidth, _totalColumnsWidth);

          return Column(
            children: [
              SingleChildScrollView(
                scrollDirection: Axis.horizontal,
                physics: const NeverScrollableScrollPhysics(),
                controller: _headerHController,
                child: _buildHeader(contentWidth),
              ),
              Expanded(
                child: Scrollbar(
                  controller: _verticalController,
                  thumbVisibility: true,
                  interactive: true,
                  notificationPredicate: (notification) =>
                      notification.metrics.axis == Axis.vertical,
                  child: SingleChildScrollView(
                    scrollDirection: Axis.horizontal,
                    controller: _bodyHController,
                    child: SizedBox(
                      width: contentWidth,
                      height: bodyHeight,
                      child: ListView.builder(
                        controller: _verticalController,
                        itemExtent: _rowHeight,
                        itemCount: widget.tracks.length,
                        itemBuilder: (context, index) =>
                            _buildRow(index, contentWidth),
                      ),
                    ),
                  ),
                ),
              ),
            ],
          );
        },
      ),
    );
  }
}
