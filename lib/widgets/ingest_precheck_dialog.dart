import 'package:material_ui/material_ui.dart';
import 'package:tagdeck/state/tagdeck_backend.dart';
import 'package:tagdeck/theme/tagdeck_theme.dart';
import 'package:tagdeck/utils/formatters.dart';

enum IngestPrecheckAction {
  cancel,
  skipExisting,
  replaceQuarantineOld,
  importAnyway,
}

class IngestPrecheckDecision {
  const IngestPrecheckDecision({
    required this.action,
    required this.moveSources,
  });

  final IngestPrecheckAction action;
  final bool moveSources;
}

class IngestPrecheckDialog extends StatefulWidget {
  const IngestPrecheckDialog({
    super.key,
    required this.report,
    required this.initialMoveSources,
  });

  final IngestPrecheckReportDto report;
  final bool initialMoveSources;

  @override
  State<IngestPrecheckDialog> createState() => _IngestPrecheckDialogState();
}

class _IngestPrecheckDialogState extends State<IngestPrecheckDialog> {
  late bool _moveSources;

  @override
  void initState() {
    super.initState();
    _moveSources = widget.initialMoveSources;
  }

  @override
  Widget build(BuildContext context) {
    final p = TagDeckPalette.of(context);
    final rep = widget.report;
    final total = rep.totalCandidates.toInt();
    final newCount = rep.newCandidates.toInt();
    final dupCount = rep.duplicateMatches.length;

    return AlertDialog(
      backgroundColor: p.bgToolbar,
      title: Row(
        children: [
          Icon(Icons.warning_amber_rounded, color: p.amber, size: 22),
          const SizedBox(width: 8),
          const Expanded(
            child: Text(
              'Already in Your Collection',
              style: TextStyle(fontSize: 16, fontWeight: FontWeight.w600),
            ),
          ),
        ],
      ),
      content: SizedBox(
        width: 600,
        child: SingleChildScrollView(
          padding: const EdgeInsets.only(right: 12),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
            Text(
              dupCount > 0
                  ? '${formatCount(dupCount)} of ${formatCount(total)} incoming track(s) already match files in your library.'
                  : 'An incoming folder name matches a folder already in your library.',
              style: TextStyle(fontSize: 13, color: p.textSecondary),
            ),
            if (rep.matchingFolders.isNotEmpty) ...[
              const SizedBox(height: 10),
              Container(
                width: double.infinity,
                padding: const EdgeInsets.all(8),
                decoration: BoxDecoration(
                  color: p.amberBg,
                  borderRadius: BorderRadius.circular(6),
                  border: Border.all(color: p.amberBorder),
                ),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      'Matching library folder(s):',
                      style: TextStyle(
                        fontSize: 11.5,
                        fontWeight: FontWeight.w600,
                        color: p.amber,
                      ),
                    ),
                    const SizedBox(height: 4),
                    for (final f in rep.matchingFolders.take(5))
                      Text(
                        '• $f',
                        style: TextStyle(fontSize: 11.5, color: p.textPrimary),
                      ),
                  ],
                ),
              ),
            ],
            if (rep.duplicateMatches.isNotEmpty) ...[
              const SizedBox(height: 10),
              ConstrainedBox(
                constraints: const BoxConstraints(maxHeight: 220),
                child: Container(
                  decoration: BoxDecoration(
                    color: p.bgPane,
                    borderRadius: BorderRadius.circular(6),
                    border: Border.all(color: p.border),
                  ),
                  child: ListView.separated(
                    shrinkWrap: true,
                    itemCount: rep.duplicateMatches.length,
                    separatorBuilder: (_, _) => Divider(
                      height: 1,
                      color: p.border,
                    ),
                    itemBuilder: (_, i) {
                      final m = rep.duplicateMatches[i];
                      return Padding(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 10,
                          vertical: 6,
                        ),
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Row(
                              children: [
                                Expanded(
                                  child: Text(
                                    m.displayLabel,
                                    maxLines: 1,
                                    overflow: TextOverflow.ellipsis,
                                    style: TextStyle(
                                      fontSize: 12,
                                      fontWeight: FontWeight.w600,
                                      color: p.textPrimary,
                                    ),
                                  ),
                                ),
                                if (m.isQualityUpgrade)
                                  Container(
                                    margin: const EdgeInsets.only(left: 6),
                                    padding: const EdgeInsets.symmetric(
                                      horizontal: 6,
                                      vertical: 1.5,
                                    ),
                                    decoration: BoxDecoration(
                                      color: p.success.withValues(alpha: 0.16),
                                      borderRadius: BorderRadius.circular(4),
                                    ),
                                    child: Text(
                                      'Upgrade',
                                      style: TextStyle(
                                        fontSize: 10,
                                        fontWeight: FontWeight.w700,
                                        color: p.success,
                                      ),
                                    ),
                                  ),
                              ],
                            ),
                            Text(
                              '${m.incomingSpec}  →  replaces ${m.existingSpec} (${m.matchedLibraryRelPath})',
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: TextStyle(
                                fontSize: 11,
                                color: p.textMuted,
                              ),
                            ),
                          ],
                        ),
                      );
                    },
                  ),
                ),
              ),
            ],
            const SizedBox(height: 12),
            Row(
              children: [
                Text(
                  'Transfer mode:',
                  style: TextStyle(fontSize: 12, color: p.textSecondary),
                ),
                const SizedBox(width: 10),
                SegmentedButton<bool>(
                  key: const ValueKey('precheck-transfer-mode'),
                  segments: const <ButtonSegment<bool>>[
                    ButtonSegment<bool>(
                      value: false,
                      label: Text('Copy'),
                      icon: Icon(Icons.copy_outlined, size: 14),
                    ),
                    ButtonSegment<bool>(
                      value: true,
                      label: Text('Move'),
                      icon: Icon(Icons.drive_file_move_outlined, size: 14),
                    ),
                  ],
                  selected: <bool>{_moveSources},
                  onSelectionChanged: (sel) {
                    setState(() => _moveSources = sel.first);
                  },
                  style: ButtonStyle(
                    visualDensity: VisualDensity.compact,
                    textStyle: WidgetStateProperty.all(
                      const TextStyle(fontSize: 11.5),
                    ),
                  ),
                ),
              ],
            ),
          ],
        ),
        ),
      ),
      actions: [
        TextButton(
          key: const ValueKey('precheck-cancel-btn'),
          onPressed: () => Navigator.of(context).pop(
            IngestPrecheckDecision(
              action: IngestPrecheckAction.cancel,
              moveSources: _moveSources,
            ),
          ),
          child: const Text('Cancel'),
        ),
        if (dupCount > 0 && newCount > 0)
          FilledButton.tonal(
            key: const ValueKey('precheck-skip-btn'),
            onPressed: () => Navigator.of(context).pop(
              IngestPrecheckDecision(
                action: IngestPrecheckAction.skipExisting,
                moveSources: _moveSources,
              ),
            ),
            child: Text('Skip Existing ($newCount new)'),
          ),
        if (dupCount > 0)
          FilledButton.tonal(
            key: const ValueKey('precheck-replace-btn'),
            onPressed: () => Navigator.of(context).pop(
              IngestPrecheckDecision(
                action: IngestPrecheckAction.replaceQuarantineOld,
                moveSources: _moveSources,
              ),
            ),
            child: Text('Replace (Quarantine $dupCount Old)'),
          ),
        FilledButton(
          key: const ValueKey('precheck-import-anyway-btn'),
          onPressed: () => Navigator.of(context).pop(
            IngestPrecheckDecision(
              action: IngestPrecheckAction.importAnyway,
              moveSources: _moveSources,
            ),
          ),
          child: const Text('Import Anyway'),
        ),
      ],
    );
  }
}
