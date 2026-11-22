import 'package:file_selector/file_selector.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tagdeck/src/rust/frb_generated.dart';
import 'package:tagdeck/state/library_controller.dart';
import 'package:tagdeck/state/tagdeck_backend.dart';
import 'package:tagdeck/widgets/column_browser.dart';
import 'package:tagdeck/widgets/dry_run_preview_dialog.dart';
import 'package:tagdeck/widgets/sidebar_pane.dart';
import 'package:tagdeck/widgets/tag_inspector.dart';
import 'package:tagdeck/widgets/track_table.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  await RustLib.init();
  runApp(const TagDeckApp());
}

class TagDeckApp extends StatefulWidget {
  const TagDeckApp({
    super.key,
    this.backend,
    this.dbPathResolver,
  });

  final TagDeckBackend? backend;
  final String Function()? dbPathResolver;

  @override
  State<TagDeckApp> createState() => _TagDeckAppState();
}

class _TagDeckAppState extends State<TagDeckApp> {
  late final LibraryController _controller = LibraryController(
    backend: widget.backend ?? const FrbTagDeckBackend(),
    dbPathResolver: widget.dbPathResolver,
  );

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'TagDeck',
      debugShowCheckedModeBanner: false,
      theme: ThemeData.dark(useMaterial3: true).copyWith(
        scaffoldBackgroundColor: const Color(0xFF101318),
        colorScheme: const ColorScheme.dark(
          primary: Color(0xFF58A6FF),
          surface: Color(0xFF161B22),
        ),
      ),
      home: TagDeckWorkspace(controller: _controller),
    );
  }
}

class TagDeckWorkspace extends StatefulWidget {
  const TagDeckWorkspace({
    super.key,
    required this.controller,
  });

  final LibraryController controller;

  @override
  State<TagDeckWorkspace> createState() => _TagDeckWorkspaceState();
}

class _TagDeckWorkspaceState extends State<TagDeckWorkspace> {
  final TrackTableController _tableController = TrackTableController();
  final TextEditingController _searchController = TextEditingController();
  final FocusNode _searchFocusNode = FocusNode(debugLabel: 'SearchField');

  @override
  void dispose() {
    _searchController.dispose();
    _searchFocusNode.dispose();
    super.dispose();
  }

  Future<void> _pickAndOpenLibrary() async {
    final path = await getDirectoryPath(
      confirmButtonText: 'Open Music Library',
    );
    if (path != null && path.isNotEmpty) {
      await widget.controller.openAndScanLibrary(path);
    }
  }

  Future<void> _previewAndCommitTags() async {
    final c = widget.controller;
    final preview = await c.previewInspectorChanges();
    if (preview == null || !mounted) return;

    final confirmed = await showDialog<bool>(
      context: context,
      builder: (_) => DryRunPreviewDialog(preview: preview),
    );
    if (confirmed == true) {
      final report = await c.commitPlan(preview.planId);
      if (report != null && mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text(
              'Updated ${report.applied} track(s) (${report.inPlaceFlacWrites} FLAC in-place)',
            ),
            action: report.applied > BigInt.zero
                ? SnackBarAction(
                    label: 'Undo',
                    onPressed: () => c.rollbackBatch(report.batchId),
                  )
                : null,
          ),
        );
      }
    } else {
      await c.discardPlan(preview.planId);
    }
  }

  Future<void> _showJournalDialog() async {
    final c = widget.controller;
    await showDialog<void>(
      context: context,
      builder: (ctx) => AlertDialog(
        backgroundColor: const Color(0xFF161B22),
        title: const Text(
          'Transaction & Rollback Journal',
          style: TextStyle(fontSize: 15, fontWeight: FontWeight.w600),
        ),
        content: SizedBox(
          width: 540,
          height: 320,
          child: c.recentBatches.isEmpty
              ? const Center(
                  child: Text(
                    'No tag or file-move batches recorded yet.',
                    style: TextStyle(fontSize: 12.5, color: Color(0xFF8B949E)),
                  ),
                )
              : ListView.separated(
                  itemCount: c.recentBatches.length,
                  separatorBuilder: (_, _) =>
                      const Divider(height: 10, color: Color(0xFF282E38)),
                  itemBuilder: (_, idx) {
                    final b = c.recentBatches[idx];
                    final canRollback = b.status == 'committed' ||
                        b.status == 'partial_failure';
                    return Row(
                      children: [
                        Expanded(
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Text(
                                b.description,
                                style: const TextStyle(
                                  fontSize: 12.5,
                                  fontWeight: FontWeight.w600,
                                ),
                              ),
                              const SizedBox(height: 2),
                              Text(
                                '${b.kind.toUpperCase()} • ${b.status} • ${b.entryCount} item(s)',
                                style: const TextStyle(
                                  fontSize: 11,
                                  color: Color(0xFF8B949E),
                                ),
                              ),
                            ],
                          ),
                        ),
                        if (canRollback)
                          OutlinedButton(
                            onPressed: () async {
                              Navigator.of(ctx).pop();
                              await c.rollbackBatch(b.id);
                            },
                            style: OutlinedButton.styleFrom(
                              minimumSize: const Size(0, 28),
                              textStyle: const TextStyle(fontSize: 11.5),
                            ),
                            child: const Text('Rollback'),
                          ),
                      ],
                    );
                  },
                ),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(ctx).pop(),
            child: const Text('Close'),
          ),
        ],
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final c = widget.controller;

    return ListenableBuilder(
      listenable: c,
      builder: (context, _) {
        final shortcutBindings = <ShortcutActivator, VoidCallback>{
          const SingleActivator(LogicalKeyboardKey.keyB, control: true):
              c.toggleBrowser,
          const SingleActivator(LogicalKeyboardKey.keyB, meta: true):
              c.toggleBrowser,
          const SingleActivator(LogicalKeyboardKey.keyI, control: true):
              c.toggleInspector,
          const SingleActivator(LogicalKeyboardKey.keyI, meta: true):
              c.toggleInspector,
          const SingleActivator(LogicalKeyboardKey.keyS, control: true):
              _previewAndCommitTags,
          const SingleActivator(LogicalKeyboardKey.keyS, meta: true):
              _previewAndCommitTags,
          const SingleActivator(LogicalKeyboardKey.keyF, control: true): () =>
              _searchFocusNode.requestFocus(),
          const SingleActivator(LogicalKeyboardKey.keyF, meta: true): () =>
              _searchFocusNode.requestFocus(),
          const SingleActivator(LogicalKeyboardKey.keyR, control: true):
              c.rescanLibrary,
          const SingleActivator(LogicalKeyboardKey.keyR, meta: true):
              c.rescanLibrary,
        };

        return CallbackShortcuts(
          bindings: shortcutBindings,
          child: Scaffold(
            body: Column(
              children: [
                _buildTopToolbar(c),
                if (c.isScanning) _buildScanProgressBar(c),
                if (c.errorMessage != null) _buildErrorBanner(c),
                Expanded(
                  child: Row(
                    children: [
                      SidebarPane(
                        controller: c,
                        onOpenFolder: _pickAndOpenLibrary,
                        onFolderDropped: c.openAndScanLibrary,
                        onRescan: c.rescanLibrary,
                      ),
                      const VerticalDivider(
                        width: 1,
                        color: Color(0xFF282E38),
                      ),
                      Expanded(
                        child: c.hasOpenLibrary
                            ? _buildMainWorkspace(c)
                            : _buildWelcomePane(),
                      ),
                      if (c.hasOpenLibrary && c.showInspector)
                        TagInspector(
                          controller: c,
                          onPreviewAndSave: _previewAndCommitTags,
                        ),
                    ],
                  ),
                ),
              ],
            ),
          ),
        );
      },
    );
  }

  Widget _buildTopToolbar(LibraryController c) {
    final status = c.status;

    return Container(
      height: 44,
      padding: const EdgeInsets.symmetric(horizontal: 10),
      decoration: const BoxDecoration(
        color: Color(0xFF161B22),
        border: Border(
          bottom: BorderSide(color: Color(0xFF282E38), width: 1),
        ),
      ),
      child: Row(
        children: [
          const Text(
            'TagDeck',
            style: TextStyle(
              fontSize: 13.5,
              fontWeight: FontWeight.w700,
              color: Color(0xFFF0F6FC),
              letterSpacing: 0.3,
            ),
          ),
          const SizedBox(width: 10),
          if (status != null)
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
              decoration: BoxDecoration(
                color: const Color(0xFF1D2430),
                borderRadius: BorderRadius.circular(4),
                border: Border.all(color: const Color(0xFF30363D)),
              ),
              child: Text(
                '${status.localLibraryRoot} • ${c.totalTrackCount} tracks'
                '${c.selectedTracks.isNotEmpty ? " (${c.selectedTracks.length} selected)" : ""}',
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: const TextStyle(
                  fontSize: 11.5,
                  color: Color(0xFFC9D1D9),
                  fontFeatures: [FontFeature.tabularFigures()],
                ),
              ),
            ),
          if (c.statusBanner != null) ...[
            const SizedBox(width: 10),
            Flexible(
              child: Text(
                c.statusBanner!,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: const TextStyle(fontSize: 11.5, color: Color(0xFF7EE787)),
              ),
            ),
          ],
          const Spacer(),
          SizedBox(
            width: 240,
            height: 28,
            child: TextField(
              controller: _searchController,
              focusNode: _searchFocusNode,
              enabled: c.hasOpenLibrary,
              style: const TextStyle(fontSize: 12),
              decoration: InputDecoration(
                hintText: 'Search FTS5 (Ctrl+F)',
                hintStyle:
                    const TextStyle(fontSize: 11.5, color: Color(0xFF7D8590)),
                prefixIcon: const Icon(Icons.search, size: 15),
                suffixIcon: _searchController.text.isNotEmpty
                    ? IconButton(
                        onPressed: () {
                          _searchController.clear();
                          c.setSearchQuery('');
                          setState(() {});
                        },
                        icon: const Icon(Icons.close, size: 13),
                        padding: EdgeInsets.zero,
                      )
                    : null,
                isDense: true,
                filled: true,
                fillColor: const Color(0xFF0D1117),
                contentPadding: const EdgeInsets.symmetric(vertical: 6),
                border: OutlineInputBorder(
                  borderRadius: BorderRadius.circular(5),
                  borderSide: const BorderSide(color: Color(0xFF30363D)),
                ),
                enabledBorder: OutlineInputBorder(
                  borderRadius: BorderRadius.circular(5),
                  borderSide: const BorderSide(color: Color(0xFF30363D)),
                ),
              ),
              onChanged: (val) {
                setState(() {});
                c.setSearchQuery(val);
              },
            ),
          ),
          const SizedBox(width: 8),
          IconButton(
            tooltip: 'Toggle Column Browser (Ctrl+B)',
            onPressed: c.hasOpenLibrary ? c.toggleBrowser : null,
            icon: Icon(
              Icons.view_column_outlined,
              size: 18,
              color: c.showBrowser && c.hasOpenLibrary
                  ? const Color(0xFF58A6FF)
                  : const Color(0xFF8B949E),
            ),
          ),
          IconButton(
            tooltip: 'Toggle Tag Inspector (Ctrl+I)',
            onPressed: c.hasOpenLibrary ? c.toggleInspector : null,
            icon: Icon(
              Icons.edit_note_outlined,
              size: 19,
              color: c.showInspector && c.hasOpenLibrary
                  ? const Color(0xFF58A6FF)
                  : const Color(0xFF8B949E),
            ),
          ),
          IconButton(
            tooltip: 'Journal & Rollback History',
            onPressed: c.hasOpenLibrary ? _showJournalDialog : null,
            icon: const Icon(Icons.history, size: 18),
          ),
        ],
      ),
    );
  }

  Widget _buildScanProgressBar(LibraryController c) {
    final prog = c.liveScanProgress;
    double? value;
    if (prog != null &&
        prog.phase == 'scanning' &&
        prog.totalToRead > BigInt.zero) {
      value = (prog.processed.toDouble() / prog.totalToRead.toDouble())
          .clamp(0.0, 1.0);
    }
    return LinearProgressIndicator(
      value: value,
      minHeight: 2,
      backgroundColor: const Color(0xFF1B2028),
      color: const Color(0xFF58A6FF),
    );
  }

  Widget _buildErrorBanner(LibraryController c) {
    return Container(
      width: double.infinity,
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
      color: const Color(0xFF3D1418),
      child: Row(
        children: [
          const Icon(Icons.error_outline, size: 16, color: Color(0xFFF85149)),
          const SizedBox(width: 8),
          Expanded(
            child: Text(
              c.errorMessage!,
              style: const TextStyle(fontSize: 12, color: Color(0xFFFFB1B0)),
            ),
          ),
          IconButton(
            onPressed: () {
              c.errorMessage = null;
              setState(() {});
            },
            icon: const Icon(Icons.close, size: 14),
            constraints: const BoxConstraints(minWidth: 24, minHeight: 24),
            padding: EdgeInsets.zero,
          ),
        ],
      ),
    );
  }

  Widget _buildMainWorkspace(LibraryController c) {
    final table = TrackTable(
      tracks: c.tracks,
      sortBy: c.sortBy,
      sortDir: c.sortDir,
      onSortChanged: c.setSort,
      controller: _tableController,
      onSelectionChanged: c.updateSelectionByIndices,
    );

    if (!c.showBrowser) {
      return table;
    }

    if (c.browserOnSide) {
      return Row(
        children: [
          ColumnBrowser(controller: c),
          Expanded(child: table),
        ],
      );
    }

    return Column(
      children: [
        ColumnBrowser(controller: c),
        Expanded(child: table),
      ],
    );
  }

  Widget _buildWelcomePane() {
    return Center(
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 440),
        child: Container(
          padding: const EdgeInsets.all(24),
          decoration: BoxDecoration(
            color: const Color(0xFF161B22),
            borderRadius: BorderRadius.circular(8),
            border: Border.all(color: const Color(0xFF2B313B)),
          ),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              const Icon(
                Icons.library_music_outlined,
                size: 40,
                color: Color(0xFF58A6FF),
              ),
              const SizedBox(height: 12),
              const Text(
                'Open a Music Folder to Begin',
                style: TextStyle(fontSize: 16, fontWeight: FontWeight.w600),
              ),
              const SizedBox(height: 8),
              const Text(
                'Click Open Music Folder below or drag any folder onto the Playlists sidebar. '
                'TagDeck stores its SQLite/FTS5 index strictly on your local SSD.',
                textAlign: TextAlign.center,
                style: TextStyle(
                  fontSize: 12.5,
                  color: Color(0xFF8B949E),
                  height: 1.4,
                ),
              ),
              const SizedBox(height: 16),
              FilledButton.icon(
                onPressed: _pickAndOpenLibrary,
                icon: const Icon(Icons.folder_open, size: 17),
                label: const Text('Open Music Folder'),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
