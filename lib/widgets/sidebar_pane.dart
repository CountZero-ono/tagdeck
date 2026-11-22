import 'dart:io';

import 'package:desktop_drop/desktop_drop.dart' as dd;
import 'package:material_ui/material_ui.dart';
import 'package:tagdeck/state/library_controller.dart';
import 'package:tagdeck/state/tagdeck_backend.dart';
import 'package:tagdeck/utils/formatters.dart';

class SidebarPane extends StatefulWidget {
  const SidebarPane({
    super.key,
    required this.controller,
    required this.onOpenFolder,
    required this.onFolderDropped,
    required this.onRescan,
  });

  final LibraryController controller;
  final VoidCallback onOpenFolder;
  final ValueChanged<String> onFolderDropped;
  final VoidCallback onRescan;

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
    final c = widget.controller;
    final status = c.status;

    return SizedBox(
      width: c.sidebarWidth,
      child: Container(
        color: const Color(0xFF13171E),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Padding(
              padding: const EdgeInsets.fromLTRB(10, 10, 10, 6),
              child: Row(
                children: [
                  Expanded(
                    child: OutlinedButton.icon(
                      onPressed: widget.onOpenFolder,
                      style: OutlinedButton.styleFrom(
                        padding: const EdgeInsets.symmetric(horizontal: 8),
                        minimumSize: const Size(0, 30),
                        side: const BorderSide(color: Color(0xFF30363D)),
                        textStyle: const TextStyle(fontSize: 12),
                      ),
                      icon: const Icon(Icons.folder_open, size: 15),
                      label: const Text('Open'),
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
            if (c.hygieneSummary != null) _buildAlertsSection(c, c.hygieneSummary!),
            const SizedBox(height: 8),
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 10),
              child: Row(
                children: [
                  const Text(
                    'PLAYLISTS',
                    style: TextStyle(
                      fontSize: 10.5,
                      fontWeight: FontWeight.w700,
                      letterSpacing: 0.8,
                      color: Color(0xFF8B949E),
                    ),
                  ),
                  const Spacer(),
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
                  for (final file in details.files) {
                    if (FileSystemEntity.isDirectorySync(file.path)) {
                      widget.onFolderDropped(file.path);
                      break;
                    }
                  }
                },
                child: Container(
                  margin: const EdgeInsets.fromLTRB(8, 4, 8, 8),
                  decoration: BoxDecoration(
                    color: _dropHovering
                        ? const Color(0xFF58A6FF).withValues(alpha: 0.12)
                        : const Color(0xFF0E1218),
                    borderRadius: BorderRadius.circular(6),
                    border: Border.all(
                      color: _dropHovering
                          ? const Color(0xFF58A6FF)
                          : const Color(0xFF232933),
                    ),
                  ),
                  child: c.playlists.isEmpty
                      ? Center(
                          child: Padding(
                            padding: const EdgeInsets.all(12),
                            child: Text(
                              _dropHovering
                                  ? 'Drop folder to open library'
                                  : 'Drop a folder here\nor click + to create a playlist',
                              textAlign: TextAlign.center,
                              style: const TextStyle(
                                fontSize: 11.5,
                                color: Color(0xFF7D8590),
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
                                    c.activePlaylistId == pl.id;
                            return _PlaylistRow(
                              playlist: pl,
                              selected: selected,
                              onTap: () => c.setViewSource(
                                LibraryViewSource.playlist,
                                playlistId: pl.id,
                              ),
                              onDelete: () => c.deletePlaylistById(pl.id),
                            );
                          },
                        ),
                ),
              ),
            ),
            const Divider(height: 1, color: Color(0xFF232933)),
            _buildSelectionSummaryCard(c),
          ],
        ),
      ),
    );
  }

  Widget _buildAlertsSection(LibraryController c, HygieneSummaryDto summary) {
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
                    color: hasAmber
                        ? const Color(0xFFE3B341)
                        : const Color(0xFF8B949E),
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
                          ? const Color(0xFFD29922).withValues(alpha: 0.2)
                          : const Color(0xFF21262F),
                      borderRadius: BorderRadius.circular(8),
                    ),
                    child: Text(
                      '${entries.length}',
                      style: TextStyle(
                        fontSize: 10,
                        fontWeight: FontWeight.w600,
                        color: hasAmber
                            ? const Color(0xFFE3B341)
                            : const Color(0xFF8B949E),
                      ),
                    ),
                  ),
                const Spacer(),
                Icon(
                  _alertsExpanded ? Icons.expand_less : Icons.expand_more,
                  size: 14,
                  color: const Color(0xFF8B949E),
                ),
              ],
            ),
          ),
        ),
        if (_alertsExpanded)
          entries.isEmpty
              ? const Padding(
                  padding: EdgeInsets.fromLTRB(10, 2, 10, 4),
                  child: Text(
                    'All clean',
                    style: TextStyle(fontSize: 11, color: Color(0xFF7EE787)),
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

  Widget _buildSelectionSummaryCard(LibraryController c) {
    final selected = c.selectedTracks;
    final primary = c.primarySelectedTrack;
    return Container(
      padding: const EdgeInsets.all(10),
      color: const Color(0xFF10141B),
      child: primary == null
          ? const Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  'SELECTION SPECS',
                  style: TextStyle(
                    fontSize: 10.5,
                    fontWeight: FontWeight.w700,
                    letterSpacing: 0.8,
                    color: Color(0xFF8B949E),
                  ),
                ),
                SizedBox(height: 6),
                Text(
                  'Select a track to view codec, sample rate, and artwork info.',
                  style: TextStyle(fontSize: 11.5, color: Color(0xFF7D8590)),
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
                        color: const Color(0xFF1D232D),
                        borderRadius: BorderRadius.circular(5),
                        border: Border.all(color: const Color(0xFF30363D)),
                      ),
                      child: Icon(
                        primary.hasArtwork
                            ? Icons.album
                            : Icons.music_note_outlined,
                        size: 20,
                        color: primary.hasArtwork
                            ? const Color(0xFF58A6FF)
                            : const Color(0xFF8B949E),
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
                            style: const TextStyle(
                              fontSize: 12,
                              fontWeight: FontWeight.w600,
                              color: Color(0xFFE6EDF3),
                            ),
                          ),
                          const SizedBox(height: 2),
                          Text(
                            _formatSpecsLine(primary),
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: const TextStyle(
                              fontSize: 11,
                              color: Color(0xFF79C0FF),
                              fontFeatures: [FontFeature.tabularFigures()],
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
                  style: const TextStyle(fontSize: 11, color: Color(0xFF8B949E)),
                ),
                const SizedBox(height: 2),
                Text(
                  primary.relPath,
                  maxLines: 2,
                  overflow: TextOverflow.ellipsis,
                  style: const TextStyle(
                    fontFamily: 'monospace',
                    fontSize: 10.5,
                    color: Color(0xFF7D8590),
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
    return Padding(
      padding: const EdgeInsets.fromLTRB(10, 6, 10, 3),
      child: Text(
        label,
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
    return InkWell(
      onTap: onTap,
      child: Container(
        height: 28,
        padding: const EdgeInsets.symmetric(horizontal: 10),
        color: selected ? const Color(0xFF1F3B5C) : Colors.transparent,
        child: Row(
          children: [
            Icon(
              icon,
              size: 15,
              color: selected ? const Color(0xFF79C0FF) : const Color(0xFF8B949E),
            ),
            const SizedBox(width: 8),
            Expanded(
              child: Text(
                label,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(
                  fontSize: 12.5,
                  color: selected
                      ? const Color(0xFFF0F6FC)
                      : const Color(0xFFC9D1D9),
                  fontWeight: selected ? FontWeight.w600 : FontWeight.w400,
                ),
              ),
            ),
            if (count != null)
              Text(
                formatCount(count!),
                style: const TextStyle(
                  fontSize: 11,
                  color: Color(0xFF8B949E),
                  fontFeatures: [FontFeature.tabularFigures()],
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
    required this.onDelete,
  });

  final PlaylistDto playlist;
  final bool selected;
  final VoidCallback onTap;
  final VoidCallback onDelete;

  @override
  Widget build(BuildContext context) {
    return InkWell(
      onTap: onTap,
      child: Container(
        padding: const EdgeInsets.only(left: 8, right: 4),
        color: selected ? const Color(0xFF1F3B5C) : Colors.transparent,
        child: Row(
          children: [
            Icon(
              playlist.isStaging
                  ? Icons.inbox_outlined
                  : Icons.queue_music_outlined,
              size: 14,
              color: selected ? const Color(0xFF79C0FF) : const Color(0xFF8B949E),
            ),
            const SizedBox(width: 6),
            Expanded(
              child: Text(
                playlist.name,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(
                  fontSize: 12,
                  color: selected
                      ? const Color(0xFFF0F6FC)
                      : const Color(0xFFC9D1D9),
                ),
              ),
            ),
            Text(
              formatCount(playlist.trackCount.toInt()),
              style: const TextStyle(
                fontSize: 10.5,
                color: Color(0xFF8B949E),
                fontFeatures: [FontFeature.tabularFigures()],
              ),
            ),
            IconButton(
              tooltip: 'Delete playlist',
              onPressed: onDelete,
              icon: const Icon(Icons.close, size: 13),
              constraints: const BoxConstraints(minWidth: 20, minHeight: 20),
              padding: EdgeInsets.zero,
              color: const Color(0xFF7D8590),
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
    final badgeColor =
        severityAmber ? const Color(0xFFE3B341) : const Color(0xFF8B949E);

    return InkWell(
      onTap: onTap,
      child: Container(
        height: 25,
        padding: const EdgeInsets.symmetric(horizontal: 10),
        color: selected ? const Color(0xFF1F3B5C) : Colors.transparent,
        child: Row(
          children: [
            Icon(
              severityAmber
                  ? Icons.warning_amber_rounded
                  : Icons.info_outline,
              size: 13,
              color: selected ? const Color(0xFF79C0FF) : badgeColor,
            ),
            const SizedBox(width: 7),
            Expanded(
              child: Text(
                label,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(
                  fontSize: 11.5,
                  color: selected
                      ? const Color(0xFFF0F6FC)
                      : const Color(0xFFC9D1D9),
                  fontWeight: selected ? FontWeight.w600 : FontWeight.w400,
                ),
              ),
            ),
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1),
              decoration: BoxDecoration(
                color: severityAmber
                    ? const Color(0xFFD29922).withValues(alpha: 0.16)
                    : const Color(0xFF21262F),
                borderRadius: BorderRadius.circular(4),
              ),
              child: Text(
                formatCount(count),
                style: TextStyle(
                  fontSize: 10.5,
                  color: selected ? const Color(0xFFA5D6FF) : badgeColor,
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
