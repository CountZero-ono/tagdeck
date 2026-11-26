import 'package:material_ui/material_ui.dart';
import 'package:tagdeck/state/cloud_merge_model.dart';
import 'package:tagdeck/state/library_controller.dart';
import 'package:tagdeck/state/tagdeck_backend.dart';
import 'package:tagdeck/theme/tagdeck_theme.dart';

class CloudTagDialog extends StatefulWidget {
  const CloudTagDialog({
    super.key,
    required this.controller,
    required this.tracks,
  });

  final LibraryController controller;
  final List<TrackRowDto> tracks;

  @override
  State<CloudTagDialog> createState() => _CloudTagDialogState();
}

class _CloudTagDialogState extends State<CloudTagDialog> {
  late final TextEditingController _artistCtrl;
  late final TextEditingController _albumCtrl;
  late final TextEditingController _catnoCtrl;
  late final TextEditingController _queryCtrl;

  CloudProviderDto _provider = CloudProviderDto.musicBrainz;
  FpcalcStatusDto? _fpcalcStatus;
  bool _searching = false;
  bool _fetchingDetail = false;
  String? _error;

  List<CloudReleaseSummaryDto> _results = const <CloudReleaseSummaryDto>[];
  CloudMergeModel? _mergeModel;
  bool _includeProviderIds = true;

  @override
  void initState() {
    super.initState();
    final first = widget.tracks.isNotEmpty ? widget.tracks.first : null;
    _artistCtrl = TextEditingController(
      text: first?.albumArtist ?? first?.artist ?? first?.composer ?? '',
    );
    _albumCtrl = TextEditingController(text: first?.album ?? '');
    _catnoCtrl = TextEditingController(text: first?.catalogNumber ?? '');
    _queryCtrl = TextEditingController();
    _loadFpcalcStatus();
  }

  @override
  void dispose() {
    _artistCtrl.dispose();
    _albumCtrl.dispose();
    _catnoCtrl.dispose();
    _queryCtrl.dispose();
    super.dispose();
  }

  Future<void> _loadFpcalcStatus() async {
    try {
      final st = await widget.controller.detectFpcalc();
      if (mounted) {
        setState(() => _fpcalcStatus = st);
      }
    } catch (_) {}
  }

  Future<void> _runSearch() async {
    setState(() {
      _searching = true;
      _error = null;
    });
    try {
      final items = await widget.controller.cloudSearchReleases(
        provider: _provider,
        artist: _artistCtrl.text,
        album: _albumCtrl.text,
        catalogNumber: _catnoCtrl.text,
        query: _queryCtrl.text,
      );
      if (!mounted) return;
      setState(() {
        _results = items;
        if (items.isEmpty) {
          _error = 'No matching releases found.';
        }
      });
    } catch (e) {
      if (mounted) {
        setState(() => _error = e.toString());
      }
    } finally {
      if (mounted) {
        setState(() => _searching = false);
      }
    }
  }

  Future<void> _runAcoustId() async {
    if (widget.tracks.isEmpty) return;
    setState(() {
      _searching = true;
      _error = null;
    });
    try {
      final items = await widget.controller.cloudIdentifyTrackAcoustid(
        widget.tracks.first.id,
      );
      if (!mounted) return;
      setState(() {
        _results = items;
        if (items.isEmpty) {
          _error = 'No AcoustID matches found for this audio fingerprint.';
        }
      });
    } catch (e) {
      if (mounted) {
        setState(() => _error = e.toString());
      }
    } finally {
      if (mounted) {
        setState(() => _searching = false);
      }
    }
  }

  Future<void> _selectRelease(CloudReleaseSummaryDto summary) async {
    setState(() {
      _fetchingDetail = true;
      _error = null;
    });
    try {
      final detail = await widget.controller.cloudFetchRelease(
        provider: summary.provider,
        releaseId: summary.releaseId,
      );
      if (!mounted) return;
      setState(() {
        _mergeModel = CloudMergeModel(
          localTracks: widget.tracks,
          release: detail,
        );
      });
    } catch (e) {
      if (mounted) {
        setState(() => _error = e.toString());
      }
    } finally {
      if (mounted) {
        setState(() => _fetchingDetail = false);
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final p = TagDeckPalette.of(context);
    final inMerge = _mergeModel != null;

    return AlertDialog(
      backgroundColor: p.bgToolbar,
      titlePadding: const EdgeInsets.fromLTRB(18, 14, 14, 8),
      contentPadding: const EdgeInsets.fromLTRB(18, 6, 18, 12),
      title: Row(
        children: [
          Icon(
            Icons.cloud_sync_outlined,
            size: 19,
            color: p.accent,
          ),
          const SizedBox(width: 8),
          Expanded(
            child: Text(
              inMerge
                  ? 'Smart Diff & Merge • ${_mergeModel!.release.title}'
                  : 'Cloud Tagging (${widget.tracks.length} track(s))',
              style: const TextStyle(fontSize: 15, fontWeight: FontWeight.w600),
              overflow: TextOverflow.ellipsis,
            ),
          ),
          if (inMerge)
            TextButton.icon(
              onPressed: () => setState(() => _mergeModel = null),
              icon: const Icon(Icons.arrow_back, size: 15),
              label: const Text('Back to Search'),
            ),
        ],
      ),
      content: SizedBox(
        width: 960,
        height: 580,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            if (_error != null)
              Container(
                margin: const EdgeInsets.only(bottom: 8),
                padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 7),
                decoration: BoxDecoration(
                  color: p.dangerBg,
                  borderRadius: BorderRadius.circular(5),
                  border: Border.all(color: p.danger),
                ),
                child: Text(
                  _error!,
                  style: TextStyle(fontSize: 12, color: p.danger),
                ),
              ),
            Expanded(
              child: _fetchingDetail
                  ? const Center(child: CircularProgressIndicator())
                  : (inMerge
                        ? _buildMergeStage(p, _mergeModel!)
                        : _buildSearchStage(p)),
            ),
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Cancel'),
        ),
        if (inMerge)
          FilledButton.icon(
            key: const ValueKey('cloud-preview-merge-btn'),
            onPressed:
                (_mergeModel!.rows.every((r) => !r.included) ||
                    (_mergeModel!.selectedPatchCount == 0 &&
                        !_includeProviderIds))
                ? null
                : () {
                    final patches = _mergeModel!.buildPerTrackPatches(
                      includeProviderIds: _includeProviderIds,
                    );
                    Navigator.of(context).pop(patches);
                  },
            icon: const Icon(Icons.preview_outlined, size: 16),
            label: Text(
              'Preview Merge (${_mergeModel!.selectedPatchCount} track(s))',
            ),
          ),
      ],
    );
  }

  Widget _buildSearchStage(TagDeckPalette p) {
    final fpReady = _fpcalcStatus?.available == true;
    final hasKey =
        widget.controller.acoustidApiKey?.trim().isNotEmpty == true;
    final acoustReady = fpReady && hasKey;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          spacing: 8,
          runSpacing: 8,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            SegmentedButton<CloudProviderDto>(
              segments: const <ButtonSegment<CloudProviderDto>>[
                ButtonSegment(
                  value: CloudProviderDto.musicBrainz,
                  label: Text('MusicBrainz'),
                ),
                ButtonSegment(
                  value: CloudProviderDto.discogs,
                  label: Text('Discogs'),
                ),
                ButtonSegment(
                  value: CloudProviderDto.acoustId,
                  label: Text('AcoustID'),
                ),
              ],
              selected: <CloudProviderDto>{_provider},
              onSelectionChanged: (sel) {
                setState(() {
                  _provider = sel.first;
                  _error = null;
                });
              },
            ),
            if (_fpcalcStatus != null)
              Container(
                padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
                decoration: BoxDecoration(
                  color: fpReady ? p.bgChip : p.amberBg,
                  borderRadius: BorderRadius.circular(5),
                  border: Border.all(
                    color: fpReady ? p.borderStrong : p.amberBorder,
                  ),
                ),
                child: Text(
                  fpReady
                      ? 'fpcalc ready'
                      : 'fpcalc unavailable (optional)',
                  style: TextStyle(
                    fontSize: 11,
                    color: fpReady ? p.textMuted : p.amber,
                  ),
                ),
              ),
          ],
        ),
        const SizedBox(height: 10),
        if (_provider == CloudProviderDto.acoustId) ...[
          Container(
            padding: const EdgeInsets.all(12),
            decoration: BoxDecoration(
              color: p.bgInput,
              borderRadius: BorderRadius.circular(6),
              border: Border.all(color: p.borderStrong),
            ),
            child: Row(
              children: [
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        'Fingerprint "${widget.tracks.first.title ?? widget.tracks.first.relPath}"',
                        style: const TextStyle(
                          fontSize: 12.5,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                      const SizedBox(height: 4),
                      Text(
                        !fpReady
                            ? (_fpcalcStatus?.message ??
                                  'Chromaprint fpcalc not found.')
                            : (!hasKey
                                  ? 'Configure your AcoustID Client API Key in Cloud & LMS Settings.'
                                  : 'Runs local fpcalc and looks up matching MusicBrainz releases.'),
                        style: TextStyle(fontSize: 11.5, color: p.textMuted),
                      ),
                    ],
                  ),
                ),
                const SizedBox(width: 12),
                FilledButton.icon(
                  key: const ValueKey('cloud-acoustid-identify-btn'),
                  onPressed: _searching || !acoustReady ? null : _runAcoustId,
                  icon: const Icon(Icons.fingerprint, size: 16),
                  label: const Text('Identify Audio'),
                ),
              ],
            ),
          ),
        ] else ...[
          Row(
            children: [
              Expanded(
                flex: 3,
                child: TextField(
                  controller: _artistCtrl,
                  decoration: const InputDecoration(
                    labelText: 'Artist',
                    isDense: true,
                  ),
                  onSubmitted: (_) => _runSearch(),
                ),
              ),
              const SizedBox(width: 8),
              Expanded(
                flex: 3,
                child: TextField(
                  controller: _albumCtrl,
                  decoration: const InputDecoration(
                    labelText: 'Album / Release',
                    isDense: true,
                  ),
                  onSubmitted: (_) => _runSearch(),
                ),
              ),
              const SizedBox(width: 8),
              Expanded(
                flex: 2,
                child: TextField(
                  controller: _catnoCtrl,
                  decoration: const InputDecoration(
                    labelText: 'Catalog #',
                    isDense: true,
                  ),
                  onSubmitted: (_) => _runSearch(),
                ),
              ),
              const SizedBox(width: 8),
              Expanded(
                flex: 2,
                child: TextField(
                  controller: _queryCtrl,
                  decoration: const InputDecoration(
                    labelText: 'Freeform Query',
                    isDense: true,
                  ),
                  onSubmitted: (_) => _runSearch(),
                ),
              ),
              const SizedBox(width: 8),
              FilledButton.icon(
                key: const ValueKey('cloud-search-btn'),
                onPressed: _searching ? null : _runSearch,
                icon: _searching
                    ? const SizedBox(
                        width: 14,
                        height: 14,
                        child: CircularProgressIndicator(strokeWidth: 2),
                      )
                    : const Icon(Icons.search, size: 16),
                label: const Text('Search'),
              ),
            ],
          ),
        ],
        const SizedBox(height: 10),
        Expanded(
          child: Container(
            decoration: BoxDecoration(
              color: p.bgInput,
              borderRadius: BorderRadius.circular(6),
              border: Border.all(color: p.border),
            ),
            child: _results.isEmpty
                ? Center(
                    child: Text(
                      _searching
                          ? 'Querying ${_provider.name}...'
                          : 'Search MusicBrainz or Discogs, or identify via AcoustID.',
                      style: TextStyle(fontSize: 12, color: p.textFaint),
                    ),
                  )
                : Material(
                    type: MaterialType.transparency,
                    child: ListView.separated(
                      itemCount: _results.length,
                      separatorBuilder: (_, _) =>
                          Divider(height: 1, color: p.border),
                      itemBuilder: (ctx, idx) {
                        final r = _results[idx];
                        final metaBits = <String>[
                          if (r.date != null) r.date!,
                          if (r.country != null) r.country!,
                          if (r.label != null) r.label!,
                          if (r.catalogNumber != null) r.catalogNumber!,
                          '${r.discCount} disc(s)',
                          if (r.trackCount > 0) '${r.trackCount} track(s)',
                        ];
                        return ListTile(
                          dense: true,
                          onTap: () => _selectRelease(r),
                          leading: Chip(
                            label: Text(
                              '${r.score}%',
                              style: const TextStyle(fontSize: 11),
                            ),
                            visualDensity: VisualDensity.compact,
                          ),
                          title: Text(
                            '${r.title} — ${r.artist}',
                            style: const TextStyle(
                              fontSize: 12.5,
                              fontWeight: FontWeight.w600,
                            ),
                          ),
                          subtitle: Text(
                            metaBits.join(' • '),
                            style: TextStyle(fontSize: 11, color: p.textMuted),
                          ),
                          trailing: const Icon(Icons.chevron_right, size: 18),
                        );
                      },
                    ),
                  ),
          ),
        ),
      ],
    );
  }

  Widget _buildMergeStage(TagDeckPalette p, CloudMergeModel model) {
    const visibleFields = <CloudMergeField>[
      CloudMergeField.title,
      CloudMergeField.artist,
      CloudMergeField.album,
      CloudMergeField.albumArtist,
      CloudMergeField.trackNumber,
      CloudMergeField.discNumber,
      CloudMergeField.discSubtitle,
      CloudMergeField.date,
      CloudMergeField.label,
      CloudMergeField.catalogNumber,
      CloudMergeField.composer,
      CloudMergeField.conductor,
      CloudMergeField.orchestra,
      CloudMergeField.performer,
      CloudMergeField.work,
    ];

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          spacing: 8,
          runSpacing: 6,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            OutlinedButton(
              onPressed: () => setState(
                () => model.applyPreset(CloudMergePreset.standardProtectClassical),
              ),
              child: const Text('Protect Classical'),
            ),
            OutlinedButton(
              onPressed: () => setState(
                () => model.applyPreset(CloudMergePreset.fillMissingOnly),
              ),
              child: const Text('Fill Missing Only'),
            ),
            OutlinedButton(
              onPressed: () =>
                  setState(() => model.applyPreset(CloudMergePreset.selectAll)),
              child: const Text('Select All'),
            ),
            OutlinedButton(
              onPressed: () =>
                  setState(() => model.applyPreset(CloudMergePreset.clearAll)),
              child: const Text('Clear All'),
            ),
            const SizedBox(width: 8),
            FilterChip(
              label: const Text('Write Provider MBID/Release IDs'),
              selected: _includeProviderIds,
              onSelected: (v) => setState(() => _includeProviderIds = v),
            ),
          ],
        ),
        const SizedBox(height: 6),
        Text(
          'Classical fields (Composer, Conductor, Orchestra, Performer, Work) default to Fill-Empty-Only so local curated tags are never blindly overwritten.',
          style: TextStyle(fontSize: 11, color: p.textMuted),
        ),
        const SizedBox(height: 8),
        Expanded(
          child: Container(
            decoration: BoxDecoration(
              color: p.bgInput,
              borderRadius: BorderRadius.circular(6),
              border: Border.all(color: p.border),
            ),
            child: SingleChildScrollView(
              scrollDirection: Axis.horizontal,
              child: SizedBox(
                width: 1960,
                child: Column(
                  children: [
                    Container(
                      height: 34,
                      color: p.bgPaneSubHeader,
                      padding: const EdgeInsets.symmetric(horizontal: 8),
                      child: Row(
                        children: [
                          const SizedBox(
                            width: 240,
                            child: Text(
                              'Local Track & Cloud Alignment',
                              style: TextStyle(
                                fontSize: 11.5,
                                fontWeight: FontWeight.w600,
                              ),
                            ),
                          ),
                          for (final field in visibleFields)
                            SizedBox(
                              width: 112,
                              child: Row(
                                children: [
                                  Checkbox(
                                    value: model.isColumnChecked(field),
                                    onChanged: (v) => setState(
                                      () => model.toggleColumn(field, v ?? false),
                                    ),
                                    visualDensity: VisualDensity.compact,
                                  ),
                                  Expanded(
                                    child: Text(
                                      field.displayLabel,
                                      overflow: TextOverflow.ellipsis,
                                      style: const TextStyle(
                                        fontSize: 11,
                                        fontWeight: FontWeight.w600,
                                      ),
                                    ),
                                  ),
                                ],
                              ),
                            ),
                        ],
                      ),
                    ),
                    Divider(height: 1, color: p.border),
                    Expanded(
                      child: ListView.separated(
                        itemCount: model.rows.length,
                        separatorBuilder: (_, _) =>
                            Divider(height: 1, color: p.border),
                        itemBuilder: (ctx, rowIdx) {
                          final row = model.rows[rowIdx];
                          final ct = model.cloudTrackForRow(rowIdx);
                          return Padding(
                            padding: const EdgeInsets.symmetric(
                              horizontal: 8,
                              vertical: 4,
                            ),
                            child: Row(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                SizedBox(
                                  width: 240,
                                  child: Column(
                                    crossAxisAlignment:
                                        CrossAxisAlignment.start,
                                    children: [
                                      Row(
                                        children: [
                                          Checkbox(
                                            value: row.included,
                                            onChanged: (v) => setState(
                                              () => model.setTrackIncluded(
                                                rowIdx,
                                                v ?? false,
                                              ),
                                            ),
                                            visualDensity:
                                                VisualDensity.compact,
                                          ),
                                          Expanded(
                                            child: Text(
                                              row.localTrack.title ??
                                                  row.localTrack.relPath,
                                              maxLines: 1,
                                              overflow: TextOverflow.ellipsis,
                                              style: const TextStyle(
                                                fontSize: 11.5,
                                                fontWeight: FontWeight.w600,
                                              ),
                                            ),
                                          ),
                                        ],
                                      ),
                                      DropdownButton<int?>(
                                        isExpanded: true,
                                        isDense: true,
                                        value: row.matchedCloudIndex,
                                        items: [
                                          const DropdownMenuItem<int?>(
                                            value: null,
                                            child: Text(
                                              '— Unmatched —',
                                              style: TextStyle(fontSize: 11),
                                            ),
                                          ),
                                          for (
                                            var c = 0;
                                            c < model.release.tracks.length;
                                            c++
                                          )
                                            DropdownMenuItem<int?>(
                                              value: c,
                                              child: Text(
                                                '${model.release.tracks[c].discNumber}-${model.release.tracks[c].trackNumber.toString().padLeft(2, '0')} ${model.release.tracks[c].title}',
                                                overflow: TextOverflow.ellipsis,
                                                style: const TextStyle(
                                                  fontSize: 11,
                                                ),
                                              ),
                                            ),
                                        ],
                                        onChanged: (val) => setState(
                                          () => model.setTrackMatch(rowIdx, val),
                                        ),
                                      ),
                                    ],
                                  ),
                                ),
                                for (final field in visibleFields)
                                  SizedBox(
                                    width: 112,
                                    child: _buildMergeCell(
                                      p,
                                      model,
                                      rowIdx,
                                      ct,
                                      field,
                                    ),
                                  ),
                              ],
                            ),
                          );
                        },
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ),
        ),
      ],
    );
  }

  Widget _buildMergeCell(
    TagDeckPalette p,
    CloudMergeModel model,
    int rowIdx,
    CloudTrackCandidateDto? ct,
    CloudMergeField field,
  ) {
    final row = model.rows[rowIdx];
    final loc = model.localValue(row.localTrack, field);
    final inc = model.incomingValue(ct, field);
    final hasInc = model.hasValue(inc);
    final diff = model.isDiff(rowIdx, field);
    final protectedKept = model.isProtectedLocalKept(rowIdx, field);
    final checked = row.checkedFields.contains(field);

    return Row(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Checkbox(
          value: checked,
          onChanged: row.included && hasInc
              ? (v) => setState(
                  () => model.toggleCell(rowIdx, field, v ?? false),
                )
              : null,
          visualDensity: VisualDensity.compact,
        ),
        Expanded(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(
                inc ?? '—',
                maxLines: 2,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(
                  fontSize: 11,
                  fontWeight: diff ? FontWeight.w600 : FontWeight.w400,
                  color: hasInc
                      ? (diff ? p.accentText : p.textPrimary)
                      : p.textFaint,
                ),
              ),
              if (loc != null && loc.isNotEmpty && diff)
                Text(
                  protectedKept ? 'Protected: $loc' : 'Was: $loc',
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: 10,
                    color: protectedKept ? p.amber : p.textMuted,
                  ),
                ),
            ],
          ),
        ),
      ],
    );
  }
}
