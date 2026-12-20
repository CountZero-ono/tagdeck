import 'package:material_ui/material_ui.dart';
import 'package:tagdeck/state/inspector_model.dart';
import 'package:tagdeck/state/library_controller.dart';
import 'package:tagdeck/state/tagdeck_backend.dart';
import 'package:tagdeck/theme/tagdeck_theme.dart';
import 'package:tagdeck/widgets/tag_autocomplete_field.dart';

BrowserDimensionDto? _autocompleteDimensionFor(TagFieldKey key) => switch (key) {
      TagFieldKey.artist => BrowserDimensionDto.artist,
      TagFieldKey.albumArtist => BrowserDimensionDto.albumArtist,
      TagFieldKey.album => BrowserDimensionDto.album,
      TagFieldKey.composer => BrowserDimensionDto.composer,
      TagFieldKey.conductor => BrowserDimensionDto.conductor,
      TagFieldKey.orchestra => BrowserDimensionDto.orchestra,
      TagFieldKey.performer => BrowserDimensionDto.performer,
      TagFieldKey.work => BrowserDimensionDto.work,
      TagFieldKey.genre => BrowserDimensionDto.genre,
      TagFieldKey.grouping => BrowserDimensionDto.grouping,
      TagFieldKey.label => BrowserDimensionDto.label,
      TagFieldKey.catalogNumber => BrowserDimensionDto.catalogNumber,
      TagFieldKey.discSubtitle => BrowserDimensionDto.discSubtitle,
      _ => null,
    };

class TagInspector extends StatefulWidget {
  const TagInspector({
    super.key,
    required this.controller,
    required this.onPreviewAndSave,
    this.onFixSelectedWhitespace,
  });

  final LibraryController controller;
  final VoidCallback onPreviewAndSave;
  final VoidCallback? onFixSelectedWhitespace;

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
    final p = TagDeckPalette.of(context);
    _syncControllersFromDraft();
    final draft = widget.controller.inspectorDraft;
    final count = draft.tracks.length;

    return SizedBox(
      width: widget.controller.inspectorWidth,
      child: Container(
        decoration: BoxDecoration(
          color: p.bgSidebar,
          border: Border(
            left: BorderSide(color: p.border, width: 1),
          ),
        ),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            _buildHeader(p, draft, count),
            if (draft.hasSelectionWhitespaceIssues &&
                widget.onFixSelectedWhitespace != null)
              Container(
                padding: const EdgeInsets.symmetric(
                  horizontal: 10,
                  vertical: 6,
                ),
                decoration: BoxDecoration(
                  color: p.amberBg,
                  border: Border(
                    top: BorderSide(
                      color: p.amberBorder.withValues(alpha: 0.4),
                    ),
                  ),
                ),
                child: Row(
                  children: [
                    Icon(Icons.auto_fix_high, size: 14, color: p.amber),
                    const SizedBox(width: 6),
                    Expanded(
                      child: Tooltip(
                        message:
                            'Whitespace issue in ${draft.tracksWithWhitespaceIssues} track(s)',
                        child: Text(
                          'Whitespace issue in ${draft.tracksWithWhitespaceIssues} track(s)',
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            fontSize: 11,
                            color: p.amber,
                            fontWeight: FontWeight.w500,
                          ),
                        ),
                      ),
                    ),
                    const SizedBox(width: 6),
                    Tooltip(
                      message:
                          'Preview and trim leading/trailing spaces on ${draft.tracksWithWhitespaceIssues} selected track(s)',
                      child: OutlinedButton(
                        key: const ValueKey('inspector-fix-selected'),
                        onPressed: widget.onFixSelectedWhitespace,
                        style: OutlinedButton.styleFrom(
                          minimumSize: const Size(0, 24),
                          tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                          padding: const EdgeInsets.symmetric(horizontal: 8),
                          side: BorderSide(color: p.amberBorder),
                          foregroundColor: p.amber,
                          textStyle: const TextStyle(
                            fontSize: 11,
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                        child: const Text('Fix Selected'),
                      ),
                    ),
                  ],
                ),
              ),
            Divider(height: 1, color: p.border),
            Expanded(
              child: !draft.hasSelection
                  ? Center(
                      child: Padding(
                        padding: const EdgeInsets.all(20),
                        child: Text(
                          'Select one or more tracks to inspect or bulk-edit metadata.\n\n'
                          'Shared fields appear directly; differing fields show <Keep Various>.',
                          textAlign: TextAlign.center,
                          style: TextStyle(
                            fontSize: 12,
                            color: p.textFaint,
                            height: 1.4,
                          ),
                        ),
                      ),
                    )
                  : ListView(
                      padding: const EdgeInsets.fromLTRB(10, 8, 10, 14),
                      children: [
                        const _InspectorSectionTitle('CORE TAGS'),
                        _buildField(p, TagFieldKey.title),
                        _buildField(p, TagFieldKey.artist),
                        _buildField(p, TagFieldKey.albumArtist),
                        _buildField(p, TagFieldKey.album),
                        _buildField(p, TagFieldKey.genre),
                        Row(
                          children: [
                            Expanded(child: _buildField(p, TagFieldKey.year)),
                            const SizedBox(width: 8),
                            Expanded(child: _buildField(p, TagFieldKey.date)),
                          ],
                        ),
                        Row(
                          children: [
                            Expanded(
                              child: _buildField(p, TagFieldKey.trackNumber),
                            ),
                            const SizedBox(width: 8),
                            Expanded(
                              child: _buildField(p, TagFieldKey.totalTracks),
                            ),
                          ],
                        ),
                        Row(
                          children: [
                            Expanded(
                              child: _buildField(p, TagFieldKey.discNumber),
                            ),
                            const SizedBox(width: 8),
                            Expanded(
                              child: _buildField(p, TagFieldKey.totalDiscs),
                            ),
                          ],
                        ),
                        const SizedBox(height: 8),
                        const _InspectorSectionTitle('CLASSICAL & BOX SET'),
                        _buildField(p, TagFieldKey.composer),
                        _buildField(p, TagFieldKey.conductor),
                        _buildField(p, TagFieldKey.performer),
                        _buildField(p, TagFieldKey.orchestra),
                        _buildField(p, TagFieldKey.work),
                        _buildField(p, TagFieldKey.movement),
                        _buildField(p, TagFieldKey.discSubtitle),
                        _buildField(p, TagFieldKey.grouping),
                        Row(
                          children: [
                            Expanded(child: _buildField(p, TagFieldKey.label)),
                            const SizedBox(width: 8),
                            Expanded(
                              child: _buildField(p, TagFieldKey.catalogNumber),
                            ),
                          ],
                        ),
                        _buildField(p, TagFieldKey.comment, maxLines: 3),
                        const SizedBox(height: 6),
                        _buildCompilationField(p, draft),
                      ],
                    ),
            ),
          ],
        ),
      ),
    );
  }

  Widget _buildCompilationField(TagDeckPalette p, InspectorDraft draft) {
    final value = draft.compilationValue;
    final edited = draft.isCompilationEdited;

    return Padding(
      padding: const EdgeInsets.only(bottom: 4),
      child: Row(
        children: [
          SizedBox(
            width: 22,
            height: 22,
            child: Checkbox(
              key: const ValueKey('inspector-compilation-checkbox'),
              tristate: true,
              value: value,
              materialTapTargetSize: MaterialTapTargetSize.shrinkWrap,
              visualDensity: VisualDensity.compact,
              onChanged: (_) {
                setState(() {
                  draft.setCompilation(value != true);
                });
              },
            ),
          ),
          const SizedBox(width: 6),
          Expanded(
            child: GestureDetector(
              onTap: () {
                setState(() {
                  draft.setCompilation(value != true);
                });
              },
              child: Text(
                value == null
                    ? 'Part of a Compilation (<Keep Various>)'
                    : 'Part of a Compilation',
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(
                  fontSize: 11.5,
                  color: edited ? p.accent : p.textSecondary,
                  fontWeight: edited ? FontWeight.w600 : FontWeight.w500,
                ),
              ),
            ),
          ),
          if (edited)
            Tooltip(
              message: 'Revert Part of a Compilation edit',
              child: InkWell(
                onTap: () {
                  setState(() {
                    draft.resetCompilation();
                  });
                },
                borderRadius: BorderRadius.circular(3),
                child: Padding(
                  padding: const EdgeInsets.symmetric(
                    horizontal: 4,
                    vertical: 2,
                  ),
                  child: Text(
                    'Undo',
                    style: TextStyle(
                      fontSize: 10.5,
                      color: p.accent,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                ),
              ),
            ),
        ],
      ),
    );
  }

  Widget _buildHeader(
    TagDeckPalette p,
    InspectorDraft draft,
    int count,
  ) {
    final canSave =
        draft.hasSelection && draft.isDirty && !draft.hasValidationErrors;
    final title = switch (count) {
      0 => 'INSPECTOR',
      1 => '1 TRACK SELECTED',
      _ => '$count TRACKS SELECTED',
    };

    return Container(
      padding: const EdgeInsets.fromLTRB(10, 8, 10, 8),
      color: p.bgPaneHeader,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              Text(
                title,
                style: TextStyle(
                  fontSize: 11,
                  fontWeight: FontWeight.w700,
                  letterSpacing: 0.7,
                  color: p.textSecondary,
                ),
              ),
              const Spacer(),
              if (draft.isDirty)
                Tooltip(
                  message: 'Discard all unsaved inspector edits',
                  child: TextButton(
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
                ),
            ],
          ),
          const SizedBox(height: 6),
          Tooltip(
            message:
                'Preview tag changes in a dry run before writing to disk (Ctrl+S)',
            child: FilledButton.icon(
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
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
              ),
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildField(
    TagDeckPalette p,
    TagFieldKey key, {
    int maxLines = 1,
  }) {
    final draft = widget.controller.inspectorDraft;
    final init = draft.initialOf(key);
    final edited = draft.isEdited(key);
    final cleared = draft.isMarkedClear(key);
    final errorText = draft.validationError(key);
    final dirtySpaces = draft.fieldHasWhitespaceIssue(key);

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
                child: Tooltip(
                  message: key == TagFieldKey.artist
                      ? 'Artist — separate multiple artists with "; " (saved as multi-value ARTIST tags for LMS & Volumio)'
                      : key.displayLabel,
                  waitDuration: const Duration(milliseconds: 400),
                  child: Text(
                    key.displayLabel,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(
                      fontSize: 11,
                      fontWeight: edited ? FontWeight.w600 : FontWeight.w500,
                      color: edited ? p.accentText : p.textMuted,
                    ),
                  ),
                ),
              ),
              const SizedBox(width: 4),
              if (init.kind == TriStateKind.various && !edited)
                _FieldPill(label: 'Various', color: p.textFaint)
              else if (cleared)
                _FieldPill(label: 'Clear', color: p.danger)
              else if (edited)
                _FieldPill(label: 'Edited', color: p.accentBorder),
              if (dirtySpaces) ...[
                const SizedBox(width: 4),
                _FieldPill(label: 'Spaces', color: p.amber),
              ],
              const Spacer(),
              if (dirtySpaces)
                Tooltip(
                  message: 'Trim leading/trailing spaces in ${key.displayLabel}',
                  child: InkWell(
                    key: ValueKey('inspector-fix-${key.name}'),
                    onTap: () {
                      setState(() {
                        draft.fixFieldWhitespace(key);
                        _controllers[key]!.text = draft.displayText(key);
                      });
                    },
                    child: Padding(
                      padding: const EdgeInsets.symmetric(horizontal: 4),
                      child: Text(
                        'Fix',
                        style: TextStyle(
                          fontSize: 10.5,
                          fontWeight: FontWeight.w700,
                          color: p.amber,
                        ),
                      ),
                    ),
                  ),
                ),
              if (edited)
                Tooltip(
                  message: 'Revert ${key.displayLabel} to its saved value',
                  child: InkWell(
                    onTap: () {
                      setState(() {
                        draft.resetField(key);
                        _controllers[key]!.text = draft.displayText(key);
                      });
                    },
                    child: Padding(
                      padding: const EdgeInsets.symmetric(horizontal: 3),
                      child: Text(
                        'Undo',
                        style: TextStyle(
                          fontSize: 10.5,
                          color: p.textMuted,
                        ),
                      ),
                    ),
                  ),
                ),
              if (!cleared &&
                  (init.kind != TriStateKind.empty || edited))
                Tooltip(
                  message: 'Mark ${key.displayLabel} to be cleared',
                  child: InkWell(
                    onTap: () {
                      setState(() {
                        draft.clearField(key);
                        _controllers[key]!.text = '';
                      });
                    },
                    child: Icon(
                      Icons.clear,
                      size: 13,
                      color: p.textFaint,
                    ),
                  ),
                ),
            ],
          ),
          const SizedBox(height: 3),
          () {
            final acDim = _autocompleteDimensionFor(key);
            final inputDecoration = InputDecoration(
              hintText: hintText,
              hintStyle: TextStyle(
                fontSize: 12,
                fontStyle: FontStyle.italic,
                color: cleared ? p.danger : p.textFaint,
              ),
              errorText: errorText,
              errorStyle: const TextStyle(fontSize: 10.5),
              isDense: true,
              filled: true,
              fillColor: p.bgInput,
              contentPadding:
                  const EdgeInsets.symmetric(horizontal: 8, vertical: 7),
              enabledBorder: OutlineInputBorder(
                borderRadius: BorderRadius.circular(5),
                borderSide: BorderSide(
                  color: edited ? p.accentBorder : p.border,
                ),
              ),
              focusedBorder: OutlineInputBorder(
                borderRadius: BorderRadius.circular(5),
                borderSide: BorderSide(color: p.accent),
              ),
              errorBorder: OutlineInputBorder(
                borderRadius: BorderRadius.circular(5),
                borderSide: BorderSide(color: p.danger),
              ),
              focusedErrorBorder: OutlineInputBorder(
                borderRadius: BorderRadius.circular(5),
                borderSide: BorderSide(color: p.danger),
              ),
            );
            void handleChanged(String value) {
              setState(() {
                draft.setField(key, value);
              });
            }

            if (acDim != null && maxLines == 1) {
              return TagAutocompleteField(
                fieldKey: ValueKey('inspector-${key.name}'),
                controller: _controllers[key]!,
                style: TextStyle(fontSize: 12, color: p.textPrimary),
                decoration: inputDecoration,
                multiValueSemicolon: key == TagFieldKey.artist,
                suggestionsProvider: () =>
                    widget.controller.cachedAutocompleteSuggestions(acDim),
                onFocusPrefetch: () =>
                    widget.controller.prefetchAutocomplete(acDim),
                onChanged: handleChanged,
              );
            }
            return TextField(
              key: ValueKey('inspector-${key.name}'),
              controller: _controllers[key],
              maxLines: maxLines,
              style: TextStyle(fontSize: 12, color: p.textPrimary),
              decoration: inputDecoration,
              onChanged: handleChanged,
            );
          }(),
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
    final p = TagDeckPalette.of(context);
    return Padding(
      padding: const EdgeInsets.only(top: 4, bottom: 6),
      child: Text(
        title,
        style: TextStyle(
          fontSize: 10.5,
          fontWeight: FontWeight.w700,
          letterSpacing: 0.8,
          color: p.textMuted,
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
