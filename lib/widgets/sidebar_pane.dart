import 'package:desktop_drop/desktop_drop.dart' as dd;
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tagdeck/state/library_controller.dart';
import 'package:tagdeck/state/tagdeck_backend.dart';
import 'package:tagdeck/theme/tagdeck_theme.dart';
import 'package:tagdeck/utils/formatters.dart';

class SidebarPane extends StatefulWidget {
  const SidebarPane({
    super.key,
    required this.controller,
    required this.onOpenFolder,
    required this.onPathsDropped,
    required this.onImportToStaging,
    required this.onRescan,
    this.onExportPlaylist,
    this.onExportPlaylistVolumio,
  });

  final LibraryController controller;
  final VoidCallback onOpenFolder;
  final ValueChanged<List<String>> onPathsDropped;
  final VoidCallback onImportToStaging;
  final VoidCallback onRescan;
  final ValueChanged<PlaylistDto>? onExportPlaylist;
  final ValueChanged<PlaylistDto>? onExportPlaylistVolumio;

  @override
  State<SidebarPane> createState() => _SidebarPaneState();
}

class _SidebarPaneState extends State<SidebarPane> {
  bool _dropHovering = false;
  bool _alertsExpanded = true;

  Future<void> _promptCreatePlaylist() async {
    final textController = TextEditingController();
    final name = await showDialog<String>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: const Text('New Playlist'),
        content: TextField(
          controller: textController,
          autofocus: true,
          decoration: const InputDecoration(
            labelText: 'Playlist name',
            isDense: true,
          ),
          onSubmitted: (val) => Navigator.of(ctx).pop(val),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(ctx).pop(),
            child: const Text('Cancel'),
          ),
          FilledButton(
            onPressed: () => Navigator.of(ctx).pop(textController.text),
            child: const Text('Create'),
          ),
        ],
      ),
    );
    textController.dispose();
    if (name != null && name.trim().isNotEmpty) {
      await widget.controller.createNewPlaylist(name.trim());
    }
  }

  String _formatBytes(BigInt bytes) {
    final b = bytes.toDouble();
    if (b >= 1024 * 1024 * 1024) {
      return '${(b / (1024 * 1024 * 1024)).toStringAsFixed(2)} GB';
    }
    if (b >= 1024 * 1024) {
      return '${(b / (1024 * 1024)).toStringAsFixed(1)} MB';
    }
    if (b >= 1024) {
      return '${(b / 1024).toStringAsFixed(0)} KB';
    }
    return '$bytes B';
  }

  @override
  Widget build(BuildContext context) {
    final p = TagDeckPalette.of(context);
    final c = widget.controller;
    final status = c.status;

    return SizedBox(
      width: c.sidebarWidth,
      child: Container(
        color: p.bgSidebar,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Padding(
              padding: const EdgeInsets.fromLTRB(10, 10, 10, 6),
              child: Row(
                children: [
                  Expanded(
                    child: Tooltip(
                      message: 'Open a local music library folder',
                      child: OutlinedButton.icon(
                        onPressed: widget.onOpenFolder,
                        style: OutlinedButton.styleFrom(
                          padding: const EdgeInsets.symmetric(horizontal: 8),
                          minimumSize: const Size(0, 30),
                          side: BorderSide(color: p.borderStrong),
                          textStyle: const TextStyle(fontSize: 12),
                        ),
                        icon: const Icon(Icons.folder_open, size: 15),
                        label: const Text(
                          'Open',
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                        ),
                      ),
                    ),
                  ),
                  const SizedBox(width: 6),
                  IconButton(
                    tooltip: 'Rescan Library (Ctrl+R)',
                    onPressed:
                        status == null || c.isScanning ? null : widget.onRescan,
                    icon: c.isScanning
                        ? const SizedBox(
                            width: 14,
                            height: 14,
                            child: CircularProgressIndicator(strokeWidth: 2),
                          )
                        : const Icon(Icons.refresh, size: 17),
                    constraints:
                        const BoxConstraints(minWidth: 30, minHeight: 30),
                    padding: EdgeInsets.zero,
                  ),
                ],
              ),
            ),
            const _SectionHeader(label: 'LIBRARY'),
            _SidebarItem(
              icon: Icons.library_music_outlined,
              label: 'All Tracks',
              count: status?.totalTracks.toInt(),
              selected: c.viewSource == LibraryViewSource.allTracks,
              onTap: () => c.setViewSource(LibraryViewSource.allTracks),
            ),
            _SidebarItem(
              icon: Icons.drive_folder_upload_outlined,
              label: 'Staging Quarantine',
              count: status?.stagingTracks.toInt(),
              selected: c.viewSource == LibraryViewSource.staging,
              onTap: () => c.setViewSource(LibraryViewSource.staging),
            ),
            if ((status?.duplicatesQuarantineTracks.toInt() ?? 0) > 0 ||
                c.viewSource == LibraryViewSource.duplicatesQuarantine)
              _SidebarItem(
                icon: Icons.delete_sweep_outlined,
                label: 'Duplicates Quarantine',
                count: status?.duplicatesQuarantineTracks.toInt(),
                selected:
                    c.viewSource == LibraryViewSource.duplicatesQuarantine,
                onTap: () =>
                    c.setViewSource(LibraryViewSource.duplicatesQuarantine),
              ),
            if (c.hygieneSummary != null)
              _buildAlertsSection(p, c, c.hygieneSummary!),
            const SizedBox(height: 8),
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 10),
              child: Row(
                children: [
                  Text(
                    'PLAYLISTS',
                    style: TextStyle(
                      fontSize: 10.5,
                      fontWeight: FontWeight.w700,
                      letterSpacing: 0.8,
                      color: p.textMuted,
                    ),
                  ),
                  const Spacer(),
                  if (c.playlists.length > 1)
                    Tooltip(
                      message:
                          'Select all playlists (or Ctrl/Shift+click to multi-select)',
                      child: InkWell(
                        key: const ValueKey('select-all-playlists-btn'),
                        onTap: c.selectAllPlaylists,
                        borderRadius: BorderRadius.circular(4),
                        child: Padding(
                          padding: const EdgeInsets.symmetric(
                            horizontal: 5,
                            vertical: 2,
                          ),
                          child: Text(
                            'All',
                            style: TextStyle(
                              fontSize: 10.5,
                              fontWeight: FontWeight.w600,
                              color: (c.viewSource ==
                                          LibraryViewSource.playlist &&
                                      c.activePlaylistIds.length ==
                                          c.playlists.length)
                                  ? p.accent
                                  : p.textMuted,
                            ),
                          ),
                        ),
                      ),
                    ),
                  IconButton(
                    key: const ValueKey('import-staging-btn'),
                    tooltip: 'Import Folder to Staging',
                    onPressed: status == null ? null : widget.onImportToStaging,
                    icon: const Icon(
                      Icons.drive_folder_upload_outlined,
                      size: 15,
                    ),
                    constraints:
                        const BoxConstraints(minWidth: 22, minHeight: 22),
                    padding: EdgeInsets.zero,
                  ),
                  IconButton(
                    tooltip: 'New Playlist',
                    onPressed: status == null ? null : _promptCreatePlaylist,
                    icon: const Icon(Icons.add, size: 15),
                    constraints:
                        const BoxConstraints(minWidth: 22, minHeight: 22),
                    padding: EdgeInsets.zero,
                  ),
                ],
              ),
            ),
            Expanded(
              child: dd.DropTarget(
                onDragEntered: (_) => setState(() => _dropHovering = true),
                onDragExited: (_) => setState(() => _dropHovering = false),
                onDragDone: (details) {
                  setState(() => _dropHovering = false);
                  final paths = details.files
                      .map((f) => f.path)
                      .where((p) => p.isNotEmpty)
                      .toList();
                  if (paths.isNotEmpty) {
                    widget.onPathsDropped(paths);
                  }
                },
                child: Container(
                  margin: const EdgeInsets.fromLTRB(8, 4, 8, 8),
                  decoration: BoxDecoration(
                    color: _dropHovering
                        ? p.accent.withValues(alpha: 0.12)
                        : p.bgInput,
                    borderRadius: BorderRadius.circular(6),
                    border: Border.all(
                      color: _dropHovering ? p.accent : p.border,
                    ),
                  ),
                  child: c.playlists.isEmpty
                      ? Center(
                          child: Padding(
                            padding: const EdgeInsets.all(12),
                            child: Text(
                              _dropHovering
                                  ? (c.hasOpenLibrary
                                        ? 'Drop folder/files to import into Staging'
                                        : 'Drop folder to open library')
                                  : (c.hasOpenLibrary
                                        ? 'Drop folder here to import to Staging\nor click + to create a playlist'
                                        : 'Drop a folder here\nor click + to create a playlist'),
                              textAlign: TextAlign.center,
                              style: TextStyle(
                                fontSize: 11.5,
                                color: p.textFaint,
                                height: 1.35,
                              ),
                            ),
                          ),
                        )
                      : ListView.builder(
                          itemCount: c.playlists.length,
                          itemExtent: 28,
                          itemBuilder: (context, index) {
                            final pl = c.playlists[index];
                            final selected =
                                c.viewSource == LibraryViewSource.playlist &&
                                    c.activePlaylistIds.contains(pl.id);
                            return _PlaylistRow(
                              playlist: pl,
                              selected: selected,
                              onTap: () {
                                final kb = HardwareKeyboard.instance;
                                c.selectPlaylist(
                                  pl.id,
                                  additive:
                                      kb.isControlPressed || kb.isMetaPressed,
                                  range: kb.isShiftPressed,
                                );
                              },
                              onExport: widget.onExportPlaylist == null
                                  ? null
                                  : () => widget.onExportPlaylist!(pl),
                              onExportVolumio:
                                  widget.onExportPlaylistVolumio == null
                                      ? null
                                      : () =>
                                          widget.onExportPlaylistVolumio!(pl),
                              onDelete: () => c.deletePlaylistById(pl.id),
                            );
                          },
                        ),
                ),
              ),
            ),
            Divider(height: 1, color: p.border),
            _buildSelectionSummaryCard(p, c),
          ],
        ),
      ),
    );
  }

  Widget _buildAlertsSection(
    TagDeckPalette p,
    LibraryController c,
    HygieneSummaryDto summary,
  ) {
    final entries = <_AlertEntry>[
      _AlertEntry(
        kind: HygieneIssueKindDto.leadingTrailingWhitespace,
        count: summary.leadingTrailingWhitespace.toInt(),
        severityAmber: true,
      ),
      _AlertEntry(
        kind: HygieneIssueKindDto.doubleSpaces,
        count: summary.doubleSpaces.toInt(),
        severityAmber: true,
      ),
      _AlertEntry(
        kind: HygieneIssueKindDto.duplicateArtistVariants,
        count: summary.duplicateArtistVariants.toInt(),
        severityAmber: true,
      ),
      _AlertEntry(
        kind: HygieneIssueKindDto.sameAlbumDuplicates,
        count: summary.sameAlbumDuplicates.toInt(),
        severityAmber: true,
      ),
      _AlertEntry(
        kind: HygieneIssueKindDto.crossAlbumDuplicates,
        count: summary.crossAlbumDuplicates.toInt(),
        severityAmber: false,
      ),
      _AlertEntry(
        kind: HygieneIssueKindDto.missingTitle,
        count: summary.missingTitle.toInt(),
        severityAmber: false,
      ),
      _AlertEntry(
        kind: HygieneIssueKindDto.missingArtist,
        count: summary.missingArtist.toInt(),
        severityAmber: false,
      ),
      _AlertEntry(
        kind: HygieneIssueKindDto.missingGenre,
        count: summary.missingGenre.toInt(),
        severityAmber: false,
      ),
      _AlertEntry(
        kind: HygieneIssueKindDto.missingTrackNumber,
        count: summary.missingTrackNumber.toInt(),
        severityAmber: false,
      ),
      _AlertEntry(
        kind: HygieneIssueKindDto.missingYear,
        count: summary.missingYear.toInt(),
        severityAmber: false,
      ),
    ].where((e) => e.count > 0).toList();

    final hasAmber = entries.any((e) => e.severityAmber);

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const SizedBox(height: 6),
        InkWell(
          onTap: () => setState(() => _alertsExpanded = !_alertsExpanded),
          child: Padding(
            padding: const EdgeInsets.fromLTRB(10, 4, 8, 3),
            child: Row(
              children: [
                Text(
                  'ALERTS',
                  style: TextStyle(
                    fontSize: 10.5,
                    fontWeight: FontWeight.w700,
                    letterSpacing: 0.8,
                    color: hasAmber ? p.amber : p.textMuted,
                  ),
                ),
                const SizedBox(width: 6),
                if (entries.isNotEmpty)
                  Container(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 5,
                      vertical: 1,
                    ),
                    decoration: BoxDecoration(
                      color: hasAmber
                          ? p.amberBorder.withValues(alpha: 0.2)
                          : p.bgChip,
                      borderRadius: BorderRadius.circular(8),
                    ),
                    child: Text(
                      '${entries.length}',
                      style: TextStyle(
                        fontSize: 10,
                        fontWeight: FontWeight.w600,
                        color: hasAmber ? p.amber : p.textMuted,
                      ),
                    ),
                  ),
                const Spacer(),
                Icon(
                  _alertsExpanded ? Icons.expand_less : Icons.expand_more,
                  size: 14,
                  color: p.textMuted,
                ),
              ],
            ),
          ),
        ),
        if (_alertsExpanded)
          entries.isEmpty
              ? Padding(
                  padding: const EdgeInsets.fromLTRB(10, 2, 10, 4),
                  child: Text(
                    'All clean',
                    style: TextStyle(fontSize: 11, color: p.success),
                  ),
                )
              : ConstrainedBox(
                  constraints: const BoxConstraints(maxHeight: 196),
                  child: SingleChildScrollView(
                    child: Column(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        for (final entry in entries)
                          _AlertRow(
                            label: hygieneIssueLabel(entry.kind),
                            count: entry.count,
                            severityAmber: entry.severityAmber,
                            selected: c.viewSource == LibraryViewSource.hygiene &&
                                c.activeHygieneIssue == entry.kind,
                            onTap: () => c.setViewSource(
                              LibraryViewSource.hygiene,
                              hygieneIssue: entry.kind,
                            ),
                          ),
                      ],
                    ),
                  ),
                ),
      ],
    );
  }

  Widget _buildSelectionSummaryCard(TagDeckPalette p, LibraryController c) {
    final selected = c.selectedTracks;
    final primary = c.primarySelectedTrack;
    return Container(
      padding: const EdgeInsets.all(10),
      color: p.bgSidebarFooter,
      child: primary == null
          ? Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  'SELECTION SPECS',
                  style: TextStyle(
                    fontSize: 10.5,
                    fontWeight: FontWeight.w700,
                    letterSpacing: 0.8,
                    color: p.textMuted,
                  ),
                ),
                const SizedBox(height: 6),
                Text(
                  'Select a track to view codec, sample rate, and artwork info.',
                  style: TextStyle(fontSize: 11.5, color: p.textFaint),
                ),
              ],
            )
          : Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  children: [
                    Container(
                      width: 38,
                      height: 38,
                      decoration: BoxDecoration(
                        color: p.bgPaneSubHeader,
                        borderRadius: BorderRadius.circular(5),
                        border: Border.all(color: p.borderStrong),
                      ),
                      child: c.selectedTrackCoverArt != null
                          ? ClipRRect(
                              borderRadius: BorderRadius.circular(4),
                              child: Image.memory(
                                c.selectedTrackCoverArt!.bytes,
                                width: 38,
                                height: 38,
                                fit: BoxFit.cover,
                                errorBuilder: (_, _, _) => Icon(
                                  Icons.album,
                                  size: 20,
                                  color: p.accent,
                                ),
                              ),
                            )
                          : Icon(
                              primary.hasArtwork
                                  ? Icons.album
                                  : Icons.music_note_outlined,
                              size: 20,
                              color: primary.hasArtwork
                                  ? p.accent
                                  : p.textMuted,
                            ),
                    ),
                    const SizedBox(width: 8),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(
                            selected.length == 1
                                ? (primary.title ?? 'Untitled')
                                : '${selected.length} Tracks Selected',
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: TextStyle(
                              fontSize: 12,
                              fontWeight: FontWeight.w600,
                              color: p.textPrimary,
                            ),
                          ),
                          const SizedBox(height: 2),
                          Text(
                            _formatSpecsLine(primary),
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: TextStyle(
                              fontSize: 11,
                              color: p.accentText,
                              fontFeatures: const [
                                FontFeature.tabularFigures(),
                              ],
                            ),
                          ),
                        ],
                      ),
                    ),
                  ],
                ),
                const SizedBox(height: 6),
                Text(
                  '${_formatBytes(primary.fileSize)} • ${primary.hasArtwork ? "${primary.artworkCount} artwork" : "no embedded art"}',
                  style: TextStyle(fontSize: 11, color: p.textMuted),
                ),
                const SizedBox(height: 2),
                Text(
                  primary.relPath,
                  maxLines: 2,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontFamily: 'monospace',
                    fontSize: 10.5,
                    color: p.textFaint,
                  ),
                ),
              ],
            ),
    );
  }

  String _formatSpecsLine(TrackRowDto t) {
    final parts = <String>[t.format];
    if (t.sampleRateHz != null) {
      final khz = (t.sampleRateHz! / 1000).toStringAsFixed(
        t.sampleRateHz! % 1000 == 0 ? 0 : 1,
      );
      if (t.bitDepth != null) {
        parts.add('${t.bitDepth}/${khz}kHz');
      } else {
        parts.add('${khz}kHz');
      }
    } else if (t.bitrateKbps != null) {
      parts.add('${t.bitrateKbps} kbps');
    }
    return parts.join(' • ');
  }
}

class _SectionHeader extends StatelessWidget {
  const _SectionHeader({required this.label});

  final String label;

  @override
  Widget build(BuildContext context) {
    final p = TagDeckPalette.of(context);
    return Padding(
      padding: const EdgeInsets.fromLTRB(10, 6, 10, 3),
      child: Text(
        label,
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

class _SidebarItem extends StatelessWidget {
  const _SidebarItem({
    required this.icon,
    required this.label,
    this.count,
    required this.selected,
    required this.onTap,
  });

  final IconData icon;
  final String label;
  final int? count;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final p = TagDeckPalette.of(context);
    return InkWell(
      onTap: onTap,
      child: Container(
        height: 28,
        padding: const EdgeInsets.symmetric(horizontal: 10),
        color: selected ? p.bgSelectedSubtle : Colors.transparent,
        child: Row(
          children: [
            Icon(
              icon,
              size: 15,
              color: selected ? p.accentText : p.textMuted,
            ),
            const SizedBox(width: 8),
            Expanded(
              child: Tooltip(
                message: label,
                waitDuration: const Duration(milliseconds: 500),
                child: Text(
                  label,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: 12.5,
                    color: selected ? p.textOnSelectedChip : p.textSecondary,
                    fontWeight: selected ? FontWeight.w600 : FontWeight.w400,
                  ),
                ),
              ),
            ),
            if (count != null)
              Text(
                formatCount(count!),
                style: TextStyle(
                  fontSize: 11,
                  color: selected ? p.accentText : p.textMuted,
                  fontFeatures: const [FontFeature.tabularFigures()],
                ),
              ),
          ],
        ),
      ),
    );
  }
}

class _PlaylistRow extends StatelessWidget {
  const _PlaylistRow({
    required this.playlist,
    required this.selected,
    required this.onTap,
    this.onExport,
    this.onExportVolumio,
    required this.onDelete,
  });

  final PlaylistDto playlist;
  final bool selected;
  final VoidCallback onTap;
  final VoidCallback? onExport;
  final VoidCallback? onExportVolumio;
  final VoidCallback onDelete;

  @override
  Widget build(BuildContext context) {
    final p = TagDeckPalette.of(context);
    return InkWell(
      onTap: onTap,
      child: Container(
        padding: const EdgeInsets.only(left: 8, right: 4),
        color: selected ? p.bgSelectedSubtle : Colors.transparent,
        child: Row(
          children: [
            Icon(
              playlist.isStaging
                  ? Icons.inbox_outlined
                  : Icons.queue_music_outlined,
              size: 14,
              color: selected ? p.accentText : p.textMuted,
            ),
            const SizedBox(width: 6),
            Expanded(
              child: Tooltip(
                message: playlist.name,
                waitDuration: const Duration(milliseconds: 500),
                child: Text(
                  playlist.name,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: 12,
                    color: selected ? p.textOnSelectedChip : p.textSecondary,
                  ),
                ),
              ),
            ),
            Text(
              formatCount(playlist.trackCount.toInt()),
              style: TextStyle(
                fontSize: 10.5,
                color: selected ? p.accentText : p.textMuted,
                fontFeatures: const [FontFeature.tabularFigures()],
              ),
            ),
            if (onExport != null || onExportVolumio != null)
              PopupMenuButton<String>(
                tooltip: 'Export playlist',
                padding: EdgeInsets.zero,
                onSelected: (value) {
                  if (value == 'm3u8') {
                    onExport?.call();
                  } else if (value == 'volumio') {
                    onExportVolumio?.call();
                  }
                },
                itemBuilder: (context) => [
                  if (onExport != null)
                    const PopupMenuItem<String>(
                      value: 'm3u8',
                      child: Text('Export .m3u8 Playlist...'),
                    ),
                  if (onExportVolumio != null)
                    const PopupMenuItem<String>(
                      value: 'volumio',
                      child: Text('Export Volumio Playlist (.json)...'),
                    ),
                ],
                child: SizedBox(
                  width: 20,
                  height: 20,
                  child: Icon(Icons.ios_share, size: 13, color: p.textFaint),
                ),
              ),
            IconButton(
              tooltip: 'Delete playlist',
              onPressed: onDelete,
              icon: const Icon(Icons.close, size: 13),
              constraints: const BoxConstraints(minWidth: 20, minHeight: 20),
              padding: EdgeInsets.zero,
              color: p.textFaint,
            ),
          ],
        ),
      ),
    );
  }
}

class _AlertEntry {
  const _AlertEntry({
    required this.kind,
    required this.count,
    required this.severityAmber,
  });

  final HygieneIssueKindDto kind;
  final int count;
  final bool severityAmber;
}

class _AlertRow extends StatelessWidget {
  const _AlertRow({
    required this.label,
    required this.count,
    required this.severityAmber,
    required this.selected,
    required this.onTap,
  });

  final String label;
  final int count;
  final bool severityAmber;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final p = TagDeckPalette.of(context);
    final badgeColor = severityAmber ? p.amber : p.textMuted;

    return InkWell(
      onTap: onTap,
      child: Container(
        height: 25,
        padding: const EdgeInsets.symmetric(horizontal: 10),
        color: selected ? p.bgSelectedSubtle : Colors.transparent,
        child: Row(
          children: [
            Icon(
              severityAmber
                  ? Icons.warning_amber_rounded
                  : Icons.info_outline,
              size: 13,
              color: selected ? p.accentText : badgeColor,
            ),
            const SizedBox(width: 7),
            Expanded(
              child: Tooltip(
                message: label,
                waitDuration: const Duration(milliseconds: 500),
                child: Text(
                  label,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontSize: 11.5,
                    color: selected ? p.textOnSelectedChip : p.textSecondary,
                    fontWeight: selected ? FontWeight.w600 : FontWeight.w400,
                  ),
                ),
              ),
            ),
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1),
              decoration: BoxDecoration(
                color: severityAmber
                    ? p.amberBorder.withValues(alpha: 0.16)
                    : p.bgChip,
                borderRadius: BorderRadius.circular(4),
              ),
              child: Text(
                formatCount(count),
                style: TextStyle(
                  fontSize: 10.5,
                  color: selected ? p.accentText : badgeColor,
                  fontFeatures: const [FontFeature.tabularFigures()],
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}
