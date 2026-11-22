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

    return AlertDialog(
      backgroundColor: p.bgToolbar,
      title: Row(
        children: [
          Icon(Icons.fact_check_outlined, size: 20, color: p.accent),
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
        width: 660,
        height: 420,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(
              preview.description,
              style: TextStyle(fontSize: 12.5, color: p.textSecondary),
            ),
            if (preview.warnings.isNotEmpty) ...[
              const SizedBox(height: 8),
              Container(
                padding: const EdgeInsets.all(8),
                decoration: BoxDecoration(
                  color: p.amberBg,
                  borderRadius: BorderRadius.circular(5),
                  border: Border.all(color: p.amberBorder),
                ),
                child: Text(
                  preview.warnings.join('\n'),
                  style: TextStyle(fontSize: 11.5, color: p.amber),
                ),
              ),
            ],
            const SizedBox(height: 10),
            Expanded(
              child: preview.diffs.isEmpty
                  ? Center(
                      child: Text(
                        'No metadata changes would occur.',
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
                        itemCount: preview.diffs.length,
                        separatorBuilder: (_, _) =>
                            Divider(height: 12, color: p.border),
                        itemBuilder: (context, index) {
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
                                  padding: const EdgeInsets.only(left: 10, bottom: 2),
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
          onPressed: preview.diffs.isEmpty
              ? null
              : () => Navigator.of(context).pop(true),
          icon: const Icon(Icons.save_outlined, size: 16),
          label: const Text('Commit Changes'),
        ),
      ],
    );
  }
}
