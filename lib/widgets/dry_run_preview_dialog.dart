import 'package:material_ui/material_ui.dart';
import 'package:tagdeck/state/tagdeck_backend.dart';
import 'package:tagdeck/theme/tagdeck_theme.dart';

class DryRunPreviewDialog extends StatelessWidget {
  const DryRunPreviewDialog({
    super.key,
    required this.preview,
  });

  final BatchPlanPreviewDto preview;

  @override
  Widget build(BuildContext context) {
    final p = TagDeckPalette.of(context);
    final hasTagDiffs = preview.diffs.isNotEmpty;
    final hasMoveDiffs = preview.moveDiffs.isNotEmpty;
    final hasAnyChanges = hasTagDiffs || hasMoveDiffs;
    final isBlocked = preview.blockingIssues.isNotEmpty;
    final totalEntries = preview.diffs.length + preview.moveDiffs.length;

    return AlertDialog(
      backgroundColor: p.bgToolbar,
      title: Row(
        children: [
          Icon(
            isBlocked ? Icons.gpp_bad_outlined : Icons.fact_check_outlined,
            size: 20,
            color: isBlocked ? p.danger : p.accent,
          ),
          const SizedBox(width: 8),
          Expanded(
            child: Text(
              'Dry-Run Preview • ${preview.affectedTracks} track(s)',
              style: const TextStyle(fontSize: 15, fontWeight: FontWeight.w600),
            ),
          ),
        ],
      ),
      content: SizedBox(
        width: 700,
        height: 440,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(
              preview.description,
              style: TextStyle(fontSize: 12.5, color: p.textSecondary),
            ),
            if (isBlocked) ...[
              const SizedBox(height: 8),
              Container(
                padding: const EdgeInsets.all(8),
                constraints: const BoxConstraints(maxHeight: 110),
                decoration: BoxDecoration(
                  color: p.dangerBg,
                  borderRadius: BorderRadius.circular(5),
                  border: Border.all(color: p.danger),
                ),
                child: SingleChildScrollView(
                  child: Text(
                    'Blocked — resolve all collisions/issues before committing:\n'
                    '${preview.blockingIssues.join('\n')}',
                    style: TextStyle(fontSize: 11.5, color: p.dangerText),
                  ),
                ),
              ),
            ],
            if (preview.warnings.isNotEmpty) ...[
              const SizedBox(height: 8),
              Container(
                padding: const EdgeInsets.all(8),
                constraints: const BoxConstraints(maxHeight: 90),
                decoration: BoxDecoration(
                  color: p.amberBg,
                  borderRadius: BorderRadius.circular(5),
                  border: Border.all(color: p.amberBorder),
                ),
                child: SingleChildScrollView(
                  child: Text(
                    preview.warnings.join('\n'),
                    style: TextStyle(fontSize: 11.5, color: p.amber),
                  ),
                ),
              ),
            ],
            const SizedBox(height: 10),
            Expanded(
              child: !hasAnyChanges
                  ? Center(
                      child: Text(
                        isBlocked
                            ? 'No valid changes remaining due to blocking issues.'
                            : 'No tag or file-move changes would occur.',
                        style: TextStyle(fontSize: 12.5, color: p.textMuted),
                      ),
                    )
                  : Container(
                      decoration: BoxDecoration(
                        color: p.bgInput,
                        borderRadius: BorderRadius.circular(6),
                        border: Border.all(color: p.border),
                      ),
                      child: ListView.separated(
                        padding: const EdgeInsets.all(8),
                        itemCount: totalEntries,
                        separatorBuilder: (_, _) =>
                            Divider(height: 12, color: p.border),
                        itemBuilder: (context, index) {
                          if (index < preview.diffs.length) {
                            final item = preview.diffs[index];
                            return Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                Text(
                                  item.relPath,
                                  style: TextStyle(
                                    fontFamily: 'monospace',
                                    fontSize: 11.5,
                                    fontWeight: FontWeight.w600,
                                    color: p.accentText,
                                  ),
                                ),
                                const SizedBox(height: 4),
                                for (final ch in item.changes)
                                  Padding(
                                    padding: const EdgeInsets.only(
                                      left: 10,
                                      bottom: 2,
                                    ),
                                    child: Text(
                                      '${ch.field}: "${ch.before ?? "<empty>"}" → "${ch.after ?? "<empty>"}"',
                                      style: TextStyle(
                                        fontSize: 11.5,
                                        color: p.textPrimary,
                                      ),
                                    ),
                                  ),
                              ],
                            );
                          }

                          final move =
                              preview.moveDiffs[index - preview.diffs.length];
                          return Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Row(
                                children: [
                                  _PillTag(
                                    label: 'MOVE',
                                    color: p.accentText,
                                    bg: p.bgSelectedSubtle,
                                  ),
                                  if (move.leavesStaging) ...[
                                    const SizedBox(width: 6),
                                    _PillTag(
                                      label: 'LEAVES STAGING',
                                      color: p.success,
                                      bg: p.bgChipSubtle,
                                    ),
                                  ],
                                  if (move.caseOnly) ...[
                                    const SizedBox(width: 6),
                                    _PillTag(
                                      label: 'CASE RENAME',
                                      color: p.amber,
                                      bg: p.amberBg,
                                    ),
                                  ],
                                ],
                              ),
                              const SizedBox(height: 4),
                              Text(
                                move.fromRelPath,
                                style: TextStyle(
                                  fontFamily: 'monospace',
                                  fontSize: 11,
                                  color: p.textMuted,
                                ),
                              ),
                              const SizedBox(height: 2),
                              Text(
                                '→ ${move.toRelPath}',
                                style: TextStyle(
                                  fontFamily: 'monospace',
                                  fontSize: 11.5,
                                  fontWeight: FontWeight.w600,
                                  color: p.accentText,
                                ),
                              ),
                            ],
                          );
                        },
                      ),
                    ),
            ),
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(false),
          child: const Text('Cancel'),
        ),
        FilledButton.icon(
          onPressed:
              (!hasAnyChanges || isBlocked) ? null : () => Navigator.of(context).pop(true),
          icon: Icon(
            hasMoveDiffs && !hasTagDiffs
                ? Icons.drive_file_move_outlined
                : Icons.save_outlined,
            size: 16,
          ),
          label: Text(
            hasMoveDiffs && !hasTagDiffs ? 'Commit Moves' : 'Commit Changes',
          ),
        ),
      ],
    );
  }
}

class _PillTag extends StatelessWidget {
  const _PillTag({
    required this.label,
    required this.color,
    required this.bg,
  });

  final String label;
  final Color color;
  final Color bg;

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 1.5),
      decoration: BoxDecoration(
        color: bg,
        borderRadius: BorderRadius.circular(4),
      ),
      child: Text(
        label,
        style: TextStyle(
          fontSize: 9.5,
          fontWeight: FontWeight.w700,
          letterSpacing: 0.4,
          color: color,
        ),
      ),
    );
  }
}
