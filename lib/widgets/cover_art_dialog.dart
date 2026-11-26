import 'package:material_ui/material_ui.dart';
import 'package:tagdeck/state/library_controller.dart';
import 'package:tagdeck/state/tagdeck_backend.dart';
import 'package:tagdeck/theme/tagdeck_theme.dart';

class CoverArtDialog extends StatefulWidget {
  const CoverArtDialog({
    super.key,
    required this.controller,
    required this.tracks,
  });

  final LibraryController controller;
  final List<TrackRowDto> tracks;

  @override
  State<CoverArtDialog> createState() => _CoverArtDialogState();
}

class _CoverArtDialogState extends State<CoverArtDialog> {
  late final TextEditingController _artistCtrl;
  late final TextEditingController _albumCtrl;
  late final TextEditingController _releaseIdCtrl;

  CloudProviderDto _provider = CloudProviderDto.musicBrainz;
  late CoverArtModeDto _mode;
  bool _loading = false;
  bool _applying = false;
  String? _error;

  List<CloudReleaseSummaryDto> _releases = const <CloudReleaseSummaryDto>[];
  List<CoverArtCandidateDto> _candidates = const <CoverArtCandidateDto>[];
  String? _selectedUrl;

  @override
  void initState() {
    super.initState();
    final first = widget.tracks.isNotEmpty ? widget.tracks.first : null;
    _artistCtrl = TextEditingController(
      text: first?.albumArtist ?? first?.artist ?? '',
    );
    _albumCtrl = TextEditingController(text: first?.album ?? '');
    _releaseIdCtrl = TextEditingController();
    _mode = widget.controller.defaultCoverArtMode;
  }

  @override
  void dispose() {
    _artistCtrl.dispose();
    _albumCtrl.dispose();
    _releaseIdCtrl.dispose();
    super.dispose();
  }

  Future<void> _searchReleases() async {
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      final items = await widget.controller.cloudSearchReleases(
        provider: _provider,
        artist: _artistCtrl.text,
        album: _albumCtrl.text,
        limit: 8,
      );
      if (!mounted) return;
      setState(() {
        _releases = items;
        if (items.isEmpty) {
          _error = 'No releases found.';
        }
      });
    } catch (e) {
      if (mounted) setState(() => _error = e.toString());
    } finally {
      if (mounted) setState(() => _loading = false);
    }
  }

  Future<void> _loadArtForRelease(String releaseId) async {
    final trimmed = releaseId.trim();
    if (trimmed.isEmpty) return;
    _releaseIdCtrl.text = trimmed;
    setState(() {
      _loading = true;
      _error = null;
      _candidates = const <CoverArtCandidateDto>[];
      _selectedUrl = null;
    });
    try {
      final art = await widget.controller.fetchCoverArtCandidates(
        provider: _provider,
        releaseId: trimmed,
      );
      if (!mounted) return;
      setState(() {
        _candidates = art;
        if (art.isNotEmpty) {
          _selectedUrl = art.first.imageUrl;
        } else {
          _error = 'No cover art available for release $trimmed.';
        }
      });
    } catch (e) {
      if (mounted) setState(() => _error = e.toString());
    } finally {
      if (mounted) setState(() => _loading = false);
    }
  }

  Future<void> _applySelected() async {
    final url = _selectedUrl;
    if (url == null) return;
    setState(() {
      _applying = true;
      _error = null;
    });
    try {
      final ids = widget.tracks.map((t) => t.id).toList();
      final rep = await widget.controller.applyCoverArt(
        trackIds: ids,
        imageUrl: url,
        mode: _mode,
      );
      if (rep != null && mounted) {
        Navigator.of(context).pop(rep);
      } else if (mounted && widget.controller.errorMessage != null) {
        setState(() => _error = widget.controller.errorMessage);
      }
    } finally {
      if (mounted) setState(() => _applying = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final p = TagDeckPalette.of(context);
    final currentArt = widget.controller.selectedTrackCoverArt;

    return AlertDialog(
      backgroundColor: p.bgToolbar,
      title: Row(
        children: [
          Icon(Icons.image_outlined, size: 19, color: p.accent),
          const SizedBox(width: 8),
          Text(
            'Cover Art Fetcher (${widget.tracks.length} track(s))',
            style: const TextStyle(fontSize: 15, fontWeight: FontWeight.w600),
          ),
        ],
      ),
      content: SizedBox(
        width: 840,
        height: 540,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Wrap(
              spacing: 10,
              runSpacing: 8,
              crossAxisAlignment: WrapCrossAlignment.center,
              alignment: WrapAlignment.spaceBetween,
              children: [
                if (currentArt != null)
                  ClipRRect(
                    borderRadius: BorderRadius.circular(4),
                    child: Image.memory(
                      currentArt.bytes,
                      width: 52,
                      height: 52,
                      fit: BoxFit.cover,
                    ),
                  ),
                Wrap(
                  spacing: 6,
                  children: [
                    ChoiceChip(
                      label: const Text('Cover Art Archive'),
                      selected: _provider == CloudProviderDto.musicBrainz,
                      onSelected: (_) => setState(
                        () => _provider = CloudProviderDto.musicBrainz,
                      ),
                    ),
                    ChoiceChip(
                      label: const Text('Discogs'),
                      selected: _provider == CloudProviderDto.discogs,
                      onSelected: (_) =>
                          setState(() => _provider = CloudProviderDto.discogs),
                    ),
                  ],
                ),
                Wrap(
                  spacing: 6,
                  children: [
                    ChoiceChip(
                      label: const Text('Save front.jpg'),
                      selected: _mode == CoverArtModeDto.sidecarFrontFile,
                      onSelected: (_) => setState(
                        () => _mode = CoverArtModeDto.sidecarFrontFile,
                      ),
                    ),
                    ChoiceChip(
                      label: const Text('Embed in Audio'),
                      selected: _mode == CoverArtModeDto.embedInAudio,
                      onSelected: (_) =>
                          setState(() => _mode = CoverArtModeDto.embedInAudio),
                    ),
                  ],
                ),
              ],
            ),
            const SizedBox(height: 10),
            Row(
              children: [
                Expanded(
                  child: TextField(
                    controller: _artistCtrl,
                    decoration: const InputDecoration(
                      labelText: 'Artist',
                      isDense: true,
                    ),
                    onSubmitted: (_) => _searchReleases(),
                  ),
                ),
                const SizedBox(width: 8),
                Expanded(
                  child: TextField(
                    controller: _albumCtrl,
                    decoration: const InputDecoration(
                      labelText: 'Album',
                      isDense: true,
                    ),
                    onSubmitted: (_) => _searchReleases(),
                  ),
                ),
                const SizedBox(width: 8),
                FilledButton.tonal(
                  onPressed: _loading ? null : _searchReleases,
                  child: const Text('Find Releases'),
                ),
                const SizedBox(width: 8),
                SizedBox(
                  width: 190,
                  child: TextField(
                    controller: _releaseIdCtrl,
                    decoration: const InputDecoration(
                      labelText: 'Or Release ID / MBID',
                      isDense: true,
                    ),
                    onSubmitted: _loadArtForRelease,
                  ),
                ),
                const SizedBox(width: 6),
                OutlinedButton(
                  onPressed: _loading
                      ? null
                      : () => _loadArtForRelease(_releaseIdCtrl.text),
                  child: const Text('Load Art'),
                ),
              ],
            ),
            if (_error != null) ...[
              const SizedBox(height: 8),
              Text(
                _error!,
                style: TextStyle(fontSize: 12, color: p.danger),
              ),
            ],
            const SizedBox(height: 10),
            Expanded(
              child: Row(
                children: [
                  SizedBox(
                    width: 280,
                    child: Container(
                      decoration: BoxDecoration(
                        color: p.bgInput,
                        borderRadius: BorderRadius.circular(5),
                        border: Border.all(color: p.border),
                      ),
                      child: _releases.isEmpty
                          ? Center(
                              child: Text(
                                'Search releases to pick one',
                                style: TextStyle(
                                  fontSize: 11.5,
                                  color: p.textFaint,
                                ),
                              ),
                            )
                          : Material(
                              type: MaterialType.transparency,
                              child: ListView.separated(
                                itemCount: _releases.length,
                                separatorBuilder: (_, _) =>
                                    Divider(height: 1, color: p.border),
                                itemBuilder: (_, idx) {
                                  final r = _releases[idx];
                                  return ListTile(
                                    dense: true,
                                    selected: _releaseIdCtrl.text == r.releaseId,
                                    title: Text(
                                      r.title,
                                      maxLines: 1,
                                      overflow: TextOverflow.ellipsis,
                                      style: const TextStyle(fontSize: 12),
                                    ),
                                    subtitle: Text(
                                      '${r.artist}${r.date != null ? ' • ${r.date}' : ''}',
                                      maxLines: 1,
                                      overflow: TextOverflow.ellipsis,
                                      style: const TextStyle(fontSize: 10.5),
                                    ),
                                    onTap: () => _loadArtForRelease(r.releaseId),
                                  );
                                },
                              ),
                            ),
                    ),
                  ),
                  const SizedBox(width: 10),
                  Expanded(
                    child: Container(
                      padding: const EdgeInsets.all(8),
                      decoration: BoxDecoration(
                        color: p.bgInput,
                        borderRadius: BorderRadius.circular(5),
                        border: Border.all(color: p.border),
                      ),
                      child: _loading
                          ? const Center(child: CircularProgressIndicator())
                          : _candidates.isEmpty
                          ? Center(
                              child: Text(
                                'Select a release or enter a Release ID to preview artwork.',
                                style: TextStyle(
                                  fontSize: 12,
                                  color: p.textFaint,
                                ),
                              ),
                            )
                          : GridView.builder(
                              gridDelegate:
                                  const SliverGridDelegateWithFixedCrossAxisCount(
                                    crossAxisCount: 3,
                                    crossAxisSpacing: 8,
                                    mainAxisSpacing: 8,
                                    childAspectRatio: 0.85,
                                  ),
                              itemCount: _candidates.length,
                              itemBuilder: (_, idx) {
                                final cand = _candidates[idx];
                                final selected = _selectedUrl == cand.imageUrl;
                                final previewUrl =
                                    cand.thumbnailUrl ?? cand.imageUrl;
                                return InkWell(
                                  onTap: () => setState(
                                    () => _selectedUrl = cand.imageUrl,
                                  ),
                                  child: Container(
                                    padding: const EdgeInsets.all(6),
                                    decoration: BoxDecoration(
                                      color: p.bgPaneSubHeader,
                                      borderRadius: BorderRadius.circular(6),
                                      border: Border.all(
                                        color: selected
                                            ? p.accent
                                            : p.borderStrong,
                                        width: selected ? 2 : 1,
                                      ),
                                    ),
                                    child: Column(
                                      children: [
                                        Expanded(
                                          child: Image.network(
                                            previewUrl,
                                            fit: BoxFit.contain,
                                            errorBuilder: (_, _, _) => Icon(
                                              Icons.broken_image_outlined,
                                              color: p.textFaint,
                                            ),
                                          ),
                                        ),
                                        const SizedBox(height: 4),
                                        Text(
                                          cand.types.isNotEmpty
                                              ? cand.types.join(', ')
                                              : (cand.isFront
                                                    ? 'Front'
                                                    : 'Image'),
                                          maxLines: 1,
                                          overflow: TextOverflow.ellipsis,
                                          style: const TextStyle(fontSize: 11),
                                        ),
                                      ],
                                    ),
                                  ),
                                );
                              },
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
          onPressed: _applying ? null : () => Navigator.of(context).pop(),
          child: const Text('Cancel'),
        ),
        FilledButton.icon(
          key: const ValueKey('cover-art-apply-btn'),
          onPressed: (_applying || _selectedUrl == null)
              ? null
              : _applySelected,
          icon: _applying
              ? const SizedBox(
                  width: 14,
                  height: 14,
                  child: CircularProgressIndicator(strokeWidth: 2),
                )
              : const Icon(Icons.save_alt, size: 16),
          label: Text(
            _mode == CoverArtModeDto.sidecarFrontFile
                ? 'Save front.jpg'
                : 'Embed in Audio',
          ),
        ),
      ],
    );
  }
}
