import 'package:material_ui/material_ui.dart';
import 'package:tagdeck/state/library_controller.dart';
import 'package:tagdeck/state/tagdeck_backend.dart';
import 'package:tagdeck/theme/tagdeck_theme.dart';

class LyricsApplyResult {
  const LyricsApplyResult({
    required this.patches,
    required this.lrcSidecars,
  });

  final List<PerTrackTagPatchDto> patches;
  final List<LrcSidecarWriteDto> lrcSidecars;
}

class LyricsDialog extends StatefulWidget {
  const LyricsDialog({
    super.key,
    required this.controller,
    required this.tracks,
  });

  final LibraryController controller;
  final List<TrackRowDto> tracks;

  @override
  State<LyricsDialog> createState() => _LyricsDialogState();
}

class _LyricsDialogState extends State<LyricsDialog> {
  bool _loading = true;
  String? _error;
  List<LyricsLookupResultDto> _results = const <LyricsLookupResultDto>[];
  final Set<int> _checkedTrackIds = <int>{};
  int? _focusedTrackId;
  bool _preferSynced = true;
  bool _alsoSaveLrcSidecar = false;

  @override
  void initState() {
    super.initState();
    _fetchAll();
  }

  Future<void> _fetchAll() async {
    setState(() {
      _loading = true;
      _error = null;
    });
    final ids = widget.tracks.map((t) => t.id.toInt()).toList();
    final res = await widget.controller.fetchTrackLyrics(ids);
    if (!mounted) return;
    if (res == null) {
      setState(() {
        _loading = false;
        _error = widget.controller.errorMessage ?? 'Lyrics lookup failed.';
      });
      return;
    }

    final checked = <int>{};
    for (final r in res) {
      final hasLyrics =
          (r.syncedLyrics != null && r.syncedLyrics!.trim().isNotEmpty) ||
          (r.plainLyrics != null && r.plainLyrics!.trim().isNotEmpty);
      // Fill-empty-only default: only pre-check tracks that don't already have embedded lyrics.
      if (hasLyrics && !r.existingLyricsPresent) {
        checked.add(r.trackId.toInt());
      }
    }

    setState(() {
      _loading = false;
      _results = res;
      _checkedTrackIds
        ..clear()
        ..addAll(checked);
      _focusedTrackId = res.isNotEmpty ? res.first.trackId.toInt() : null;
    });
  }

  String? _selectedTextFor(LyricsLookupResultDto r) {
    if (_preferSynced) {
      if (r.syncedLyrics != null && r.syncedLyrics!.trim().isNotEmpty) {
        return r.syncedLyrics;
      }
      return r.plainLyrics;
    }
    if (r.plainLyrics != null && r.plainLyrics!.trim().isNotEmpty) {
      return r.plainLyrics;
    }
    return r.syncedLyrics;
  }

  void _submit() {
    const keepStr = StringPatchDto(kind: PatchKindDto.keep, value: null);
    const keepInt = IntPatchDto(kind: PatchKindDto.keep, value: null);
    const keepUint = UintPatchDto(kind: PatchKindDto.keep, value: null);
    const keepBool = BoolPatchDto(kind: PatchKindDto.keep, value: null);

    final patches = <PerTrackTagPatchDto>[];
    final sidecars = <LrcSidecarWriteDto>[];

    for (final r in _results) {
      if (!_checkedTrackIds.contains(r.trackId.toInt())) continue;
      final text = _selectedTextFor(r);
      if (text == null || text.trim().isEmpty) continue;

      patches.add(
        PerTrackTagPatchDto(
          trackId: r.trackId,
          patch: TagPatchDto(
            title: keepStr,
            artist: keepStr,
            albumArtist: keepStr,
            album: keepStr,
            genre: keepStr,
            year: keepInt,
            date: keepStr,
            trackNumber: keepUint,
            totalTracks: keepUint,
            discNumber: keepUint,
            totalDiscs: keepUint,
            composer: keepStr,
            conductor: keepStr,
            performer: keepStr,
            orchestra: keepStr,
            work: keepStr,
            movement: keepStr,
            discSubtitle: keepStr,
            grouping: keepStr,
            label: keepStr,
            catalogNumber: keepStr,
            comment: keepStr,
            compilation: keepBool,
            lyrics: StringPatchDto(kind: PatchKindDto.set_, value: text),
          ),
          extraSet: const <ExtraTagEntryDto>[],
        ),
      );

      if (_alsoSaveLrcSidecar &&
          r.syncedLyrics != null &&
          r.syncedLyrics!.trim().isNotEmpty) {
        sidecars.add(
          LrcSidecarWriteDto(
            trackId: r.trackId,
            syncedLyrics: r.syncedLyrics!,
          ),
        );
      }
    }

    Navigator.of(context).pop(
      LyricsApplyResult(patches: patches, lrcSidecars: sidecars),
    );
  }

  @override
  Widget build(BuildContext context) {
    final p = TagDeckPalette.of(context);
    final trackById = <int, TrackRowDto>{
      for (final t in widget.tracks) t.id.toInt(): t,
    };
    final focused = _results
        .where((r) => r.trackId.toInt() == _focusedTrackId)
        .firstOrNull;
    final focusedText = focused != null ? _selectedTextFor(focused) : null;

    return AlertDialog(
      backgroundColor: p.bgToolbar,
      title: Row(
        children: [
          Icon(Icons.lyrics_outlined, color: p.accent, size: 20),
          const SizedBox(width: 8),
          Expanded(
            child: Text(
              'Fetch Online Lyrics (LRCLIB) • ${widget.tracks.length} track(s)',
              style: const TextStyle(fontSize: 15, fontWeight: FontWeight.w600),
            ),
          ),
        ],
      ),
      content: SizedBox(
        width: 820,
        height: 460,
        child: _loading
            ? const Center(
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    CircularProgressIndicator(),
                    SizedBox(height: 12),
                    Text('Searching LRCLIB for lyrics...'),
                  ],
                ),
              )
            : _error != null
                ? Center(
                    child: Text(
                      _error!,
                      style: TextStyle(color: p.danger, fontSize: 13),
                    ),
                  )
                : Column(
                    children: [
                      Wrap(
                        spacing: 16,
                        runSpacing: 4,
                        crossAxisAlignment: WrapCrossAlignment.center,
                        children: [
                          Row(
                            mainAxisSize: MainAxisSize.min,
                            children: [
                              Checkbox(
                                key: const ValueKey('lyrics-prefer-synced-cb'),
                                value: _preferSynced,
                                onChanged: (v) =>
                                    setState(() => _preferSynced = v ?? true),
                              ),
                              const Text(
                                'Prefer time-synced lyrics ([mm:ss.xx])',
                                style: TextStyle(fontSize: 12),
                              ),
                            ],
                          ),
                          Row(
                            mainAxisSize: MainAxisSize.min,
                            children: [
                              Checkbox(
                                key: const ValueKey('lyrics-save-lrc-cb'),
                                value: _alsoSaveLrcSidecar,
                                onChanged: (v) => setState(
                                  () => _alsoSaveLrcSidecar = v ?? false,
                                ),
                              ),
                              const Text(
                                'Also save synced .lrc sidecar file',
                                style: TextStyle(fontSize: 12),
                              ),
                            ],
                          ),
                        ],
                      ),
                      const SizedBox(height: 8),
                      Expanded(
                        child: Row(
                          children: [
                            Expanded(
                              flex: 5,
                              child: Container(
                                decoration: BoxDecoration(
                                  color: p.bgPane,
                                  borderRadius: BorderRadius.circular(6),
                                  border: Border.all(color: p.border),
                                ),
                                child: ListView.separated(
                                  itemCount: _results.length,
                                  separatorBuilder: (_, _) =>
                                      Divider(height: 1, color: p.border),
                                  itemBuilder: (_, i) {
                                    final r = _results[i];
                                    final tid = r.trackId.toInt();
                                    final track = trackById[tid];
                                    final hasText =
                                        _selectedTextFor(r) != null;
                                    final isSelected = _focusedTrackId == tid;
                                    final (badgeLabel, badgeColor) =
                                        switch (r.status) {
                                      LyricsMatchStatusDto.synced => (
                                        'Synced',
                                        p.accent,
                                      ),
                                      LyricsMatchStatusDto.plain => (
                                        'Plain',
                                        p.success,
                                      ),
                                      LyricsMatchStatusDto.instrumental => (
                                        'Instrumental',
                                        p.textMuted,
                                      ),
                                      LyricsMatchStatusDto.notFound => (
                                        'Not Found',
                                        p.textMuted,
                                      ),
                                      LyricsMatchStatusDto.error => (
                                        'Error',
                                        p.danger,
                                      ),
                                    };
                                    return InkWell(
                                      onTap: () =>
                                          setState(() => _focusedTrackId = tid),
                                      child: Container(
                                        color: isSelected
                                            ? p.bgSelectedSubtle
                                            : null,
                                        padding: const EdgeInsets.symmetric(
                                          horizontal: 6,
                                          vertical: 6,
                                        ),
                                        child: Row(
                                          children: [
                                            Checkbox(
                                              value: _checkedTrackIds
                                                  .contains(tid),
                                              onChanged: hasText
                                                  ? (v) {
                                                      setState(() {
                                                        if (v == true) {
                                                          _checkedTrackIds
                                                              .add(tid);
                                                        } else {
                                                          _checkedTrackIds
                                                              .remove(tid);
                                                        }
                                                      });
                                                    }
                                                  : null,
                                            ),
                                            Expanded(
                                              child: Column(
                                                crossAxisAlignment:
                                                    CrossAxisAlignment.start,
                                                children: [
                                                  Text(
                                                    track?.title ??
                                                        track?.relPath ??
                                                        'Track #$tid',
                                                    maxLines: 1,
                                                    overflow:
                                                        TextOverflow.ellipsis,
                                                    style: TextStyle(
                                                      fontSize: 12,
                                                      fontWeight:
                                                          FontWeight.w600,
                                                      color: p.textPrimary,
                                                    ),
                                                  ),
                                                  Text(
                                                    '${track?.artist ?? 'Unknown Artist'}${r.existingLyricsPresent ? ' • Has lyrics' : ''}',
                                                    maxLines: 1,
                                                    overflow:
                                                        TextOverflow.ellipsis,
                                                    style: TextStyle(
                                                      fontSize: 11,
                                                      color: p.textMuted,
                                                    ),
                                                  ),
                                                ],
                                              ),
                                            ),
                                            Container(
                                              padding:
                                                  const EdgeInsets.symmetric(
                                                horizontal: 6,
                                                vertical: 2,
                                              ),
                                              decoration: BoxDecoration(
                                                color: badgeColor
                                                    .withValues(alpha: 0.16),
                                                borderRadius:
                                                    BorderRadius.circular(4),
                                              ),
                                              child: Text(
                                                badgeLabel,
                                                style: TextStyle(
                                                  fontSize: 10.5,
                                                  fontWeight: FontWeight.w600,
                                                  color: badgeColor,
                                                ),
                                              ),
                                            ),
                                          ],
                                        ),
                                      ),
                                    );
                                  },
                                ),
                              ),
                            ),
                            const SizedBox(width: 10),
                            Expanded(
                              flex: 6,
                              child: Container(
                                padding: const EdgeInsets.all(10),
                                decoration: BoxDecoration(
                                  color: p.bgPane,
                                  borderRadius: BorderRadius.circular(6),
                                  border: Border.all(color: p.border),
                                ),
                                child: focused == null
                                    ? Center(
                                        child: Text(
                                          'Select a track to preview lyrics.',
                                          style: TextStyle(color: p.textMuted),
                                        ),
                                      )
                                    : focusedText == null
                                        ? Center(
                                            child: Text(
                                              focused.errorMessage ??
                                                  (focused.status ==
                                                          LyricsMatchStatusDto
                                                              .instrumental
                                                      ? 'Marked as instrumental on LRCLIB.'
                                                      : 'No lyrics found on LRCLIB.'),
                                              style: TextStyle(
                                                color: p.textMuted,
                                                fontSize: 12.5,
                                              ),
                                            ),
                                          )
                                        : SingleChildScrollView(
                                            child: SelectableText(
                                              focusedText,
                                              style: TextStyle(
                                                fontSize: 12,
                                                height: 1.45,
                                                color: p.textPrimary,
                                                fontFamily: 'monospace',
                                              ),
                                            ),
                                          ),
                              ),
                            ),
                          ],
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
        FilledButton(
          key: const ValueKey('lyrics-apply-btn'),
          onPressed: _loading || _checkedTrackIds.isEmpty ? null : _submit,
          child: Text('Preview & Apply (${_checkedTrackIds.length})...'),
        ),
      ],
    );
  }
}
