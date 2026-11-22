import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tagdeck/state/library_controller.dart';
import 'package:tagdeck/state/tagdeck_backend.dart';
import 'package:tagdeck/utils/formatters.dart';
import 'package:tagdeck/widgets/pane_splitter.dart';

class ColumnBrowser extends StatelessWidget {
  const ColumnBrowser({
    super.key,
    required this.controller,
  });

  final LibraryController controller;

  @override
  Widget build(BuildContext context) {
    final dims = controller.browserDimensions;
    final sideMode = controller.browserOnSide;

    return Container(
      height: sideMode ? null : controller.browserHeight,
      width: sideMode ? controller.browserSideWidth : null,
      decoration: BoxDecoration(
        color: const Color(0xFF12161D),
        border: Border(
          bottom: sideMode
              ? BorderSide.none
              : const BorderSide(color: Color(0xFF282E38), width: 1),
          right: sideMode
              ? const BorderSide(color: Color(0xFF282E38), width: 1)
              : BorderSide.none,
        ),
      ),
      child: Column(
        children: [
          _buildBrowserToolbar(),
          Expanded(
            child: sideMode
                ? Column(
                    children: [
                      for (var i = 0; i < dims.length; i++) ...[
                        Expanded(child: _buildPane(context, i)),
                        if (i + 1 < dims.length)
                          const Divider(height: 1, color: Color(0xFF282E38)),
                      ],
                    ],
                  )
                : _buildHorizontalPanes(context, dims),
          ),
        ],
      ),
    );
  }

  Widget _buildHorizontalPanes(
    BuildContext context,
    List<BrowserDimensionDto> dims,
  ) {
    return LayoutBuilder(
      builder: (context, constraints) {
        final splitterCount = dims.length > 1 ? dims.length - 1 : 0;
        const splitterWidth = 6.0;
        final desiredSum = controller.browserPaneWidths.fold<double>(
              0,
              (sum, w) => sum + w,
            ) +
            splitterCount * splitterWidth;

        final maxWidth = constraints.maxWidth.isFinite
            ? constraints.maxWidth
            : desiredSum;
        final needsScroll = desiredSum > maxWidth;
        final extraSpace = needsScroll ? 0.0 : (maxWidth - desiredSum);

        final row = Row(
          children: [
            for (var i = 0; i < dims.length; i++) ...[
              SizedBox(
                width: controller.browserPaneWidths[i] +
                    (i == dims.length - 1 ? extraSpace : 0.0),
                child: _buildPane(context, i),
              ),
              if (i + 1 < dims.length)
                PaneSplitter(
                  axis: Axis.vertical,
                  onDelta: (delta) => controller.resizeBrowserPane(i, delta),
                  onDragEnd: controller.savePrefs,
                ),
            ],
          ],
        );

        if (!needsScroll) {
          return row;
        }
        return SingleChildScrollView(
          scrollDirection: Axis.horizontal,
          child: SizedBox(width: desiredSum, child: row),
        );
      },
    );
  }

  Widget _buildBrowserToolbar() {
    final dims = controller.browserDimensions;
    final preset = controller.activeBrowserPreset;
    final hasActiveFilters =
        controller.paneSelections.any((s) => s.isNotEmpty);
    final atMax = dims.length >= LibraryController.maxBrowserPanes;

    return Container(
      height: 28,
      padding: const EdgeInsets.symmetric(horizontal: 8),
      decoration: const BoxDecoration(
        color: Color(0xFF171B23),
        border: Border(bottom: BorderSide(color: Color(0xFF282E38), width: 1)),
      ),
      child: Row(
        children: [
          Expanded(
            child: SingleChildScrollView(
              scrollDirection: Axis.horizontal,
              child: Row(
                children: [
                  const Text(
                    'COLUMN BROWSER',
                    style: TextStyle(
                      fontSize: 10.5,
                      fontWeight: FontWeight.w700,
                      letterSpacing: 0.7,
                      color: Color(0xFF8B949E),
                    ),
                  ),
                  const SizedBox(width: 10),
                  _MiniActionChip(
                    label: 'Standard',
                    active: preset == BrowserPresetMode.standard,
                    onTap: controller.applyStandardPreset,
                  ),
                  const SizedBox(width: 4),
                  _MiniActionChip(
                    label: 'Classical',
                    active: preset == BrowserPresetMode.classical,
                    onTap: controller.applyClassicalPreset,
                  ),
                  const SizedBox(width: 4),
                  _MiniActionChip(
                    label: 'Archival',
                    active: preset == BrowserPresetMode.archival,
                    onTap: controller.applyArchivalPreset,
                  ),
                  const SizedBox(width: 6),
                  PopupMenuButton<BrowserDimensionDto>(
                    tooltip:
                        'Toggle browser columns (${dims.length}/${LibraryController.maxBrowserPanes})',
                    color: const Color(0xFF1C212B),
                    padding: EdgeInsets.zero,
                    onSelected: (dim) => controller.toggleBrowserDimension(dim),
                    itemBuilder: (_) {
                      return BrowserDimensionDto.values.map((dim) {
                        final active = dims.contains(dim);
                        final canRemove = dims.length > 1;
                        final enabled = active ? canRemove : !atMax;
                        return PopupMenuItem<BrowserDimensionDto>(
                          value: dim,
                          enabled: enabled,
                          height: 30,
                          child: Row(
                            children: [
                              SizedBox(
                                width: 18,
                                child: active
                                    ? const Icon(
                                        Icons.check,
                                        size: 14,
                                        color: Color(0xFF58A6FF),
                                      )
                                    : null,
                              ),
                              const SizedBox(width: 6),
                              Text(
                                browserDimensionLabel(dim),
                                style: TextStyle(
                                  fontSize: 12,
                                  color: enabled
                                      ? const Color(0xFFE6EDF3)
                                      : const Color(0xFF6E7681),
                                ),
                              ),
                            ],
                          ),
                        );
                      }).toList();
                    },
                    child: Container(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 7,
                        vertical: 2,
                      ),
                      decoration: BoxDecoration(
                        color: preset == BrowserPresetMode.custom
                            ? const Color(0xFF1F3B5C)
                            : const Color(0xFF21262F),
                        borderRadius: BorderRadius.circular(4),
                        border: Border.all(
                          color: preset == BrowserPresetMode.custom
                              ? const Color(0xFF58A6FF)
                              : const Color(0xFF333B48),
                        ),
                      ),
                      child: Text(
                        preset == BrowserPresetMode.custom
                            ? 'Columns (${dims.length}/${LibraryController.maxBrowserPanes}) • Custom ▾'
                            : 'Columns (${dims.length}/${LibraryController.maxBrowserPanes}) ▾',
                        style: TextStyle(
                          fontSize: 11,
                          fontWeight: preset == BrowserPresetMode.custom
                              ? FontWeight.w600
                              : FontWeight.w400,
                          color: preset == BrowserPresetMode.custom
                              ? const Color(0xFFF0F6FC)
                              : const Color(0xFFC9D1D9),
                        ),
                      ),
                    ),
                  ),
                  const SizedBox(width: 8),
                  Container(
                    width: 1,
                    height: 14,
                    color: const Color(0xFF30363D),
                  ),
                  const SizedBox(width: 8),
                  for (var i = 0; i < dims.length; i++) ...[
                    _ActiveColumnPill(
                      key: ValueKey('active-col-pill-${dims[i].name}'),
                      label: browserDimensionLabel(dims[i]),
                      filterCount: controller.paneSelections[i].length,
                      onRemove: dims.length > 1
                          ? () => controller.removeBrowserPane(i)
                          : null,
                    ),
                    if (i + 1 < dims.length) const SizedBox(width: 4),
                  ],
                ],
              ),
            ),
          ),
          if (hasActiveFilters) ...[
            const SizedBox(width: 4),
            TextButton(
              onPressed: controller.clearAllBrowserFilters,
              style: TextButton.styleFrom(
                padding: const EdgeInsets.symmetric(horizontal: 6),
                minimumSize: const Size(0, 22),
                textStyle: const TextStyle(fontSize: 11),
              ),
              child: const Text('Clear Filters'),
            ),
          ],
          IconButton(
            tooltip: controller.browserOnSide
                ? 'Dock Browser Top'
                : 'Dock Browser Left',
            onPressed: controller.toggleBrowserLayout,
            icon: Icon(
              controller.browserOnSide
                  ? Icons.view_agenda_outlined
                  : Icons.view_sidebar_outlined,
              size: 14,
            ),
            constraints: const BoxConstraints(minWidth: 24, minHeight: 24),
            padding: EdgeInsets.zero,
          ),
        ],
      ),
    );
  }

  Future<void> _showPaneContextMenu(
    BuildContext context,
    int index,
    Offset globalPosition,
  ) async {
    final len = controller.browserDimensions.length;
    final action = await showMenu<String>(
      context: context,
      color: const Color(0xFF1C212B),
      position: RelativeRect.fromLTRB(
        globalPosition.dx,
        globalPosition.dy,
        globalPosition.dx + 1,
        globalPosition.dy + 1,
      ),
      items: [
        if (index > 0)
          const PopupMenuItem(
            value: 'left',
            height: 30,
            child: Text('Move Pane Left', style: TextStyle(fontSize: 12)),
          ),
        if (index + 1 < len)
          const PopupMenuItem(
            value: 'right',
            height: 30,
            child: Text('Move Pane Right', style: TextStyle(fontSize: 12)),
          ),
        if (len < LibraryController.maxBrowserPanes)
          const PopupMenuItem(
            value: 'add',
            height: 30,
            child: Text('Add Column...', style: TextStyle(fontSize: 12)),
          ),
        if (len > 1)
          const PopupMenuItem(
            value: 'remove',
            height: 30,
            child: Text('Remove Pane', style: TextStyle(fontSize: 12)),
          ),
      ],
    );

    if (action == 'left') {
      await controller.moveBrowserPane(index, index - 1);
    } else if (action == 'right') {
      await controller.moveBrowserPane(index, index + 1);
    } else if (action == 'add') {
      final unused = BrowserDimensionDto.values.firstWhere(
        (d) => !controller.browserDimensions.contains(d),
        orElse: () => BrowserDimensionDto.label,
      );
      await controller.addBrowserPane(unused);
    } else if (action == 'remove') {
      await controller.removeBrowserPane(index);
    }
  }

  Widget _buildPane(BuildContext context, int index) {
    final dim = controller.browserDimensions[index];
    final buckets = controller.paneBuckets[index];
    final selected = controller.paneSelections[index];
    final totalInPane =
        buckets.fold<int>(0, (sum, b) => sum + b.trackCount.toInt());

    return Column(
      children: [
        GestureDetector(
          onSecondaryTapDown: (details) =>
              _showPaneContextMenu(context, index, details.globalPosition),
          child: Container(
            height: 26,
            padding: const EdgeInsets.symmetric(horizontal: 6),
            color: const Color(0xFF1A1F28),
            child: Row(
              children: [
                Expanded(
                  child: DropdownButtonHideUnderline(
                    child: DropdownButton<BrowserDimensionDto>(
                      value: dim,
                      isDense: true,
                      isExpanded: true,
                      dropdownColor: const Color(0xFF1C212B),
                      style: const TextStyle(
                        fontSize: 11.5,
                        fontWeight: FontWeight.w600,
                        color: Color(0xFFC9D1D9),
                      ),
                      items: BrowserDimensionDto.values
                          .map(
                            (d) => DropdownMenuItem(
                              value: d,
                              child: Text(browserDimensionLabel(d)),
                            ),
                          )
                          .toList(),
                      onChanged: (next) {
                        if (next != null) {
                          controller.changeBrowserDimension(index, next);
                        }
                      },
                    ),
                  ),
                ),
                if (index > 0)
                  IconButton(
                    tooltip: 'Move Left',
                    onPressed: () =>
                        controller.moveBrowserPane(index, index - 1),
                    icon: const Icon(Icons.chevron_left, size: 14),
                    constraints:
                        const BoxConstraints(minWidth: 18, minHeight: 20),
                    padding: EdgeInsets.zero,
                  ),
                if (index + 1 < controller.browserDimensions.length)
                  IconButton(
                    tooltip: 'Move Right',
                    onPressed: () =>
                        controller.moveBrowserPane(index, index + 1),
                    icon: const Icon(Icons.chevron_right, size: 14),
                    constraints:
                        const BoxConstraints(minWidth: 18, minHeight: 20),
                    padding: EdgeInsets.zero,
                  ),
                if (controller.browserDimensions.length > 1)
                  IconButton(
                    tooltip: 'Remove Pane',
                    onPressed: () => controller.removeBrowserPane(index),
                    icon: const Icon(Icons.close, size: 13),
                    constraints:
                        const BoxConstraints(minWidth: 18, minHeight: 20),
                    padding: EdgeInsets.zero,
                  ),
              ],
            ),
          ),
        ),
        const Divider(height: 1, color: Color(0xFF252B36)),
        Expanded(
          child: ListView.builder(
            itemExtent: 23,
            itemCount: buckets.length + 1,
            itemBuilder: (context, rowIdx) {
              if (rowIdx == 0) {
                final isAllSelected = selected.isEmpty;
                return _BrowserRow(
                  label: 'All (${formatCount(buckets.length)})',
                  count: totalInPane,
                  selected: isAllSelected,
                  italic: false,
                  hasDirtyWhitespace: false,
                  onTap: () => controller.selectPaneBucket(index, null),
                );
              }
              final bucket = buckets[rowIdx - 1];
              final isSelected = selected.contains(bucket.value);
              final dirtySpaces = bucket.value.isNotEmpty &&
                  bucket.value != bucket.value.trim();
              return _BrowserRow(
                label: bucket.value.isEmpty ? '(Empty)' : bucket.value,
                count: bucket.trackCount.toInt(),
                selected: isSelected,
                italic: bucket.value.isEmpty,
                hasDirtyWhitespace: dirtySpaces,
                onTap: () {
                  final kb = HardwareKeyboard.instance;
                  final additive = kb.isControlPressed || kb.isMetaPressed;
                  controller.selectPaneBucket(
                    index,
                    bucket.value,
                    additive: additive,
                  );
                },
              );
            },
          ),
        ),
      ],
    );
  }
}

class _BrowserRow extends StatelessWidget {
  const _BrowserRow({
    required this.label,
    required this.count,
    required this.selected,
    required this.italic,
    required this.hasDirtyWhitespace,
    required this.onTap,
  });

  final String label;
  final int count;
  final bool selected;
  final bool italic;
  final bool hasDirtyWhitespace;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return InkWell(
      onTap: onTap,
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 8),
        color: selected ? const Color(0xFF214A7A) : Colors.transparent,
        child: Row(
          children: [
            Expanded(
              child: Row(
                children: [
                  Flexible(
                    child: Text(
                      label,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontSize: 12,
                        fontStyle: italic ? FontStyle.italic : FontStyle.normal,
                        color: selected
                            ? const Color(0xFFF0F6FC)
                            : (italic
                                ? const Color(0xFF7D8590)
                                : const Color(0xFFD0D7DE)),
                        fontWeight:
                            selected ? FontWeight.w600 : FontWeight.w400,
                      ),
                    ),
                  ),
                  if (hasDirtyWhitespace) ...[
                    const SizedBox(width: 4),
                    Tooltip(
                      message: 'Leading or trailing whitespace in tag',
                      child: Container(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 3,
                          vertical: 0,
                        ),
                        decoration: BoxDecoration(
                          color: const Color(0xFFD29922).withValues(alpha: 0.2),
                          borderRadius: BorderRadius.circular(3),
                          border: Border.all(
                            color: const Color(0xFFD29922)
                                .withValues(alpha: 0.5),
                          ),
                        ),
                        child: const Text(
                          '␣',
                          style: TextStyle(
                            fontSize: 9.5,
                            color: Color(0xFFE3B341),
                            height: 1.1,
                          ),
                        ),
                      ),
                    ),
                  ],
                ],
              ),
            ),
            const SizedBox(width: 6),
            Text(
              formatCount(count),
              style: TextStyle(
                fontSize: 11,
                color: selected
                    ? const Color(0xFFA5D6FF)
                    : const Color(0xFF7D8590),
                fontFeatures: const [FontFeature.tabularFigures()],
              ),
            ),
          ],
        ),
      ),
    );
  }
}

class _MiniActionChip extends StatelessWidget {
  const _MiniActionChip({
    required this.label,
    required this.onTap,
    this.active = false,
  });

  final String label;
  final VoidCallback onTap;
  final bool active;

  @override
  Widget build(BuildContext context) {
    return InkWell(
      onTap: onTap,
      borderRadius: BorderRadius.circular(4),
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 2),
        decoration: BoxDecoration(
          color: active ? const Color(0xFF1F3B5C) : const Color(0xFF21262F),
          borderRadius: BorderRadius.circular(4),
          border: Border.all(
            color: active ? const Color(0xFF58A6FF) : const Color(0xFF333B48),
          ),
        ),
        child: Text(
          label,
          style: TextStyle(
            fontSize: 11,
            fontWeight: active ? FontWeight.w600 : FontWeight.w400,
            color: active ? const Color(0xFFF0F6FC) : const Color(0xFFC9D1D9),
          ),
        ),
      ),
    );
  }
}

class _ActiveColumnPill extends StatelessWidget {
  const _ActiveColumnPill({
    super.key,
    required this.label,
    required this.filterCount,
    this.onRemove,
  });

  final String label;
  final int filterCount;
  final VoidCallback? onRemove;

  @override
  Widget build(BuildContext context) {
    final hasFilter = filterCount > 0;
    final text = hasFilter ? '$label ($filterCount)' : label;

    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
      decoration: BoxDecoration(
        color: hasFilter ? const Color(0xFF193452) : const Color(0xFF1B2028),
        borderRadius: BorderRadius.circular(4),
        border: Border.all(
          color: hasFilter ? const Color(0xFF388BFD) : const Color(0xFF30363D),
        ),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Text(
            text,
            style: TextStyle(
              fontSize: 10.5,
              color: hasFilter
                  ? const Color(0xFFA5D6FF)
                  : const Color(0xFF9EA7B3),
              fontWeight: hasFilter ? FontWeight.w600 : FontWeight.w400,
            ),
          ),
          if (onRemove != null) ...[
            const SizedBox(width: 4),
            Tooltip(
              message: 'Hide $label column',
              child: InkWell(
                onTap: onRemove,
                borderRadius: BorderRadius.circular(3),
                child: const Icon(
                  Icons.close,
                  size: 11,
                  color: Color(0xFF7D8590),
                ),
              ),
            ),
          ],
        ],
      ),
    );
  }
}
