import 'package:tagdeck/src/rust/api/library.dart';

enum TagFieldKey {
  title('Title'),
  artist('Artist'),
  albumArtist('Album Artist'),
  album('Album'),
  genre('Genre'),
  year('Year', isNumeric: true, allowNegative: true),
  date('Date'),
  trackNumber('Track #', isNumeric: true),
  totalTracks('Total Tracks', isNumeric: true),
  discNumber('Disc #', isNumeric: true),
  totalDiscs('Total Discs', isNumeric: true),
  composer('Composer'),
  conductor('Conductor'),
  performer('Performer'),
  orchestra('Orchestra'),
  work('Work'),
  movement('Movement'),
  discSubtitle('Disc Subtitle'),
  grouping('Grouping'),
  label('Label'),
  catalogNumber('Catalog #'),
  comment('Comment');

  const TagFieldKey(
    this.displayLabel, {
    this.isNumeric = false,
    this.allowNegative = false,
  });

  final String displayLabel;
  final bool isNumeric;
  final bool allowNegative;
}

enum TriStateKind {
  empty,
  uniform,
  various,
}

class TriStateField {
  const TriStateField({
    required this.kind,
    this.uniformValue,
  });

  final TriStateKind kind;
  final String? uniformValue;
}

enum _DraftEditState {
  untouched,
  setValue,
  clearValue,
}

class _FieldEdit {
  const _FieldEdit(this.state, [this.value]);

  const _FieldEdit.untouched() : this(_DraftEditState.untouched);
  const _FieldEdit.set(String v) : this(_DraftEditState.setValue, v);
  const _FieldEdit.clear() : this(_DraftEditState.clearValue);

  final _DraftEditState state;
  final String? value;
}

class InspectorDraft {
  static const Set<TagFieldKey> whitespaceHygieneFields = <TagFieldKey>{
    TagFieldKey.title,
    TagFieldKey.artist,
    TagFieldKey.albumArtist,
    TagFieldKey.album,
    TagFieldKey.genre,
    TagFieldKey.composer,
    TagFieldKey.conductor,
    TagFieldKey.performer,
    TagFieldKey.orchestra,
    TagFieldKey.work,
    TagFieldKey.discSubtitle,
    TagFieldKey.grouping,
    TagFieldKey.label,
    TagFieldKey.catalogNumber,
  };

  static bool hasWhitespaceIssue(String? raw) {
    if (raw == null || raw.isEmpty) return false;
    return raw != raw.trim() || raw.contains('  ');
  }

  static String cleanWhitespace(String raw) =>
      raw.trim().replaceAll(RegExp(r' {2,}'), ' ');

  InspectorDraft(this.tracks)
      : tracksWithWhitespaceIssues = _countTracksWithWhitespaceIssues(tracks),
        initialCompilation = _computeCompilationState(tracks) {
    for (final key in TagFieldKey.values) {
      _initial[key] = _computeTriState(tracks, key);
      _edits[key] = const _FieldEdit.untouched();
    }
  }

  final List<TrackRowDto> tracks;
  final int tracksWithWhitespaceIssues;
  final bool? initialCompilation;
  bool? _editedCompilation;
  final Map<TagFieldKey, TriStateField> _initial = {};
  final Map<TagFieldKey, _FieldEdit> _edits = {};

  static bool? _computeCompilationState(List<TrackRowDto> rows) {
    if (rows.isEmpty) return false;
    final first = rows.first.compilation;
    for (var i = 1; i < rows.length; i++) {
      if (rows[i].compilation != first) return null;
    }
    return first;
  }

  bool? get compilationValue => _editedCompilation ?? initialCompilation;

  bool get isCompilationEdited => _editedCompilation != null;

  void setCompilation(bool value) {
    if (initialCompilation != null && initialCompilation == value) {
      _editedCompilation = null;
    } else {
      _editedCompilation = value;
    }
  }

  void resetCompilation() {
    _editedCompilation = null;
  }

  bool get hasSelection => tracks.isNotEmpty;

  static int _countTracksWithWhitespaceIssues(List<TrackRowDto> rows) {
    var count = 0;
    for (final row in rows) {
      final dirty = whitespaceHygieneFields.any(
        (key) => hasWhitespaceIssue(readFieldFromRow(row, key)),
      );
      if (dirty) count++;
    }
    return count;
  }

  bool get hasSelectionWhitespaceIssues => tracksWithWhitespaceIssues > 0;

  bool fieldHasWhitespaceIssue(TagFieldKey key) {
    if (!whitespaceHygieneFields.contains(key) || isMarkedClear(key)) {
      return false;
    }
    if (isEdited(key)) {
      return hasWhitespaceIssue(displayText(key));
    }
    final init = initialOf(key);
    if (init.kind == TriStateKind.uniform) {
      return hasWhitespaceIssue(init.uniformValue);
    }
    return false;
  }

  bool fixFieldWhitespace(TagFieldKey key) {
    if (!fieldHasWhitespaceIssue(key)) return false;
    setField(key, cleanWhitespace(displayText(key)));
    return true;
  }

  TriStateField initialOf(TagFieldKey key) =>
      _initial[key] ?? const TriStateField(kind: TriStateKind.empty);

  bool isEdited(TagFieldKey key) =>
      _edits[key]?.state != _DraftEditState.untouched;

  bool isMarkedClear(TagFieldKey key) =>
      _edits[key]?.state == _DraftEditState.clearValue;

  int get dirtyFieldCount =>
      _edits.values
          .where((e) => e.state != _DraftEditState.untouched)
          .length +
      (isCompilationEdited ? 1 : 0);

  bool get isDirty => dirtyFieldCount > 0;

  String displayText(TagFieldKey key) {
    final edit = _edits[key];
    if (edit != null) {
      if (edit.state == _DraftEditState.setValue) {
        return edit.value ?? '';
      }
      if (edit.state == _DraftEditState.clearValue) {
        return '';
      }
    }
    final init = initialOf(key);
    if (init.kind == TriStateKind.uniform) {
      return init.uniformValue ?? '';
    }
    return '';
  }

  String? validationError(TagFieldKey key) {
    final edit = _edits[key];
    if (edit == null || edit.state != _DraftEditState.setValue) {
      return null;
    }
    final raw = (edit.value ?? '').trim();
    if (raw.isEmpty || !key.isNumeric) {
      return null;
    }
    final parsed = int.tryParse(raw);
    if (parsed == null) {
      return 'Must be an integer';
    }
    if (!key.allowNegative && parsed < 0) {
      return 'Must be >= 0';
    }
    return null;
  }

  bool get hasValidationErrors =>
      TagFieldKey.values.any((k) => validationError(k) != null);

  void setField(TagFieldKey key, String text) {
    final init = initialOf(key);
    final trimmed = text;
    if (init.kind == TriStateKind.uniform && init.uniformValue == trimmed) {
      _edits[key] = const _FieldEdit.untouched();
      return;
    }
    if (init.kind == TriStateKind.empty && trimmed.isEmpty) {
      _edits[key] = const _FieldEdit.untouched();
      return;
    }
    if (trimmed.isEmpty) {
      _edits[key] = const _FieldEdit.clear();
    } else {
      _edits[key] = _FieldEdit.set(trimmed);
    }
  }

  void clearField(TagFieldKey key) {
    final init = initialOf(key);
    if (init.kind == TriStateKind.empty) {
      _edits[key] = const _FieldEdit.untouched();
    } else {
      _edits[key] = const _FieldEdit.clear();
    }
  }

  void resetField(TagFieldKey key) {
    _edits[key] = const _FieldEdit.untouched();
  }

  void resetAll() {
    for (final key in TagFieldKey.values) {
      _edits[key] = const _FieldEdit.untouched();
    }
    _editedCompilation = null;
  }

  TagPatchDto toTagPatchDto() {
    if (hasValidationErrors) {
      throw StateError('Cannot build TagPatchDto with validation errors');
    }

    StringPatchDto strPatch(TagFieldKey key) {
      final edit = _edits[key] ?? const _FieldEdit.untouched();
      return switch (edit.state) {
        _DraftEditState.untouched =>
          const StringPatchDto(kind: PatchKindDto.keep),
        _DraftEditState.setValue =>
          StringPatchDto(kind: PatchKindDto.set_, value: edit.value ?? ''),
        _DraftEditState.clearValue =>
          const StringPatchDto(kind: PatchKindDto.clear),
      };
    }

    IntPatchDto intPatch(TagFieldKey key) {
      final edit = _edits[key] ?? const _FieldEdit.untouched();
      return switch (edit.state) {
        _DraftEditState.untouched =>
          const IntPatchDto(kind: PatchKindDto.keep),
        _DraftEditState.setValue => IntPatchDto(
            kind: PatchKindDto.set_,
            value: int.tryParse((edit.value ?? '').trim()),
          ),
        _DraftEditState.clearValue =>
          const IntPatchDto(kind: PatchKindDto.clear),
      };
    }

    UintPatchDto uintPatch(TagFieldKey key) {
      final edit = _edits[key] ?? const _FieldEdit.untouched();
      return switch (edit.state) {
        _DraftEditState.untouched =>
          const UintPatchDto(kind: PatchKindDto.keep),
        _DraftEditState.setValue => UintPatchDto(
            kind: PatchKindDto.set_,
            value: int.tryParse((edit.value ?? '').trim()),
          ),
        _DraftEditState.clearValue =>
          const UintPatchDto(kind: PatchKindDto.clear),
      };
    }

    return TagPatchDto(
      title: strPatch(TagFieldKey.title),
      artist: strPatch(TagFieldKey.artist),
      albumArtist: strPatch(TagFieldKey.albumArtist),
      album: strPatch(TagFieldKey.album),
      genre: strPatch(TagFieldKey.genre),
      year: intPatch(TagFieldKey.year),
      date: strPatch(TagFieldKey.date),
      trackNumber: uintPatch(TagFieldKey.trackNumber),
      totalTracks: uintPatch(TagFieldKey.totalTracks),
      discNumber: uintPatch(TagFieldKey.discNumber),
      totalDiscs: uintPatch(TagFieldKey.totalDiscs),
      composer: strPatch(TagFieldKey.composer),
      conductor: strPatch(TagFieldKey.conductor),
      performer: strPatch(TagFieldKey.performer),
      orchestra: strPatch(TagFieldKey.orchestra),
      work: strPatch(TagFieldKey.work),
      movement: strPatch(TagFieldKey.movement),
      discSubtitle: strPatch(TagFieldKey.discSubtitle),
      grouping: strPatch(TagFieldKey.grouping),
      label: strPatch(TagFieldKey.label),
      catalogNumber: strPatch(TagFieldKey.catalogNumber),
      comment: strPatch(TagFieldKey.comment),
      compilation: _editedCompilation == null
          ? const BoolPatchDto(kind: PatchKindDto.keep)
          : BoolPatchDto(kind: PatchKindDto.set_, value: _editedCompilation),
    );
  }

  static String? readFieldFromRow(TrackRowDto row, TagFieldKey key) {
    return switch (key) {
      TagFieldKey.title => row.title,
      TagFieldKey.artist => row.artist,
      TagFieldKey.albumArtist => row.albumArtist,
      TagFieldKey.album => row.album,
      TagFieldKey.genre => row.genre,
      TagFieldKey.year => row.year?.toString(),
      TagFieldKey.date => row.date,
      TagFieldKey.trackNumber => row.trackNumber?.toString(),
      TagFieldKey.totalTracks => row.totalTracks?.toString(),
      TagFieldKey.discNumber => row.discNumber?.toString(),
      TagFieldKey.totalDiscs => row.totalDiscs?.toString(),
      TagFieldKey.composer => row.composer,
      TagFieldKey.conductor => row.conductor,
      TagFieldKey.performer => row.performer,
      TagFieldKey.orchestra => row.orchestra,
      TagFieldKey.work => row.work,
      TagFieldKey.movement => row.movement,
      TagFieldKey.discSubtitle => row.discSubtitle,
      TagFieldKey.grouping => row.grouping,
      TagFieldKey.label => row.label,
      TagFieldKey.catalogNumber => row.catalogNumber,
      TagFieldKey.comment => row.comment,
    };
  }

  static TriStateField _computeTriState(
    List<TrackRowDto> rows,
    TagFieldKey key,
  ) {
    if (rows.isEmpty) {
      return const TriStateField(kind: TriStateKind.empty);
    }
    final first = _normalizeEmpty(readFieldFromRow(rows.first, key));
    for (var i = 1; i < rows.length; i++) {
      final curr = _normalizeEmpty(readFieldFromRow(rows[i], key));
      if (curr != first) {
        return const TriStateField(kind: TriStateKind.various);
      }
    }
    if (first == null) {
      return const TriStateField(kind: TriStateKind.empty);
    }
    return TriStateField(kind: TriStateKind.uniform, uniformValue: first);
  }

  static String? _normalizeEmpty(String? v) {
    if (v == null || v.isEmpty) return null;
    return v;
  }
}
