import 'package:material_ui/material_ui.dart';
import 'package:tagdeck/state/box_set_model.dart';
import 'package:tagdeck/state/library_controller.dart';
import 'package:tagdeck/state/tagdeck_backend.dart';
import 'package:tagdeck/theme/tagdeck_theme.dart';
import 'package:tagdeck/widgets/tag_autocomplete_field.dart';

class BoxSetWizardDialog extends StatefulWidget {
  const BoxSetWizardDialog({
    super.key,
    required this.tracks,
    this.libraryController,
  });

  final List<TrackRowDto> tracks;
  final LibraryController? libraryController;

  @override
  State<BoxSetWizardDialog> createState() => _BoxSetWizardDialogState();
}

class _BoxSetWizardDialogState extends State<BoxSetWizardDialog> {
  late final BoxSetDraft _draft = BoxSetDraft.fromTracks(widget.tracks);

  late final TextEditingController _boxTitleCtrl =
      TextEditingController(text: _draft.boxTitle);
  late final TextEditingController _groupingCtrl =
      TextEditingController(text: _draft.grouping);
  late final TextEditingController _albumArtistCtrl =
      TextEditingController(text: _draft.albumArtist);
  late final TextEditingController _composerCtrl =
      TextEditingController(text: _draft.composer);
  late final TextEditingController _conductorCtrl =
      TextEditingController(text: _draft.conductor);
  late final TextEditingController _orchestraCtrl =
      TextEditingController(text: _draft.orchestra);
  late final TextEditingController _genreCtrl =
      TextEditingController(text: _draft.genre);
  late final TextEditingController _labelCtrl =
      TextEditingController(text: _draft.label);
  late final TextEditingController _catalogCtrl =
      TextEditingController(text: _draft.catalogNumber);
  late final TextEditingController _yearCtrl =
      TextEditingController(text: _draft.yearText);
  late final TextEditingController _totalDiscsCtrl =
      TextEditingController(text: _draft.totalDiscsText);

  late final List<TextEditingController> _discSubCtrls = _draft.discs
      .map((d) => TextEditingController(text: d.subtitle))
      .toList();

  String? _validationError;

  @override
  void dispose() {
    _boxTitleCtrl.dispose();
    _groupingCtrl.dispose();
    _albumArtistCtrl.dispose();
    _composerCtrl.dispose();
    _conductorCtrl.dispose();
    _orchestraCtrl.dispose();
    _genreCtrl.dispose();
    _labelCtrl.dispose();
    _catalogCtrl.dispose();
    _yearCtrl.dispose();
    _totalDiscsCtrl.dispose();
    for (final c in _discSubCtrls) {
      c.dispose();
    }
    super.dispose();
  }

  void _syncDraftFromControllers() {
    _draft.boxTitle = _boxTitleCtrl.text;
    _draft.grouping = _groupingCtrl.text;
    _draft.albumArtist = _albumArtistCtrl.text;
    _draft.composer = _composerCtrl.text;
    _draft.conductor = _conductorCtrl.text;
    _draft.orchestra = _orchestraCtrl.text;
    _draft.genre = _genreCtrl.text;
    _draft.label = _labelCtrl.text;
    _draft.catalogNumber = _catalogCtrl.text;
    _draft.yearText = _yearCtrl.text;
    _draft.totalDiscsText = _totalDiscsCtrl.text;
    for (var i = 0; i < _draft.discs.length; i++) {
      _draft.discs[i].subtitle = _discSubCtrls[i].text;
    }
  }

  void _applyFolderSubtitles() {
    _syncDraftFromControllers();
    _draft.deriveSubtitlesFromFolders();
    for (var i = 0; i < _draft.discs.length; i++) {
      _discSubCtrls[i].text = _draft.discs[i].subtitle;
    }
    setState(() {});
  }

  void _applyAlbumSubtitles() {
    _syncDraftFromControllers();
    _draft.deriveSubtitlesFromAlbums();
    for (var i = 0; i < _draft.discs.length; i++) {
      _discSubCtrls[i].text = _draft.discs[i].subtitle;
    }
    setState(() {});
  }

  void _clearSubtitles() {
    _syncDraftFromControllers();
    for (var i = 0; i < _draft.discs.length; i++) {
      _draft.discs[i].subtitle = '';
      _discSubCtrls[i].text = '';
    }
    setState(() {});
  }

  void _submit() {
    _syncDraftFromControllers();
    final err = _draft.validate();
    if (err != null) {
      setState(() => _validationError = err);
      return;
    }
    Navigator.of(context).pop(_draft.toRequestDto());
  }

  @override
  Widget build(BuildContext context) {
    final p = TagDeckPalette.of(context);

    return AlertDialog(
      backgroundColor: p.bgToolbar,
      title: Row(
        children: [
          Icon(Icons.library_books_outlined, size: 20, color: p.accent),
          const SizedBox(width: 8),
          Expanded(
            child: Text(
              'Classical & Box Set Wizard • ${widget.tracks.length} track(s)',
              style: const TextStyle(fontSize: 15, fontWeight: FontWeight.w600),
            ),
          ),
        ],
      ),
      content: SizedBox(
        width: 760,
        height: 520,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(
              'Sets ALBUM = Box Title and per-disc DISCNUMBER / DISCSUBTITLE / TOTALDISCS '
              'for native LMS Material Skin accordions. Blank optional fields preserve existing track tags.',
              style: TextStyle(fontSize: 11.5, color: p.textMuted),
            ),
            if (_validationError != null) ...[
              const SizedBox(height: 8),
              Container(
                padding: const EdgeInsets.all(8),
                decoration: BoxDecoration(
                  color: p.dangerBg,
                  borderRadius: BorderRadius.circular(5),
                  border: Border.all(color: p.danger),
                ),
                child: Text(
                  _validationError!,
                  style: TextStyle(fontSize: 11.5, color: p.dangerText),
                ),
              ),
            ],
            const SizedBox(height: 10),
            Expanded(
              child: SingleChildScrollView(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Row(
                      children: [
                        Expanded(
                          flex: 2,
                          child: _BoxField(
                            fieldKey: const ValueKey('boxset-title'),
                            label: 'Box Title (ALBUM) *',
                            hint: 'e.g. Karajan: Complete DG Recordings',
                            controller: _boxTitleCtrl,
                            libraryController: widget.libraryController,
                            autocompleteDimension: BrowserDimensionDto.album,
                            onChanged: (_) => setState(() {}),
                          ),
                        ),
                        const SizedBox(width: 8),
                        Expanded(
                          child: _BoxField(
                            label: 'Grouping',
                            hint: 'Keep existing',
                            controller: _groupingCtrl,
                            libraryController: widget.libraryController,
                            autocompleteDimension: BrowserDimensionDto.grouping,
                          ),
                        ),
                        const SizedBox(width: 8),
                        SizedBox(
                          width: 96,
                          child: _BoxField(
                            fieldKey: const ValueKey('boxset-total-discs'),
                            label: 'Total Discs',
                            hint: '1',
                            controller: _totalDiscsCtrl,
                            keyboardType: TextInputType.number,
                          ),
                        ),
                      ],
                    ),
                    const SizedBox(height: 8),
                    Row(
                      children: [
                        Expanded(
                          child: _BoxField(
                            label: 'Album Artist',
                            hint: 'Keep existing',
                            controller: _albumArtistCtrl,
                            libraryController: widget.libraryController,
                            autocompleteDimension:
                                BrowserDimensionDto.albumArtist,
                          ),
                        ),
                        const SizedBox(width: 8),
                        Expanded(
                          child: _BoxField(
                            label: 'Composer',
                            hint: 'Keep existing',
                            controller: _composerCtrl,
                            libraryController: widget.libraryController,
                            autocompleteDimension: BrowserDimensionDto.composer,
                          ),
                        ),
                        const SizedBox(width: 8),
                        Expanded(
                          child: _BoxField(
                            label: 'Conductor',
                            hint: 'Keep existing',
                            controller: _conductorCtrl,
                            libraryController: widget.libraryController,
                            autocompleteDimension:
                                BrowserDimensionDto.conductor,
                          ),
                        ),
                      ],
                    ),
                    const SizedBox(height: 8),
                    Row(
                      children: [
                        Expanded(
                          child: _BoxField(
                            label: 'Orchestra / Ensemble',
                            hint: 'Keep existing',
                            controller: _orchestraCtrl,
                            libraryController: widget.libraryController,
                            autocompleteDimension:
                                BrowserDimensionDto.orchestra,
                          ),
                        ),
                        const SizedBox(width: 8),
                        Expanded(
                          child: _BoxField(
                            label: 'Genre',
                            hint: 'Keep existing',
                            controller: _genreCtrl,
                            libraryController: widget.libraryController,
                            autocompleteDimension: BrowserDimensionDto.genre,
                          ),
                        ),
                        const SizedBox(width: 8),
                        Expanded(
                          child: _BoxField(
                            label: 'Label',
                            hint: 'Keep existing',
                            controller: _labelCtrl,
                            libraryController: widget.libraryController,
                            autocompleteDimension: BrowserDimensionDto.label,
                          ),
                        ),
                        const SizedBox(width: 8),
                        SizedBox(
                          width: 110,
                          child: _BoxField(
                            label: 'Catalog #',
                            hint: 'Keep',
                            controller: _catalogCtrl,
                            libraryController: widget.libraryController,
                            autocompleteDimension:
                                BrowserDimensionDto.catalogNumber,
                          ),
                        ),
                        const SizedBox(width: 8),
                        SizedBox(
                          width: 76,
                          child: _BoxField(
                            label: 'Year',
                            hint: 'Keep',
                            controller: _yearCtrl,
                            keyboardType: TextInputType.number,
                          ),
                        ),
                      ],
                    ),
                    const SizedBox(height: 10),
                    Wrap(
                      spacing: 6,
                      runSpacing: 4,
                      crossAxisAlignment: WrapCrossAlignment.center,
                      children: [
                        Text(
                          'DISCS (${_draft.discs.length})',
                          style: TextStyle(
                            fontSize: 11,
                            fontWeight: FontWeight.w700,
                            letterSpacing: 0.7,
                            color: p.textMuted,
                          ),
                        ),
                        TextButton(
                          onPressed: _applyFolderSubtitles,
                          child: const Text(
                            'Subtitles from Folders',
                            style: TextStyle(fontSize: 11.5),
                          ),
                        ),
                        TextButton(
                          onPressed: _applyAlbumSubtitles,
                          child: const Text(
                            'Subtitles from Albums',
                            style: TextStyle(fontSize: 11.5),
                          ),
                        ),
                        TextButton(
                          key: const ValueKey('boxset-clear-subtitles-btn'),
                          onPressed: _clearSubtitles,
                          child: const Text(
                            'Clear Subtitles',
                            style: TextStyle(fontSize: 11.5),
                          ),
                        ),
                        Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            Checkbox(
                              value: _draft.setTotalTracksPerDisc,
                              onChanged: (v) => setState(
                                () => _draft.setTotalTracksPerDisc = v ?? true,
                              ),
                            ),
                            Text(
                              'Set Total Tracks/disc',
                              style: TextStyle(
                                fontSize: 11.5,
                                color: p.textSecondary,
                              ),
                            ),
                          ],
                        ),
                      ],
                    ),
                    const SizedBox(height: 6),
                    Container(
                      decoration: BoxDecoration(
                        color: p.bgInput,
                        borderRadius: BorderRadius.circular(6),
                        border: Border.all(color: p.border),
                      ),
                      child: Column(
                        children: [
                          for (var i = 0; i < _draft.discs.length; i++) ...[
                            if (i > 0) Divider(height: 1, color: p.border),
                            Padding(
                              padding: const EdgeInsets.symmetric(
                                horizontal: 10,
                                vertical: 6,
                              ),
                              child: Row(
                                children: [
                                  SizedBox(
                                    width: 68,
                                    child: Text(
                                      'Disc ${_draft.discs[i].discNumber}',
                                      style: TextStyle(
                                        fontSize: 12,
                                        fontWeight: FontWeight.w600,
                                        color: p.accentText,
                                      ),
                                    ),
                                  ),
                                  SizedBox(
                                    width: 72,
                                    child: Text(
                                      '${_draft.discs[i].tracks.length} trk',
                                      style: TextStyle(
                                        fontSize: 11.5,
                                        color: p.textMuted,
                                      ),
                                    ),
                                  ),
                                  Expanded(
                                    child: TextField(
                                      key: ValueKey(
                                        'boxset-disc-subtitle-${_draft.discs[i].discNumber}',
                                      ),
                                      controller: _discSubCtrls[i],
                                      onChanged: (_) => setState(() {}),
                                      style: TextStyle(
                                        fontSize: 12,
                                        color: p.textPrimary,
                                      ),
                                      decoration: InputDecoration(
                                        hintText: _draft.discs[i].sourceFolder.isEmpty
                                            ? 'Disc Subtitle (DISCSUBTITLE)'
                                            : 'Folder: ${_draft.discs[i].sourceFolder}',
                                        hintStyle: TextStyle(
                                          fontSize: 11.5,
                                          color: p.textFaint,
                                        ),
                                        isDense: true,
                                        contentPadding: const EdgeInsets.symmetric(
                                          horizontal: 8,
                                          vertical: 7,
                                        ),
                                        border: OutlineInputBorder(
                                          borderRadius: BorderRadius.circular(4),
                                          borderSide: BorderSide(color: p.borderStrong),
                                        ),
                                      ),
                                    ),
                                  ),
                                ],
                              ),
                            ),
                          ],
                        ],
                      ),
                    ),
                    const SizedBox(height: 10),
                    Container(
                      padding: const EdgeInsets.all(8),
                      decoration: BoxDecoration(
                        color: p.bgPaneSubHeader,
                        borderRadius: BorderRadius.circular(5),
                        border: Border.all(color: p.border),
                      ),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(
                            'LMS MATERIAL SKIN ACCORDION PREVIEW',
                            style: TextStyle(
                              fontSize: 10,
                              fontWeight: FontWeight.w700,
                              letterSpacing: 0.6,
                              color: p.textMuted,
                            ),
                          ),
                          const SizedBox(height: 4),
                          Text(
                            _boxTitleCtrl.text.trim().isEmpty
                                ? '<Box Title>'
                                : _boxTitleCtrl.text.trim(),
                            style: TextStyle(
                              fontSize: 12,
                              fontWeight: FontWeight.w600,
                              color: p.textPrimary,
                            ),
                          ),
                          for (var i = 0; i < _draft.discs.length; i++)
                            Padding(
                              padding: const EdgeInsets.only(left: 12, top: 2),
                              child: Text(
                                '▸ Disc ${_draft.discs[i].discNumber}'
                                '${_discSubCtrls[i].text.trim().isNotEmpty ? ': ${_discSubCtrls[i].text.trim()}' : ''}'
                                ' (${_draft.discs[i].tracks.length} tracks)',
                                style: TextStyle(
                                  fontSize: 11.5,
                                  color: p.textSecondary,
                                ),
                              ),
                            ),
                        ],
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Cancel'),
        ),
        FilledButton.icon(
          key: const ValueKey('boxset-preview-btn'),
          onPressed: _submit,
          icon: const Icon(Icons.fact_check_outlined, size: 16),
          label: const Text('Preview Changes...'),
        ),
      ],
    );
  }
}

class _BoxField extends StatelessWidget {
  const _BoxField({
    this.fieldKey,
    required this.label,
    required this.hint,
    required this.controller,
    this.keyboardType,
    this.onChanged,
    this.libraryController,
    this.autocompleteDimension,
  });

  final Key? fieldKey;
  final String label;
  final String hint;
  final TextEditingController controller;
  final TextInputType? keyboardType;
  final ValueChanged<String>? onChanged;
  final LibraryController? libraryController;
  final BrowserDimensionDto? autocompleteDimension;

  @override
  Widget build(BuildContext context) {
    final p = TagDeckPalette.of(context);
    final decoration = InputDecoration(
      hintText: hint,
      hintStyle: TextStyle(fontSize: 11.5, color: p.textFaint),
      isDense: true,
      filled: true,
      fillColor: p.bgInput,
      contentPadding: const EdgeInsets.symmetric(
        horizontal: 8,
        vertical: 7,
      ),
      border: OutlineInputBorder(
        borderRadius: BorderRadius.circular(4),
        borderSide: BorderSide(color: p.borderStrong),
      ),
    );
    final lib = libraryController;
    final dim = autocompleteDimension;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(
          label,
          style: TextStyle(fontSize: 11, color: p.textMuted),
        ),
        const SizedBox(height: 3),
        if (lib != null && dim != null)
          TagAutocompleteField(
            fieldKey: fieldKey,
            controller: controller,
            keyboardType: keyboardType,
            onChanged: onChanged,
            style: TextStyle(fontSize: 12, color: p.textPrimary),
            decoration: decoration,
            suggestionsProvider: () => lib.cachedAutocompleteSuggestions(dim),
            onFocusPrefetch: () => lib.prefetchAutocomplete(dim),
          )
        else
          TextField(
            key: fieldKey,
            controller: controller,
            keyboardType: keyboardType,
            onChanged: onChanged,
            style: TextStyle(fontSize: 12, color: p.textPrimary),
            decoration: decoration,
          ),
      ],
    );
  }
}
