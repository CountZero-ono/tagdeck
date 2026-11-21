import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tagdeck/state/library_controller.dart';
import 'package:tagdeck/state/tagdeck_backend.dart';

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
      height: sideMode ? null : 230,
      width: sideMode ? 320 : null,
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
                        Expanded(child: _buildPane(i)),
                        if (i + 1 < dims.length)
                          const Divider(height: 1, color: Color(0xFF282E38)),
                      ],
                    ],
                  )
                : Row(
                    children: [
                      for (var i = 0; i < dims.length; i++) ...[
                        Expanded(child: _buildPane(i)),
                        if (i + 1 < dims.length)
                          const VerticalDivider(
                            width: 1,
                            color: Color(0xFF282E38),
                          ),
                      ],
                    ],
                  ),
          ),
        ],
      ),
    );
  }

  Widget _buildBrowserToolbar() {
    final hasActiveFilters =
        controller.paneSelections.any((s) => s.isNotEmpty);

    return Container(
      height: 28,
      padding: const EdgeInsets.symmetric(horizontal: 8),
      decoration: const BoxDecoration(
        color: Color(0xFF171B23),
        border: Border(bottom: BorderSide(color: Color(0xFF282E38), width: 1)),
      ),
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
            onTap: controller.applyStandardPreset,
          ),
          const SizedBox(width: 4),
          _MiniActionChip(
            label: 'Classical',
            onTap: controller.applyClassicalPreset,
          ),
          const SizedBox(width: 6),
          if (controller.browserDimensions.length < 6)
            _MiniActionChip(
              label: '+ Pane',
              onTap: () {
                final unused = BrowserDimensionDto.values.firstWhere(
                  (d) => !controller.browserDimensions.contains(d),
                  orElse: () => BrowserDimensionDto.label,
                );
                controller.addBrowserPane(unused);
              },
            ),
          const Spacer(),
          if (hasActiveFilters)
            TextButton(
              onPressed: controller.clearAllBrowserFilters,
              style: TextButton.styleFrom(
                padding: const EdgeInsets.symmetric(horizontal: 6),
                minimumSize: const Size(0, 22),
                textStyle: const TextStyle(fontSize: 11),
              ),
              child: const Text('Clear Filters'),
            ),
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

  Widget _buildPane(int index) {
    final dim = controller.browserDimensions[index];
    final buckets = controller.paneBuckets[index];
    final selected = controller.paneSelections[index];
    final totalInPane =
        buckets.fold<int>(0, (sum, b) => sum + b.trackCount.toInt());

    return Column(
      children: [
        Container(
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
                  onPressed: () => controller.moveBrowserPane(index, index - 1),
                  icon: const Icon(Icons.chevron_left, size: 14),
                  constraints:
                      const BoxConstraints(minWidth: 18, minHeight: 20),
                  padding: EdgeInsets.zero,
                ),
              if (index + 1 < controller.browserDimensions.length)
                IconButton(
                  tooltip: 'Move Right',
                  onPressed: () => controller.moveBrowserPane(index, index + 1),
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
        const Divider(height: 1, color: Color(0xFF252B36)),
        Expanded(
          child: ListView.builder(
            itemExtent: 23,
            itemCount: buckets.length + 1,
            itemBuilder: (context, rowIdx) {
              if (rowIdx == 0) {
                final isAllSelected = selected.isEmpty;
                return _BrowserRow(
                  label: 'All (${buckets.length})',
                  count: totalInPane,
                  selected: isAllSelected,
                  italic: false,
                  onTap: () => controller.selectPaneBucket(index, null),
                );
              }
              final bucket = buckets[rowIdx - 1];
              final isSelected = selected.contains(bucket.value);
              return _BrowserRow(
                label: bucket.value.isEmpty ? '(Empty)' : bucket.value,
                count: bucket.trackCount.toInt(),
                selected: isSelected,
                italic: bucket.value.isEmpty,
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
    required this.onTap,
  });

  final String label;
  final int count;
  final bool selected;
  final bool italic;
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
                  fontWeight: selected ? FontWeight.w600 : FontWeight.w400,
                ),
              ),
            ),
            const SizedBox(width: 6),
            Text(
              '$count',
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
  const _MiniActionChip({required this.label, required this.onTap});

  final String label;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return InkWell(
      onTap: onTap,
      borderRadius: BorderRadius.circular(4),
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 2),
        decoration: BoxDecoration(
          color: const Color(0xFF21262F),
          borderRadius: BorderRadius.circular(4),
          border: Border.all(color: const Color(0xFF333B48)),
        ),
        child: Text(
          label,
          style: const TextStyle(fontSize: 11, color: Color(0xFFC9D1D9)),
        ),
      ),
    );
  }
}
