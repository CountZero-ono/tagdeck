import 'package:material_ui/material_ui.dart';
import 'package:tagdeck/state/inspector_model.dart';
import 'package:tagdeck/state/library_controller.dart';

class TagInspector extends StatefulWidget {
  const TagInspector({
    super.key,
    required this.controller,
    required this.onPreviewAndSave,
  });

  final LibraryController controller;
  final VoidCallback onPreviewAndSave;

  @override
  State<TagInspector> createState() => _TagInspectorState();
}

class _TagInspectorState extends State<TagInspector> {
  final Map<TagFieldKey, TextEditingController> _controllers = {};
  InspectorDraft? _boundDraft;

  @override
  void initState() {
    super.initState();
    for (final key in TagFieldKey.values) {
      _controllers[key] = TextEditingController();
    }
    _syncControllersFromDraft(force: true);
  }

  @override
  void didUpdateWidget(covariant TagInspector oldWidget) {
    super.didUpdateWidget(oldWidget);
    _syncControllersFromDraft();
  }

  @override
  void dispose() {
    for (final c in _controllers.values) {
      c.dispose();
    }
    super.dispose();
  }

  void _syncControllersFromDraft({bool force = false}) {
    final draft = widget.controller.inspectorDraft;
    if (!force && identical(_boundDraft, draft)) {
      return;
    }
    _boundDraft = draft;
    for (final key in TagFieldKey.values) {
      final text = draft.displayText(key);
      final ctrl = _controllers[key]!;
      if (ctrl.text != text) {
        ctrl.text = text;
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    _syncControllersFromDraft();
    final draft = widget.controller.inspectorDraft;
    final count = draft.tracks.length;

    return SizedBox(
      width: widget.controller.inspectorWidth,
      child: Container(
        decoration: const BoxDecoration(
          color: Color(0xFF13171E),
          border: Border(
            left: BorderSide(color: Color(0xFF282E38), width: 1),
          ),
        ),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            _buildHeader(draft, count),
            const Divider(height: 1, color: Color(0xFF252B36)),
            Expanded(
              child: !draft.hasSelection
                  ? const Center(
                      child: Padding(
                        padding: EdgeInsets.all(20),
                        child: Text(
                          'Select one or more tracks to inspect or bulk-edit metadata.\n\n'
                          'Shared fields appear directly; differing fields show <Keep Various>.',
                          textAlign: TextAlign.center,
                          style: TextStyle(
                            fontSize: 12,
                            color: Color(0xFF7D8590),
                            height: 1.4,
                          ),
                        ),
                      ),
                    )
                  : ListView(
                      padding: const EdgeInsets.fromLTRB(10, 8, 10, 14),
                      children: [
                        const _InspectorSectionTitle('CORE TAGS'),
                        _buildField(TagFieldKey.title),
                        _buildField(TagFieldKey.artist),
                        _buildField(TagFieldKey.albumArtist),
                        _buildField(TagFieldKey.album),
                        _buildField(TagFieldKey.genre),
                        Row(
                          children: [
                            Expanded(child: _buildField(TagFieldKey.year)),
                            const SizedBox(width: 8),
                            Expanded(child: _buildField(TagFieldKey.date)),
                          ],
                        ),
                        Row(
                          children: [
                            Expanded(
                              child: _buildField(TagFieldKey.trackNumber),
                            ),
                            const SizedBox(width: 8),
                            Expanded(
                              child: _buildField(TagFieldKey.totalTracks),
                            ),
                          ],
                        ),
                        Row(
                          children: [
                            Expanded(
                              child: _buildField(TagFieldKey.discNumber),
                            ),
                            const SizedBox(width: 8),
                            Expanded(
                              child: _buildField(TagFieldKey.totalDiscs),
                            ),
                          ],
                        ),
                        const SizedBox(height: 8),
                        const _InspectorSectionTitle('CLASSICAL & BOX SET'),
                        _buildField(TagFieldKey.composer),
                        _buildField(TagFieldKey.conductor),
                        _buildField(TagFieldKey.performer),
                        _buildField(TagFieldKey.orchestra),
                        _buildField(TagFieldKey.work),
                        _buildField(TagFieldKey.movement),
                        _buildField(TagFieldKey.discSubtitle),
                        _buildField(TagFieldKey.grouping),
                        Row(
                          children: [
                            Expanded(child: _buildField(TagFieldKey.label)),
                            const SizedBox(width: 8),
                            Expanded(
                              child: _buildField(TagFieldKey.catalogNumber),
                            ),
                          ],
                        ),
                        _buildField(TagFieldKey.comment, maxLines: 3),
                      ],
                    ),
            ),
          ],
        ),
      ),
    );
  }

  Widget _buildHeader(InspectorDraft draft, int count) {
    final canSave =
        draft.hasSelection && draft.isDirty && !draft.hasValidationErrors;
    final title = switch (count) {
      0 => 'INSPECTOR',
      1 => '1 TRACK SELECTED',
      _ => '$count TRACKS SELECTED',
    };

    return Container(
      padding: const EdgeInsets.fromLTRB(10, 8, 10, 8),
      color: const Color(0xFF171C24),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              Text(
                title,
                style: const TextStyle(
                  fontSize: 11,
                  fontWeight: FontWeight.w700,
                  letterSpacing: 0.7,
                  color: Color(0xFFC9D1D9),
                ),
              ),
              const Spacer(),
              if (draft.isDirty)
                TextButton(
                  onPressed: () {
                    setState(() {
                      draft.resetAll();
                      _syncControllersFromDraft(force: true);
                    });
                  },
                  style: TextButton.styleFrom(
                    padding: const EdgeInsets.symmetric(horizontal: 6),
                    minimumSize: const Size(0, 24),
                    textStyle: const TextStyle(fontSize: 11),
                  ),
                  child: const Text('Reset'),
                ),
            ],
          ),
          const SizedBox(height: 6),
          FilledButton.icon(
            onPressed: canSave ? widget.onPreviewAndSave : null,
            style: FilledButton.styleFrom(
              minimumSize: const Size(0, 30),
              textStyle: const TextStyle(fontSize: 12),
            ),
            icon: const Icon(Icons.preview_outlined, size: 15),
            label: Text(
              draft.isDirty
                  ? 'Preview & Save (${draft.dirtyFieldCount}) • Ctrl+S'
                  : 'Preview & Save (Ctrl+S)',
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildField(TagFieldKey key, {int maxLines = 1}) {
    final draft = widget.controller.inspectorDraft;
    final init = draft.initialOf(key);
    final edited = draft.isEdited(key);
    final cleared = draft.isMarkedClear(key);
    final errorText = draft.validationError(key);

    final String hintText;
    if (cleared) {
      hintText = '<Clear>';
    } else if (init.kind == TriStateKind.various && !edited) {
      hintText = '<Keep Various>';
    } else {
      hintText = '';
    }

    return Padding(
      padding: const EdgeInsets.only(bottom: 7),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Flexible(
                child: Text(
                  key.displayLabel,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: 11,
                    fontWeight: edited ? FontWeight.w600 : FontWeight.w500,
                    color: edited
                        ? const Color(0xFF79C0FF)
                        : const Color(0xFF9EA7B3),
                  ),
                ),
              ),
              const SizedBox(width: 4),
              if (init.kind == TriStateKind.various && !edited)
                const _FieldPill(label: 'Various', color: Color(0xFF6E7681))
              else if (cleared)
                const _FieldPill(label: 'Clear', color: Color(0xFFF85149))
              else if (edited)
                const _FieldPill(label: 'Edited', color: Color(0xFF388BFD)),
              const Spacer(),
              if (edited)
                InkWell(
                  onTap: () {
                    setState(() {
                      draft.resetField(key);
                      _controllers[key]!.text = draft.displayText(key);
                    });
                  },
                  child: const Padding(
                    padding: EdgeInsets.symmetric(horizontal: 3),
                    child: Text(
                      'Undo',
                      style: TextStyle(
                        fontSize: 10.5,
                        color: Color(0xFF8B949E),
                      ),
                    ),
                  ),
                ),
              if (!cleared &&
                  (init.kind != TriStateKind.empty || edited))
                InkWell(
                  onTap: () {
                    setState(() {
                      draft.clearField(key);
                      _controllers[key]!.text = '';
                    });
                  },
                  child: const Icon(
                    Icons.clear,
                    size: 13,
                    color: Color(0xFF7D8590),
                  ),
                ),
            ],
          ),
          const SizedBox(height: 3),
          TextField(
            key: ValueKey('inspector-${key.name}'),
            controller: _controllers[key],
            maxLines: maxLines,
            style: const TextStyle(fontSize: 12, color: Color(0xFFE6EDF3)),
            decoration: InputDecoration(
              hintText: hintText,
              hintStyle: TextStyle(
                fontSize: 12,
                fontStyle: FontStyle.italic,
                color: cleared
                    ? const Color(0xFFF85149)
                    : const Color(0xFF7D8590),
              ),
              errorText: errorText,
              errorStyle: const TextStyle(fontSize: 10.5),
              isDense: true,
              filled: true,
              fillColor: const Color(0xFF0E1218),
              contentPadding:
                  const EdgeInsets.symmetric(horizontal: 8, vertical: 7),
              enabledBorder: OutlineInputBorder(
                borderRadius: BorderRadius.circular(5),
                borderSide: BorderSide(
                  color: edited
                      ? const Color(0xFF388BFD)
                      : const Color(0xFF282E38),
                ),
              ),
              focusedBorder: OutlineInputBorder(
                borderRadius: BorderRadius.circular(5),
                borderSide: const BorderSide(color: Color(0xFF58A6FF)),
              ),
              errorBorder: OutlineInputBorder(
                borderRadius: BorderRadius.circular(5),
                borderSide: const BorderSide(color: Color(0xFFF85149)),
              ),
              focusedErrorBorder: OutlineInputBorder(
                borderRadius: BorderRadius.circular(5),
                borderSide: const BorderSide(color: Color(0xFFF85149)),
              ),
            ),
            onChanged: (value) {
              setState(() {
                draft.setField(key, value);
              });
            },
          ),
        ],
      ),
    );
  }
}

class _InspectorSectionTitle extends StatelessWidget {
  const _InspectorSectionTitle(this.title);

  final String title;

  @override
  Widget build(BuildContext context) {
    return Padding(
      padding: const EdgeInsets.only(top: 4, bottom: 6),
      child: Text(
        title,
        style: const TextStyle(
          fontSize: 10.5,
          fontWeight: FontWeight.w700,
          letterSpacing: 0.8,
          color: Color(0xFF8B949E),
        ),
      ),
    );
  }
}

class _FieldPill extends StatelessWidget {
  const _FieldPill({required this.label, required this.color});

  final String label;
  final Color color;

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1),
      decoration: BoxDecoration(
        color: color.withValues(alpha: 0.16),
        borderRadius: BorderRadius.circular(3),
      ),
      child: Text(
        label,
        style: TextStyle(fontSize: 9.5, color: color, fontWeight: FontWeight.w600),
      ),
    );
  }
}
