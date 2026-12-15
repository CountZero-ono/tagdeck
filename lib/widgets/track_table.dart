import 'dart:math' as math;

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tagdeck/state/tagdeck_backend.dart';
import 'package:tagdeck/theme/tagdeck_theme.dart';

class TableSelectionState {
  bool _allSelected = false;
  final Set<int> _exceptions = <int>{};
  int? anchorIndex;
  int? focusedIndex;

  bool isSelected(int index) =>
      _allSelected ? !_exceptions.contains(index) : _exceptions.contains(index);

  int selectedCount(int totalCount) =>
      _allSelected ? math.max(0, totalCount - _exceptions.length) : _exceptions.length;

  List<int> selectedIndices(int totalCount) {
    if (totalCount <= 0) return const <int>[];
    if (_allSelected) {
      final result = <int>[];
      for (var i = 0; i < totalCount; i++) {
        if (!_exceptions.contains(i)) {
          result.add(i);
        }
      }
      return result;
    }
    final sorted = _exceptions.where((i) => i >= 0 && i < totalCount).toList()
      ..sort();
    return sorted;
  }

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

  void selectRange(int from, int to, int totalCount, {bool additive = false}) {
    final start = math.max(0, math.min(from, to));
    final end = math.min(totalCount - 1, math.max(from, to));
    if (start > end || totalCount <= 0) {
      return;
    }
    if (start == 0 && end == totalCount - 1) {
      _allSelected = true;
      _exceptions.clear();
    } else if (additive && _allSelected) {
      for (var i = start; i <= end; i++) {
        _exceptions.remove(i);
      }
    } else if (additive) {
      for (var i = start; i <= end; i++) {
        _exceptions.add(i);
      }
    } else {
      _allSelected = false;
      _exceptions.clear();
      for (var i = start; i <= end; i++) {
        _exceptions.add(i);
      }
    }
    anchorIndex ??= from.clamp(0, totalCount - 1);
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

class TrackTableController {
  _TrackTableState? _state;

  void _attach(_TrackTableState state) => _state = state;

  void _detach(_TrackTableState state) {
    if (_state == state) _state = null;
  }

  void jumpToRow(int index) => _state?.jumpToRow(index);
  void clearSelection() => _state?.clearSelection();
  void selectAll() => _state?.selectAllRows();
}

class _ColumnSpec {
  _ColumnSpec({
    required this.label,
    required this.width,
    required this.sortField,
    this.alignRight = false,
  });

  final String label;
  double width;
  final TrackSortFieldDto sortField;
  final bool alignRight;
}

class TrackTable extends StatefulWidget {
  const TrackTable({
    super.key,
    required this.tracks,
    required this.sortBy,
    required this.sortDir,
    required this.onSortChanged,
    required this.onSelectionChanged,
    this.controller,
  });

  final List<TrackRowDto> tracks;
  final TrackSortFieldDto sortBy;
  final SortDirectionDto sortDir;
  final ValueChanged<TrackSortFieldDto> onSortChanged;
  final void Function(List<int> selectedIndices, int? focusedIndex)
      onSelectionChanged;
  final TrackTableController? controller;

  @override
  State<TrackTable> createState() => _TrackTableState();
}

class _TrackTableState extends State<TrackTable> {
  static const double _rowHeight = 26.0;
  static const double _headerHeight = 30.0;
  static const double _minColWidth = 44.0;

  final TableSelectionState _selection = TableSelectionState();
  final ScrollController _verticalController = ScrollController();
  final ScrollController _headerHController = ScrollController();
  final ScrollController _bodyHController = ScrollController();
  final FocusNode _focusNode = FocusNode(debugLabel: 'TrackTable');

  bool _syncingHorizontal = false;
  double _lastViewportHeight = 400.0;

  late final List<_ColumnSpec> _columns = [
    _ColumnSpec(
      label: '#',
      width: 48,
      sortField: TrackSortFieldDto.trackNumber,
      alignRight: true,
    ),
    _ColumnSpec(
      label: 'Disc',
      width: 48,
      sortField: TrackSortFieldDto.discNumber,
      alignRight: true,
    ),
    _ColumnSpec(
      label: 'Title',
      width: 280,
      sortField: TrackSortFieldDto.title,
    ),
    _ColumnSpec(
      label: 'Artist',
      width: 190,
      sortField: TrackSortFieldDto.artist,
    ),
    _ColumnSpec(
      label: 'Album',
      width: 220,
      sortField: TrackSortFieldDto.album,
    ),
    _ColumnSpec(
      label: 'Composer',
      width: 165,
      sortField: TrackSortFieldDto.composer,
    ),
    _ColumnSpec(
      label: 'Conductor',
      width: 155,
      sortField: TrackSortFieldDto.conductor,
    ),
    _ColumnSpec(
      label: 'Genre',
      width: 135,
      sortField: TrackSortFieldDto.genre,
    ),
    _ColumnSpec(
      label: 'Year',
      width: 58,
      sortField: TrackSortFieldDto.year,
      alignRight: true,
    ),
    _ColumnSpec(
      label: 'Format',
      width: 78,
      sortField: TrackSortFieldDto.format,
    ),
    _ColumnSpec(
      label: 'Time',
      width: 64,
      sortField: TrackSortFieldDto.durationMs,
      alignRight: true,
    ),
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
  void didUpdateWidget(covariant TrackTable oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.controller != widget.controller) {
      oldWidget.controller?._detach(this);
      widget.controller?._attach(this);
    }
    if (oldWidget.tracks != widget.tracks &&
        oldWidget.tracks.length != widget.tracks.length) {
      _selection.clear();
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
    widget.onSelectionChanged(
      _selection.selectedIndices(widget.tracks.length),
      _selection.focusedIndex,
    );
  }

  void jumpToRow(int index) {
    if (widget.tracks.isEmpty || !_verticalController.hasClients) return;
    final clamped = index.clamp(0, widget.tracks.length - 1);
    final maxExtent = _verticalController.position.maxScrollExtent;
    final targetOffset = (clamped * _rowHeight).clamp(0.0, maxExtent);
    _verticalController.jumpTo(targetOffset);
    setState(() => _selection.selectSingle(clamped));
    _notifySelection();
    _focusNode.requestFocus();
  }

  void clearSelection() {
    setState(() => _selection.clear());
    _notifySelection();
  }

  void selectAllRows() {
    setState(() => _selection.selectAll(widget.tracks.length));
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
    final kb = HardwareKeyboard.instance;
    final isShift = kb.isShiftPressed;
    final isCtrlOrMeta = kb.isControlPressed || kb.isMetaPressed;

    setState(() {
      if (isShift) {
        final anchor = _selection.anchorIndex ?? index;
        _selection.anchorIndex = anchor;
        _selection.selectRange(
          anchor,
          index,
          widget.tracks.length,
          additive: isCtrlOrMeta,
        );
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

    final kb = HardwareKeyboard.instance;
    final isCtrlOrMeta = kb.isControlPressed || kb.isMetaPressed;
    final isShift = kb.isShiftPressed;
    final total = widget.tracks.length;

    if (isCtrlOrMeta && event.logicalKey == LogicalKeyboardKey.keyA) {
      selectAllRows();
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

  String _formatDurationMs(BigInt durationMs) {
    final totalSeconds = durationMs.toInt() ~/ 1000;
    final minutes = totalSeconds ~/ 60;
    final seconds = totalSeconds % 60;
    return '$minutes:${seconds.toString().padLeft(2, '0')}';
  }

  Widget _buildHeader(TagDeckPalette p, double contentWidth) {
    return Container(
      height: _headerHeight,
      width: contentWidth,
      decoration: BoxDecoration(
        color: p.bgTableHeader,
        border: Border(
          bottom: BorderSide(color: p.border, width: 1),
        ),
      ),
      child: Row(
        children: [
          for (var i = 0; i < _columns.length; i++) _buildHeaderCell(p, i),
        ],
      ),
    );
  }

  Widget _buildHeaderCell(TagDeckPalette p, int colIndex) {
    final col = _columns[colIndex];
    final isSorted = widget.sortBy == col.sortField;

    return SizedBox(
      width: col.width,
      height: _headerHeight,
      child: Stack(
        children: [
          InkWell(
            onTap: () => widget.onSortChanged(col.sortField),
            child: Align(
              alignment:
                  col.alignRight ? Alignment.centerRight : Alignment.centerLeft,
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: 8),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Flexible(
                      child: Text(
                        col.label,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: TextStyle(
                          fontSize: 11.5,
                          fontWeight: FontWeight.w600,
                          color: isSorted ? p.accentText : p.textSecondary,
                          letterSpacing: 0.2,
                        ),
                      ),
                    ),
                    if (isSorted) ...[
                      const SizedBox(width: 3),
                      Icon(
                        widget.sortDir == SortDirectionDto.asc
                            ? Icons.arrow_drop_up
                            : Icons.arrow_drop_down,
                        size: 16,
                        color: p.accentText,
                      ),
                    ],
                  ],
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
                    color: p.borderStrong,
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
    TagDeckPalette p,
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
              color: color ?? p.textPrimary,
              fontFeatures:
                  tabular ? const [FontFeature.tabularFigures()] : null,
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildRow(TagDeckPalette p, int index, double contentWidth) {
    final t = widget.tracks[index];
    final selected = _selection.isSelected(index);
    final focused = _selection.focusedIndex == index;

    final Color bgColor;
    if (selected) {
      bgColor = p.bgSelected;
    } else if (index.isEven) {
      bgColor = p.bgRowEven;
    } else {
      bgColor = p.bgRowOdd;
    }

    final primaryFg = selected ? p.textOnSelected : p.textPrimary;
    final secondaryFg = selected ? p.textOnSelected : p.textSecondary;
    final mutedFg = selected ? p.textOnSelectedSubtle : p.textMuted;
    final formatFg = selected ? p.textOnSelectedSubtle : p.accentText;

    return GestureDetector(
      behavior: HitTestBehavior.opaque,
      onTap: () => _handleRowTap(index),
      child: Container(
        width: contentWidth,
        height: _rowHeight,
        decoration: BoxDecoration(
          color: bgColor,
          border: focused
              ? Border(
                  top: BorderSide(color: p.accent, width: 0.75),
                  bottom: BorderSide(color: p.accent, width: 0.75),
                )
              : null,
        ),
        child: Row(
          children: [
            _buildCell(
              p,
              t.trackNumber?.toString() ?? '',
              _columns[0],
              tabular: true,
              color: mutedFg,
            ),
            _buildCell(
              p,
              t.discNumber?.toString() ?? '',
              _columns[1],
              tabular: true,
              color: mutedFg,
            ),
            _buildCell(p, t.title ?? t.relPath, _columns[2], color: primaryFg),
            _buildCell(p, t.artist ?? '', _columns[3], color: secondaryFg),
            _buildCell(p, t.album ?? '', _columns[4], color: secondaryFg),
            _buildCell(p, t.composer ?? '', _columns[5], color: secondaryFg),
            _buildCell(p, t.conductor ?? '', _columns[6], color: mutedFg),
            _buildCell(p, t.genre ?? '', _columns[7], color: mutedFg),
            _buildCell(
              p,
              t.year?.toString() ?? '',
              _columns[8],
              tabular: true,
              color: mutedFg,
            ),
            _buildCell(p, t.format, _columns[9], color: formatFg),
            _buildCell(
              p,
              _formatDurationMs(t.durationMs),
              _columns[10],
              tabular: true,
              color: mutedFg,
            ),
          ],
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final p = TagDeckPalette.of(context);

    return Focus(
      focusNode: _focusNode,
      onKeyEvent: _handleKeyEvent,
      child: LayoutBuilder(
        builder: (context, constraints) {
          final viewportWidth = constraints.maxWidth;
          final bodyHeight =
              math.max(0.0, constraints.maxHeight - _headerHeight);
          _lastViewportHeight = bodyHeight;
          final contentWidth = math.max(viewportWidth, _totalColumnsWidth);

          return Column(
            children: [
              SingleChildScrollView(
                scrollDirection: Axis.horizontal,
                physics: const NeverScrollableScrollPhysics(),
                controller: _headerHController,
                child: _buildHeader(p, contentWidth),
              ),
              Expanded(
                child: Scrollbar(
                  controller: _bodyHController,
                  thumbVisibility: true,
                  interactive: true,
                  scrollbarOrientation: ScrollbarOrientation.bottom,
                  notificationPredicate: (notification) =>
                      notification.metrics.axis == Axis.horizontal,
                  child: Scrollbar(
                    controller: _verticalController,
                    thumbVisibility: true,
                    interactive: true,
                    notificationPredicate: (notification) =>
                        notification.metrics.axis == Axis.vertical,
                    child: SingleChildScrollView(
                      scrollDirection: Axis.horizontal,
                      controller: _bodyHController,
                      padding: const EdgeInsets.only(bottom: 10, right: 10),
                      child: SizedBox(
                        width: contentWidth,
                        height: bodyHeight,
                        child: widget.tracks.isEmpty
                            ? Center(
                                child: Text(
                                  'No tracks match the current filters.',
                                  style: TextStyle(
                                    fontSize: 13,
                                    color: p.textFaint,
                                  ),
                                ),
                              )
                            : ListView.builder(
                                controller: _verticalController,
                                itemExtent: _rowHeight,
                                itemCount: widget.tracks.length,
                                itemBuilder: (context, index) =>
                                    _buildRow(p, index, contentWidth),
                              ),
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
