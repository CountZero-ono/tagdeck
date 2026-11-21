import 'package:material_ui/material_ui.dart';
import 'package:tagdeck/state/tagdeck_backend.dart';

class DryRunPreviewDialog extends StatelessWidget {
  const DryRunPreviewDialog({
    super.key,
    required this.preview,
  });

  final BatchPlanPreviewDto preview;

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      backgroundColor: const Color(0xFF161B22),
      title: Row(
        children: [
          const Icon(Icons.fact_check_outlined, size: 20, color: Color(0xFF58A6FF)),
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
              style: const TextStyle(fontSize: 12.5, color: Color(0xFFC9D1D9)),
            ),
            if (preview.warnings.isNotEmpty) ...[
              const SizedBox(height: 8),
              Container(
                padding: const EdgeInsets.all(8),
                decoration: BoxDecoration(
                  color: const Color(0xFF2D2310),
                  borderRadius: BorderRadius.circular(5),
                  border: Border.all(color: const Color(0xFFD29922)),
                ),
                child: Text(
                  preview.warnings.join('\n'),
                  style: const TextStyle(fontSize: 11.5, color: Color(0xFFE3B341)),
                ),
              ),
            ],
            const SizedBox(height: 10),
            Expanded(
              child: preview.diffs.isEmpty
                  ? const Center(
                      child: Text(
                        'No metadata changes would occur.',
                        style: TextStyle(fontSize: 12.5, color: Color(0xFF8B949E)),
                      ),
                    )
                  : Container(
                      decoration: BoxDecoration(
                        color: const Color(0xFF0D1117),
                        borderRadius: BorderRadius.circular(6),
                        border: Border.all(color: const Color(0xFF282E38)),
                      ),
                      child: ListView.separated(
                        padding: const EdgeInsets.all(8),
                        itemCount: preview.diffs.length,
                        separatorBuilder: (_, _) =>
                            const Divider(height: 12, color: Color(0xFF21262D)),
                        itemBuilder: (context, index) {
                          final item = preview.diffs[index];
                          return Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Text(
                                item.relPath,
                                style: const TextStyle(
                                  fontFamily: 'monospace',
                                  fontSize: 11.5,
                                  fontWeight: FontWeight.w600,
                                  color: Color(0xFF79C0FF),
                                ),
                              ),
                              const SizedBox(height: 4),
                              for (final ch in item.changes)
                                Padding(
                                  padding: const EdgeInsets.only(left: 10, bottom: 2),
                                  child: Text(
                                    '${ch.field}: "${ch.before ?? "<empty>"}" → "${ch.after ?? "<empty>"}"',
                                    style: const TextStyle(
                                      fontSize: 11.5,
                                      color: Color(0xFFE6EDF3),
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
