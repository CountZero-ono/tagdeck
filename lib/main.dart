import 'dart:async';
import 'dart:io';

import 'package:file_selector/file_selector.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tagdeck/src/rust/frb_generated.dart';
import 'package:tagdeck/state/library_controller.dart';
import 'package:tagdeck/state/tagdeck_backend.dart';
import 'package:tagdeck/state/ui_prefs.dart';
import 'package:tagdeck/theme/tagdeck_theme.dart';
import 'package:tagdeck/utils/formatters.dart';
import 'package:tagdeck/widgets/box_set_wizard_dialog.dart';
import 'package:tagdeck/widgets/cloud_tag_dialog.dart';
import 'package:tagdeck/widgets/column_browser.dart';
import 'package:tagdeck/widgets/cover_art_dialog.dart';
import 'package:tagdeck/widgets/dry_run_preview_dialog.dart';
import 'package:tagdeck/widgets/ingest_precheck_dialog.dart';
import 'package:tagdeck/widgets/integrations_dialog.dart';
import 'package:tagdeck/widgets/lyrics_dialog.dart';
import 'package:tagdeck/widgets/pane_splitter.dart';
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
    prefsPathResolver: widget.backend == null ? resolveUiPrefsPath : null,
  );

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: _controller,
      builder: (context, _) => MaterialApp(
        title: 'TagDeck',
        debugShowCheckedModeBanner: false,
        theme: TagDeckTheme.light(),
        darkTheme: TagDeckTheme.dark(),
        themeMode: _controller.themeMode,
        home: TagDeckWorkspace(controller: _controller),
      ),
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

  static bool _safeDirExists(String path) {
    try {
      return Directory(path).existsSync();
    } catch (_) {
      return false;
    }
  }

  static String _basenameLabel(String rawPath) {
    final trimmed = rawPath.trim().replaceAll(RegExp(r'[/\\]+$'), '');
    if (trimmed.isEmpty) return rawPath.trim();
    final parts = trimmed.split(RegExp(r'[/\\]'));
    final last = parts.isEmpty ? '' : parts.last.trim();
    return last.isEmpty ? trimmed : last;
  }

  @override
  void initState() {
    super.initState();
    final c = widget.controller;
    final lastRoot = c.lastLibraryRoot;
    if (!c.hasOpenLibrary && lastRoot != null && _safeDirExists(lastRoot)) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) {
          c.openCachedLibrary(lastRoot);
        }
      });
    }
  }

  @override
  void dispose() {
    _snackDismissTimer?.cancel();
    _searchController.dispose();
    _searchFocusNode.dispose();
    super.dispose();
  }

  Timer? _snackDismissTimer;

  Future<void> _pickAndOpenLibrary() async {
    final path = await getDirectoryPath(
      confirmButtonText: 'Open Music Library',
    );
    if (path != null && path.isNotEmpty) {
      await widget.controller.openAndScanLibrary(path);
    }
  }

  Future<void> _ingestWithPrecheck(List<String> paths) async {
    final c = widget.controller;
    if (!c.hasOpenLibrary || paths.isEmpty) return;
    final precheck = await c.inspectIngestCandidates(paths);
    if (!mounted) return;
    if (precheck != null &&
        (precheck.duplicateMatches.isNotEmpty ||
            precheck.matchingFolders.isNotEmpty)) {
      final decision = await showDialog<IngestPrecheckDecision>(
        context: context,
        builder: (_) => IngestPrecheckDialog(
          report: precheck,
          initialMoveSources: c.importMoveFiles,
        ),
      );
      if (!mounted ||
          decision == null ||
          decision.action == IngestPrecheckAction.cancel) {
        return;
      }
      final skipPaths = decision.action == IngestPrecheckAction.skipExisting
          ? precheck.duplicateMatches.map((m) => m.sourcePath).toList()
          : const <String>[];
      await c.ingestPathsToStaging(
        paths,
        moveSourcesOverride: decision.moveSources,
        skipSourcePaths: skipPaths,
      );
      if (decision.action == IngestPrecheckAction.replaceQuarantineOld &&
          mounted) {
        final oldIds = precheck.duplicateMatches
            .map((m) => m.matchedLibraryTrackId.toInt())
            .toSet()
            .toList();
        if (oldIds.isNotEmpty) {
          await _runPreviewAndCommit(
            () => c.previewQuarantineDuplicates(oldIds),
          );
        }
      }
      return;
    }
    await c.ingestPathsToStaging(paths);
  }

  Future<void> _handlePathsDropped(List<String> paths) async {
    final c = widget.controller;
    if (!c.hasOpenLibrary) {
      for (final path in paths) {
        if (_safeDirExists(path)) {
          await c.openAndScanLibrary(path);
          break;
        }
      }
      return;
    }
    await _ingestWithPrecheck(paths);
  }

  Future<void> _pickAndImportToStaging() async {
    final path = await getDirectoryPath(
      confirmButtonText: 'Import to Staging',
    );
    if (path != null && path.isNotEmpty) {
      await _ingestWithPrecheck(<String>[path]);
    }
  }

  List<TrackRowDto> _actionTargetTracks(LibraryController c) {
    if (c.selectedTracks.isNotEmpty) return c.selectedTracks;
    if ((c.viewSource == LibraryViewSource.staging ||
            c.isViewingStagingPlaylist) &&
        c.tracks.isNotEmpty) {
      return c.tracks;
    }
    return const <TrackRowDto>[];
  }

  Future<void> _openBoxSetWizard() async {
    final c = widget.controller;
    final targetTracks = _actionTargetTracks(c);
    if (targetTracks.isEmpty || !mounted) return;
    final req = await showDialog<BoxSetBatchRequestDto>(
      context: context,
      builder: (_) => BoxSetWizardDialog(
        tracks: targetTracks,
        libraryController: c,
      ),
    );
    if (req != null) {
      await _runPreviewAndCommit(() => c.previewBoxSet(req));
    }
  }

  Future<void> _previewAndCommitAutoFile() async {
    final c = widget.controller;
    final targetTracks = _actionTargetTracks(c);
    if (targetTracks.isEmpty) return;
    final ids = targetTracks.map((t) => t.id).toList();
    final desc = ids.length == 1
        ? 'Auto-file ${targetTracks.first.title ?? targetTracks.first.relPath}'
        : 'Auto-file ${ids.length} track(s) into {Artist}/{Album}/...';
    await _runPreviewAndCommit(
      () => c.previewAutoFileTracks(ids, description: desc),
    );
  }

  Future<void> _openCloudTagDialog() async {
    final c = widget.controller;
    final targetTracks = _actionTargetTracks(c);
    if (targetTracks.isEmpty || !mounted) return;
    final patches = await showDialog<List<PerTrackTagPatchDto>>(
      context: context,
      builder: (_) => CloudTagDialog(controller: c, tracks: targetTracks),
    );
    if (patches != null && patches.isNotEmpty) {
      await _runPreviewAndCommit(
        () => c.previewCloudMerge(
          patches,
          description: 'Cloud tag merge (${patches.length} track(s))',
        ),
      );
    }
  }

  Future<void> _openCoverArtDialog() async {
    final c = widget.controller;
    final targetTracks = _actionTargetTracks(c);
    if (targetTracks.isEmpty || !mounted) return;
    await showDialog<CoverArtApplyReportDto>(
      context: context,
      builder: (_) => CoverArtDialog(controller: c, tracks: targetTracks),
    );
  }

  Future<void> _openLyricsDialog() async {
    final c = widget.controller;
    final targetTracks = _actionTargetTracks(c);
    if (targetTracks.isEmpty || !mounted) return;
    final res = await showDialog<LyricsApplyResult>(
      context: context,
      builder: (_) => LyricsDialog(controller: c, tracks: targetTracks),
    );
    if (res == null || res.patches.isEmpty || !mounted) return;
    await _runPreviewAndCommit(
      () => c.previewCloudMerge(
        res.patches,
        description: 'Apply online lyrics (${res.patches.length} track(s))',
      ),
    );
    if (res.lrcSidecars.isNotEmpty) {
      await c.writeTrackLrcSidecars(res.lrcSidecars);
    }
  }

  Future<void> _openIntegrationsDialog() async {
    if (!mounted) return;
    await showDialog<bool>(
      context: context,
      builder: (_) => IntegrationsDialog(controller: widget.controller),
    );
  }

  Future<void> _exportPlaylistM3u8(PlaylistDto pl) async {
    final c = widget.controller;
    final useServer = (c.serverLibraryRoot ?? '').trim().isNotEmpty;
    final loc = await getSaveLocation(
      suggestedName: '${pl.name}.m3u8',
      acceptedTypeGroups: const <XTypeGroup>[
        XTypeGroup(label: 'M3U8 Playlist', extensions: <String>['m3u8']),
      ],
    );
    if (loc != null && loc.path.isNotEmpty) {
      await c.exportPlaylistM3u8(
        playlistId: pl.id,
        destPath: loc.path,
        useServerPaths: useServer,
      );
    }
  }

  Future<void> _exportTracksM3u8() async {
    final c = widget.controller;
    final targetTracks = _actionTargetTracks(c);
    if (targetTracks.isEmpty) return;
    final useServer = (c.serverLibraryRoot ?? '').trim().isNotEmpty;
    final loc = await getSaveLocation(
      suggestedName: 'selection.m3u8',
      acceptedTypeGroups: const <XTypeGroup>[
        XTypeGroup(label: 'M3U8 Playlist', extensions: <String>['m3u8']),
      ],
    );
    if (loc != null && loc.path.isNotEmpty) {
      await c.exportTracksM3u8(
        trackIds: targetTracks.map((t) => t.id).toList(),
        destPath: loc.path,
        useServerPaths: useServer,
      );
    }
  }

  Future<void> _exportPlaylistVolumio(PlaylistDto pl) async {
    final c = widget.controller;
    final loc = await getSaveLocation(
      suggestedName: '${pl.name}.json',
      acceptedTypeGroups: const <XTypeGroup>[
        XTypeGroup(
          label: 'Volumio Playlist (JSON)',
          extensions: <String>['json'],
        ),
      ],
    );
    if (loc != null && loc.path.isNotEmpty) {
      await c.exportPlaylistVolumio(
        playlistId: pl.id,
        destPath: loc.path,
        uriPrefix: c.volumioUriPrefix,
      );
    }
  }

  Future<void> _exportTracksVolumio() async {
    final c = widget.controller;
    final targetTracks = _actionTargetTracks(c);
    if (targetTracks.isEmpty) return;
    final loc = await getSaveLocation(
      suggestedName: 'selection.json',
      acceptedTypeGroups: const <XTypeGroup>[
        XTypeGroup(
          label: 'Volumio Playlist (JSON)',
          extensions: <String>['json'],
        ),
      ],
    );
    if (loc != null && loc.path.isNotEmpty) {
      await c.exportTracksVolumio(
        trackIds: targetTracks.map((t) => t.id).toList(),
        destPath: loc.path,
        uriPrefix: c.volumioUriPrefix,
      );
    }
  }

  Future<void> _openWatchFolderDialog() async {
    final c = widget.controller;
    if (!mounted) return;
    await showDialog<void>(
      context: context,
      builder: (ctx) {
        final p = TagDeckPalette.of(ctx);
        return StatefulBuilder(
          builder: (ctx, setDialogState) => AlertDialog(
            backgroundColor: p.bgToolbar,
            title: const Text(
              'Staging Watch Folder',
              style: TextStyle(fontSize: 15, fontWeight: FontWeight.w600),
            ),
            content: SizedBox(
              width: 480,
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Text(
                    'Copies new or changed audio folders into .tagdeck_staging/ as a staging playlist. '
                    'Source files in the watch folder are never modified or deleted.',
                    style: TextStyle(fontSize: 12, color: p.textMuted),
                  ),
                  const SizedBox(height: 12),
                  Container(
                    padding: const EdgeInsets.all(10),
                    decoration: BoxDecoration(
                      color: p.bgInput,
                      borderRadius: BorderRadius.circular(5),
                      border: Border.all(color: p.borderStrong),
                    ),
                    child: Text(
                      c.stagingWatchFolder ?? 'No watch folder configured',
                      style: TextStyle(
                        fontFamily: 'monospace',
                        fontSize: 11.5,
                        color: c.stagingWatchFolder != null
                            ? p.textPrimary
                            : p.textFaint,
                      ),
                    ),
                  ),
                  const SizedBox(height: 10),
                  Row(
                    children: [
                      OutlinedButton.icon(
                        onPressed: () async {
                          final picked = await getDirectoryPath(
                            confirmButtonText: 'Select Watch Folder',
                          );
                          if (picked != null && picked.isNotEmpty) {
                            c.setStagingWatchFolder(picked);
                            setDialogState(() {});
                          }
                        },
                        icon: const Icon(Icons.folder_open, size: 15),
                        label: const Text('Choose Folder...'),
                      ),
                      const SizedBox(width: 8),
                      if (c.stagingWatchFolder != null)
                        TextButton(
                          onPressed: () {
                            c.setStagingWatchFolder(null);
                            setDialogState(() {});
                          },
                          child: const Text('Clear'),
                        ),
                    ],
                  ),
                  const SizedBox(height: 6),
                  SwitchListTile(
                    contentPadding: EdgeInsets.zero,
                    dense: true,
                    title: const Text(
                      'Auto-poll watch folder every 10s while open',
                      style: TextStyle(fontSize: 12.5),
                    ),
                    value: c.watchFolderAutoPoll,
                    onChanged: c.stagingWatchFolder == null
                        ? null
                        : (val) {
                            c.setWatchFolderAutoPoll(val);
                            setDialogState(() {});
                          },
                  ),
                ],
              ),
            ),
            actions: [
              if (c.stagingWatchFolder != null)
                FilledButton.tonal(
                  onPressed: () async {
                    Navigator.of(ctx).pop();
                    await c.checkWatchFolder();
                  },
                  child: const Text('Check Now'),
                ),
              TextButton(
                onPressed: () => Navigator.of(ctx).pop(),
                child: const Text('Close'),
              ),
            ],
          ),
        );
      },
    );
  }

  Future<void> _presentPreviewAndCommit(BatchPlanPreviewDto preview) async {
    final c = widget.controller;
    if (!mounted) return;
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (_) => DryRunPreviewDialog(preview: preview),
    );
    if (confirmed == true) {
      final report = await c.commitPlan(preview.planId);
      final isMoveOnly = preview.moveDiffs.isNotEmpty && preview.diffs.isEmpty;
      if (report != null && mounted) {
        final p = TagDeckPalette.of(context);
        final messenger = ScaffoldMessenger.of(context);
        messenger.clearSnackBars();
        final snackController = messenger.showSnackBar(
          SnackBar(
            behavior: SnackBarBehavior.floating,
            width: 440,
            duration: const Duration(seconds: 5),
            showCloseIcon: true,
            closeIconColor: p.textMuted,
            backgroundColor: p.bgToolbar,
            shape: RoundedRectangleBorder(
              borderRadius: BorderRadius.circular(8),
              side: BorderSide(color: p.borderStrong),
            ),
            content: Text(
              isMoveOnly
                  ? 'Moved ${formatCount(report.applied.toInt())} track(s)'
                  : 'Updated ${formatCount(report.applied.toInt())} track(s) '
                        '(${formatCount(report.inPlaceFlacWrites.toInt())} FLAC in-place)',
              style: TextStyle(color: p.textPrimary, fontSize: 12.5),
            ),
            action: report.applied > BigInt.zero
                ? SnackBarAction(
                    label: 'Undo',
                    textColor: p.accentText,
                    onPressed: () => c.rollbackBatch(report.batchId),
                  )
                : null,
          ),
        );
        // Flutter Material 3 keeps SnackBars with an action open indefinitely;
        // auto-dismiss after 5 seconds so it never blocks the bottom scrollbar.
        _snackDismissTimer?.cancel();
        _snackDismissTimer = Timer(const Duration(seconds: 5), () {
          if (mounted) {
            snackController.close();
          }
        });
      }
    } else {
      await c.discardPlan(preview.planId);
    }
  }

  Future<void> _runPreviewAndCommit(
    Future<BatchPlanPreviewDto?> Function() loader,
  ) async {
    final preview = await loader();
    if (preview != null) {
      await _presentPreviewAndCommit(preview);
    }
  }

  Future<void> _previewAndCommitTags() =>
      _runPreviewAndCommit(widget.controller.previewInspectorChanges);

  Future<void> _previewAndCommitTrimWhitespace() =>
      _runPreviewAndCommit(widget.controller.previewTrimAllWhitespace);

  Future<void> _previewAndCommitFixDoubleSpaces() =>
      _runPreviewAndCommit(widget.controller.previewFixDoubleSpaces);

  Future<void> _previewAndCommitFixSelectedWhitespace() =>
      _runPreviewAndCommit(widget.controller.previewFixSelectedWhitespace);

  Future<void> _previewAndCommitQuarantineDuplicates() async {
    final ids = widget.controller.selectedTracks.map((t) => t.id.toInt()).toList();
    if (ids.isEmpty) return;
    await _runPreviewAndCommit(
      () => widget.controller.previewQuarantineDuplicates(ids),
    );
  }

  Future<void> _previewAndCommitRestoreDuplicates() async {
    final ids = widget.controller.selectedTracks.map((t) => t.id.toInt()).toList();
    if (ids.isEmpty) return;
    await _runPreviewAndCommit(
      () => widget.controller.previewRestoreDuplicates(ids),
    );
  }

  bool _isTextFieldFocused() {
    final focusCtx = FocusManager.instance.primaryFocus?.context;
    if (focusCtx == null) return false;
    if (focusCtx.widget is EditableText) return true;
    return focusCtx.findAncestorWidgetOfExactType<EditableText>() != null;
  }

  bool _isTrackInPermanentDeleteZone(TrackRowDto t) {
    return t.relPath.startsWith('.tagdeck_staging/') ||
        t.relPath.startsWith('.tagdeck_duplicates/');
  }

  Future<void> _handleDeleteSelectedTracks() async {
    final c = widget.controller;
    final selected = c.selectedTracks;
    if (!c.hasOpenLibrary || selected.isEmpty) return;

    final allInPermanentZone = selected.every(_isTrackInPermanentDeleteZone);

    if (!allInPermanentZone) {
      await _previewAndCommitQuarantineDuplicates();
      return;
    }

    final ids = selected.map((t) => t.id.toInt()).toList();
    final previewPaths =
        selected.take(10).map((t) => '• ${t.relPath}').join('\n');
    final moreLine = selected.length > 10
        ? '\n… and ${selected.length - 10} more file(s)'
        : '';
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: Text('Permanently Delete ${formatCount(ids.length)} File(s)?'),
        content: SizedBox(
          width: 480,
          child: SingleChildScrollView(
            child: Text(
              'These files will be permanently deleted from disk and cannot be undone:\n\n'
              '$previewPaths$moreLine',
            ),
          ),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(ctx).pop(false),
            child: const Text('Cancel'),
          ),
          FilledButton(
            key: const ValueKey('confirm-permanent-delete-btn'),
            onPressed: () => Navigator.of(ctx).pop(true),
            child: const Text('Delete Permanently'),
          ),
        ],
      ),
    );
    if (confirmed == true) {
      await c.permanentlyDeleteTracks(ids);
    }
  }

  Future<void> _confirmAndEmptyDuplicatesQuarantine() async {
    final c = widget.controller;
    final count = c.status?.duplicatesQuarantineTracks.toInt() ?? c.totalTrackCount;
    final root = c.status?.localLibraryRoot ?? '';
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: const Text('Empty Duplicates Quarantine?'),
        content: Text(
          'This will permanently delete $count quarantined duplicate file(s) inside:\n\n'
          '$root/.tagdeck_duplicates\n\n'
          'This cannot be undone.',
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(ctx).pop(false),
            child: const Text('Cancel'),
          ),
          FilledButton(
            onPressed: () => Navigator.of(ctx).pop(true),
            child: const Text('Delete Permanently'),
          ),
        ],
      ),
    );
    if (confirmed == true) {
      await c.emptyDuplicatesQuarantine();
    }
  }

  Future<void> _showJournalDialog() async {
    final c = widget.controller;
    await showDialog<void>(
      context: context,
      builder: (ctx) {
        final p = TagDeckPalette.of(ctx);
        return AlertDialog(
          backgroundColor: p.bgToolbar,
          title: const Text(
            'Transaction & Rollback Journal',
            style: TextStyle(fontSize: 15, fontWeight: FontWeight.w600),
          ),
          content: SizedBox(
            width: 540,
            height: 320,
            child: c.recentBatches.isEmpty
                ? Center(
                    child: Text(
                      'No tag or file-move batches recorded yet.',
                      style: TextStyle(fontSize: 12.5, color: p.textMuted),
                    ),
                  )
                : ListView.separated(
                    itemCount: c.recentBatches.length,
                    separatorBuilder: (_, _) =>
                        Divider(height: 10, color: p.border),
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
                                  style: TextStyle(
                                    fontSize: 11,
                                    color: p.textMuted,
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
        );
      },
    );
  }

  @override
  Widget build(BuildContext context) {
    final c = widget.controller;

    return ListenableBuilder(
      listenable: c,
      builder: (context, _) {
        final p = TagDeckPalette.of(context);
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
          child: Focus(
            canRequestFocus: false,
            skipTraversal: true,
            onKeyEvent: (node, event) {
              if (event is KeyDownEvent &&
                  event.logicalKey == LogicalKeyboardKey.delete &&
                  !HardwareKeyboard.instance.isControlPressed &&
                  !HardwareKeyboard.instance.isAltPressed &&
                  !HardwareKeyboard.instance.isMetaPressed &&
                  !HardwareKeyboard.instance.isShiftPressed &&
                  !_isTextFieldFocused()) {
                _handleDeleteSelectedTracks();
                return KeyEventResult.handled;
              }
              return KeyEventResult.ignored;
            },
            child: Scaffold(
            body: Column(
              children: [
                _buildTopToolbar(p, c),
                if (c.isScanning) _buildScanProgressBar(p, c),
                if (c.errorMessage != null) _buildErrorBanner(p, c),
                Expanded(
                  child: Row(
                    children: [
                      SidebarPane(
                        controller: c,
                        onOpenFolder: _pickAndOpenLibrary,
                        onPathsDropped: _handlePathsDropped,
                        onImportToStaging: _pickAndImportToStaging,
                        onRescan: c.rescanLibrary,
                        onExportPlaylist: _exportPlaylistM3u8,
                        onExportPlaylistVolumio: _exportPlaylistVolumio,
                      ),
                      PaneSplitter(
                        key: const ValueKey('splitter-sidebar'),
                        axis: Axis.vertical,
                        onDelta: c.resizeSidebar,
                        onDragEnd: c.savePrefs,
                      ),
                      Expanded(
                        child: c.hasOpenLibrary
                            ? _buildMainWorkspace(p, c)
                            : _buildWelcomePane(p),
                      ),
                      if (c.hasOpenLibrary && c.showInspector) ...[
                        PaneSplitter(
                          key: const ValueKey('splitter-inspector'),
                          axis: Axis.vertical,
                          onDelta: (d) => c.resizeInspector(-d),
                          onDragEnd: c.savePrefs,
                        ),
                        TagInspector(
                          controller: c,
                          onPreviewAndSave: _previewAndCommitTags,
                          onFixSelectedWhitespace:
                              _previewAndCommitFixSelectedWhitespace,
                        ),
                      ],
                    ],
                  ),
                ),
              ],
            ),
          ),
          ),
        );
      },
    );
  }

  Widget _buildTopToolbar(TagDeckPalette p, LibraryController c) {
    final status = c.status;

    return Container(
      height: 44,
      padding: const EdgeInsets.symmetric(horizontal: 10),
      decoration: BoxDecoration(
        color: p.bgToolbar,
        border: Border(
          bottom: BorderSide(color: p.border, width: 1),
        ),
      ),
      child: Row(
        children: [
          Text(
            'TagDeck',
            style: TextStyle(
              fontSize: 13.5,
              fontWeight: FontWeight.w700,
              color: p.textPrimary,
              letterSpacing: 0.3,
            ),
          ),
          const SizedBox(width: 10),
          if (status != null)
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
              decoration: BoxDecoration(
                color: p.bgPaneSubHeader,
                borderRadius: BorderRadius.circular(4),
                border: Border.all(color: p.borderStrong),
              ),
              child: Text(
                '${status.localLibraryRoot} • ${formatCount(c.totalTrackCount)} tracks'
                '${c.selectedTracks.isNotEmpty ? " (${formatCount(c.selectedTracks.length)} selected)" : ""}',
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(
                  fontSize: 11.5,
                  color: p.textSecondary,
                  fontFeatures: const [FontFeature.tabularFigures()],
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
                style: TextStyle(fontSize: 11.5, color: p.success),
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
              style: TextStyle(fontSize: 12, color: p.textPrimary),
              decoration: InputDecoration(
                hintText: 'Search FTS5 (Ctrl+F)',
                hintStyle: TextStyle(fontSize: 11.5, color: p.textFaint),
                prefixIcon: const Icon(Icons.search, size: 15),
                suffixIcon: _searchController.text.isNotEmpty
                    ? IconButton(
                        tooltip: 'Clear search',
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
                fillColor: p.bgInput,
                contentPadding: const EdgeInsets.symmetric(vertical: 6),
                border: OutlineInputBorder(
                  borderRadius: BorderRadius.circular(5),
                  borderSide: BorderSide(color: p.borderStrong),
                ),
                enabledBorder: OutlineInputBorder(
                  borderRadius: BorderRadius.circular(5),
                  borderSide: BorderSide(color: p.borderStrong),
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
              color: c.showBrowser && c.hasOpenLibrary ? p.accent : p.textMuted,
            ),
          ),
          IconButton(
            tooltip: 'Toggle Tag Inspector (Ctrl+I)',
            onPressed: c.hasOpenLibrary ? c.toggleInspector : null,
            icon: Icon(
              Icons.edit_note_outlined,
              size: 19,
              color:
                  c.showInspector && c.hasOpenLibrary ? p.accent : p.textMuted,
            ),
          ),
          IconButton(
            key: const ValueKey('toolbar-boxset-btn'),
            tooltip: 'Classical & Box Set Wizard...',
            onPressed:
                c.hasOpenLibrary && _actionTargetTracks(c).isNotEmpty
                    ? _openBoxSetWizard
                    : null,
            icon: const Icon(Icons.library_books_outlined, size: 18),
          ),
          IconButton(
            key: const ValueKey('toolbar-autofile-btn'),
            tooltip: 'Auto-File Tracks...',
            onPressed:
                c.hasOpenLibrary && _actionTargetTracks(c).isNotEmpty
                    ? _previewAndCommitAutoFile
                    : null,
            icon: const Icon(Icons.drive_file_move_outlined, size: 18),
          ),
          IconButton(
            key: const ValueKey('toolbar-cloud-tag-btn'),
            tooltip: 'Cloud Tagging (MusicBrainz / Discogs / AcoustID)...',
            onPressed:
                c.hasOpenLibrary && _actionTargetTracks(c).isNotEmpty
                    ? _openCloudTagDialog
                    : null,
            icon: const Icon(Icons.cloud_sync_outlined, size: 18),
          ),
          IconButton(
            key: const ValueKey('toolbar-cover-art-btn'),
            tooltip: 'Fetch Cover Art...',
            onPressed:
                c.hasOpenLibrary && _actionTargetTracks(c).isNotEmpty
                    ? _openCoverArtDialog
                    : null,
            icon: const Icon(Icons.image_outlined, size: 18),
          ),
          IconButton(
            key: const ValueKey('toolbar-lyrics-btn'),
            tooltip: 'Fetch Online Lyrics (LRCLIB)...',
            onPressed:
                c.hasOpenLibrary && _actionTargetTracks(c).isNotEmpty
                    ? _openLyricsDialog
                    : null,
            icon: const Icon(Icons.lyrics_outlined, size: 18),
          ),
          IconButton(
            key: const ValueKey('toolbar-delete-btn'),
            tooltip: c.selectedTracks.isNotEmpty &&
                    c.selectedTracks.every(_isTrackInPermanentDeleteZone)
                ? 'Permanently Delete Selected (Del)'
                : 'Move Selected to Quarantine (Del)',
            onPressed: c.hasOpenLibrary && c.selectedTracks.isNotEmpty
                ? _handleDeleteSelectedTracks
                : null,
            icon: const Icon(Icons.delete_outline, size: 18),
          ),
          PopupMenuButton<String>(
            key: const ValueKey('toolbar-export-m3u8-btn'),
            tooltip: 'Export Playlist (.m3u8 / Volumio .json)...',
            enabled: c.hasOpenLibrary && _actionTargetTracks(c).isNotEmpty,
            icon: const Icon(Icons.playlist_play, size: 19),
            onSelected: (value) {
              if (value == 'm3u8') {
                _exportTracksM3u8();
              } else if (value == 'volumio') {
                _exportTracksVolumio();
              }
            },
            itemBuilder: (_) => const <PopupMenuEntry<String>>[
              PopupMenuItem<String>(
                value: 'm3u8',
                child: Text('Export Selection to .m3u8...'),
              ),
              PopupMenuItem<String>(
                value: 'volumio',
                child: Text('Export Selection to Volumio (.json)...'),
              ),
            ],
          ),
          IconButton(
            tooltip: 'Journal & Rollback History',
            onPressed: c.hasOpenLibrary ? _showJournalDialog : null,
            icon: const Icon(Icons.history, size: 18),
          ),
          IconButton(
            key: const ValueKey('toolbar-integrations-btn'),
            tooltip:
                'Integrations & Server Settings (LMS / Volumio / Cloud)...',
            onPressed: _openIntegrationsDialog,
            icon: const Icon(Icons.tune, size: 18),
          ),
          IconButton(
            key: const ValueKey('theme-toggle-btn'),
            tooltip: switch (c.themeMode) {
              ThemeMode.dark => 'Theme: Dark (click to switch)',
              ThemeMode.light => 'Theme: Light (click to switch)',
              ThemeMode.system => 'Theme: System (click to switch)',
            },
            onPressed: c.cycleThemeMode,
            icon: Icon(
              switch (c.themeMode) {
                ThemeMode.dark => Icons.dark_mode_outlined,
                ThemeMode.light => Icons.light_mode_outlined,
                ThemeMode.system => Icons.brightness_auto_outlined,
              },
              size: 18,
              color: p.textMuted,
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildScanProgressBar(TagDeckPalette p, LibraryController c) {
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
      backgroundColor: p.bgChipSubtle,
      color: p.accent,
    );
  }

  Widget _buildErrorBanner(TagDeckPalette p, LibraryController c) {
    return Container(
      width: double.infinity,
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
      color: p.dangerBg,
      child: Row(
        children: [
          Icon(Icons.error_outline, size: 16, color: p.danger),
          const SizedBox(width: 8),
          Expanded(
            child: Text(
              c.errorMessage!,
              style: TextStyle(fontSize: 12, color: p.dangerText),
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

  Widget? _buildHygieneBanner(TagDeckPalette p, LibraryController c) {
    if (c.viewSource != LibraryViewSource.hygiene ||
        c.activeHygieneIssue == null) {
      return null;
    }
    final issue = c.activeHygieneIssue!;
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
      decoration: BoxDecoration(
        color: p.amberBg,
        border: Border(
          bottom: BorderSide(color: p.amberBorder, width: 1),
        ),
      ),
      child: Row(
        children: [
          Icon(
            Icons.warning_amber_rounded,
            size: 16,
            color: p.amber,
          ),
          const SizedBox(width: 8),
          Expanded(
            child: Text(
              'Alert: ${hygieneIssueLabel(issue)} • ${formatCount(c.totalTrackCount)} track(s)',
              style: TextStyle(fontSize: 12, color: p.amber),
            ),
          ),
          if (issue == HygieneIssueKindDto.leadingTrailingWhitespace &&
              c.totalTrackCount > 0) ...[
            Tooltip(
              message:
                  'Preview and trim leading/trailing spaces across all flagged tracks',
              child: FilledButton.tonal(
                onPressed: _previewAndCommitTrimWhitespace,
                style: FilledButton.styleFrom(
                  minimumSize: const Size(0, 26),
                  padding: const EdgeInsets.symmetric(horizontal: 10),
                  textStyle: const TextStyle(fontSize: 11.5),
                ),
                child: const Text('Trim All Whitespace...'),
              ),
            ),
            const SizedBox(width: 6),
          ] else if (issue == HygieneIssueKindDto.doubleSpaces &&
              c.totalTrackCount > 0) ...[
            Tooltip(
              message:
                  'Preview and collapse repeated spaces across all flagged tracks',
              child: FilledButton.tonal(
                onPressed: _previewAndCommitFixDoubleSpaces,
                style: FilledButton.styleFrom(
                  minimumSize: const Size(0, 26),
                  padding: const EdgeInsets.symmetric(horizontal: 10),
                  textStyle: const TextStyle(fontSize: 11.5),
                ),
                child: const Text('Fix Double Spaces...'),
              ),
            ),
            const SizedBox(width: 6),
          ] else if ((issue == HygieneIssueKindDto.sameAlbumDuplicates ||
                  issue == HygieneIssueKindDto.crossAlbumDuplicates) &&
              c.totalTrackCount > 0) ...[
            Tooltip(
              message: c.selectedTracks.isEmpty
                  ? 'Select unwanted duplicate tracks in the table to quarantine them safely'
                  : 'Preview moving ${c.selectedTracks.length} selected track(s) into .tagdeck_duplicates/ (reversible via Undo)',
              child: FilledButton.tonal(
                key: const ValueKey('hygiene-quarantine-duplicates-btn'),
                onPressed: c.selectedTracks.isEmpty
                    ? null
                    : _previewAndCommitQuarantineDuplicates,
                style: FilledButton.styleFrom(
                  minimumSize: const Size(0, 26),
                  padding: const EdgeInsets.symmetric(horizontal: 10),
                  textStyle: const TextStyle(fontSize: 11.5),
                ),
                child: Text(
                  c.selectedTracks.isEmpty
                      ? 'Move Selected to Quarantine...'
                      : 'Quarantine Selected (${c.selectedTracks.length})...',
                ),
              ),
            ),
            const SizedBox(width: 6),
          ],
          Tooltip(
            message: 'Return to All Tracks view',
            child: TextButton(
              onPressed: () => c.setViewSource(LibraryViewSource.allTracks),
              style: TextButton.styleFrom(
                minimumSize: const Size(0, 26),
                padding: const EdgeInsets.symmetric(horizontal: 8),
                textStyle: const TextStyle(fontSize: 11.5),
              ),
              child: const Text('All Tracks'),
            ),
          ),
        ],
      ),
    );
  }

  Widget? _buildStagingBanner(TagDeckPalette p, LibraryController c) {
    final isStagingView =
        c.viewSource == LibraryViewSource.staging || c.isViewingStagingPlaylist;
    if (!isStagingView) return null;

    final targets = _actionTargetTracks(c);
    final activePlaylistName = c.isViewingStagingPlaylist
        ? (c.activePlaylistIds.length > 1
              ? '${c.activePlaylistIds.length} Playlists'
              : (c.playlists
                        .where((pl) => pl.id == c.activePlaylistId)
                        .firstOrNull
                        ?.name ??
                    'Staging Playlist'))
        : 'Staging Quarantine';
    final watchName = c.stagingWatchFolder == null
        ? 'Set Watch Folder'
        : _basenameLabel(c.stagingWatchFolder!);

    return Container(
      width: double.infinity,
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
      decoration: BoxDecoration(
        color: p.bgPaneSubHeader,
        border: Border(
          bottom: BorderSide(color: p.border, width: 1),
        ),
      ),
      child: Wrap(
        spacing: 6,
        runSpacing: 6,
        crossAxisAlignment: WrapCrossAlignment.center,
        children: [
          Icon(Icons.inbox_outlined, size: 16, color: p.accent),
          Text(
            '$activePlaylistName • ${formatCount(c.totalTrackCount)} track(s)',
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: TextStyle(
              fontSize: 12,
              fontWeight: FontWeight.w600,
              color: p.textSecondary,
            ),
          ),
          Tooltip(
            message: c.importMoveFiles
                ? 'Move an album or folder into Staging Quarantine (deletes source after verified transfer)'
                : 'Copy an album or folder into Staging Quarantine (auto-splits CUE + lossless images)',
            child: OutlinedButton.icon(
              onPressed: c.isIngesting ? null : _pickAndImportToStaging,
              style: OutlinedButton.styleFrom(
                minimumSize: const Size(0, 26),
                padding: const EdgeInsets.symmetric(horizontal: 8),
                textStyle: const TextStyle(fontSize: 11.5),
              ),
              icon: const Icon(Icons.drive_folder_upload_outlined, size: 14),
              label: const Text('Import Folder...'),
            ),
          ),
          Tooltip(
            message:
                'Choose whether manual drops/imports Copy or Move files into Staging Quarantine (Watch Folder always copies)',
            child: SegmentedButton<bool>(
              key: const ValueKey('staging-transfer-mode-toggle'),
              showSelectedIcon: false,
              segments: const <ButtonSegment<bool>>[
                ButtonSegment<bool>(
                  value: false,
                  label: Text('Copy'),
                ),
                ButtonSegment<bool>(
                  value: true,
                  label: Text('Move'),
                ),
              ],
              selected: <bool>{c.importMoveFiles},
              onSelectionChanged: (sel) => c.setImportMoveFiles(sel.first),
              style: ButtonStyle(
                visualDensity: const VisualDensity(horizontal: -3, vertical: -3),
                tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                padding: WidgetStateProperty.all(
                  const EdgeInsets.symmetric(horizontal: 8),
                ),
                textStyle: WidgetStateProperty.all(
                  const TextStyle(fontSize: 11),
                ),
              ),
            ),
          ),
          Tooltip(
            message: c.stagingWatchFolder == null
                ? 'Configure automatic staging watch folder'
                : 'Watch folder: ${c.stagingWatchFolder}',
            child: OutlinedButton.icon(
              key: const ValueKey('watch-folder-btn'),
              onPressed: _openWatchFolderDialog,
              style: OutlinedButton.styleFrom(
                minimumSize: const Size(0, 26),
                padding: const EdgeInsets.symmetric(horizontal: 8),
                textStyle: const TextStyle(fontSize: 11.5),
              ),
              icon: const Icon(Icons.visibility_outlined, size: 14),
              label: Text(watchName),
            ),
          ),
          if (c.stagingWatchFolder != null)
            IconButton(
              tooltip: 'Check Watch Folder Now',
              onPressed: c.isIngesting ? null : () => c.checkWatchFolder(),
              icon: const Icon(Icons.sync, size: 16),
              constraints: const BoxConstraints(minWidth: 26, minHeight: 26),
              padding: EdgeInsets.zero,
            ),
          Tooltip(
            message: 'Assign disc numbers and subtitles for multi-disc releases',
            child: FilledButton.tonal(
              key: const ValueKey('staging-boxset-btn'),
              onPressed: targets.isEmpty ? null : _openBoxSetWizard,
              style: FilledButton.styleFrom(
                minimumSize: const Size(0, 26),
                padding: const EdgeInsets.symmetric(horizontal: 10),
                textStyle: const TextStyle(fontSize: 11.5),
              ),
              child: const Text('Box Set Wizard...'),
            ),
          ),
          Tooltip(
            message:
                'Preview moving and renaming tracks into your library folder structure',
            child: FilledButton(
              key: const ValueKey('staging-autofile-btn'),
              onPressed: targets.isEmpty ? null : _previewAndCommitAutoFile,
              style: FilledButton.styleFrom(
                minimumSize: const Size(0, 26),
                padding: const EdgeInsets.symmetric(horizontal: 10),
                textStyle: const TextStyle(fontSize: 11.5),
              ),
              child: Text(
                c.selectedTracks.isNotEmpty
                    ? 'Auto-File Selected (${c.selectedTracks.length})...'
                    : 'Auto-File All...',
              ),
            ),
          ),
        ],
      ),
    );
  }

  Widget? _buildDuplicatesQuarantineBanner(
    TagDeckPalette p,
    LibraryController c,
  ) {
    if (c.viewSource != LibraryViewSource.duplicatesQuarantine) return null;
    final root = c.status?.localLibraryRoot ?? '';
    return Container(
      width: double.infinity,
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
      decoration: BoxDecoration(
        color: p.amberBg,
        border: Border(
          bottom: BorderSide(color: p.amberBorder, width: 1),
        ),
      ),
      child: Wrap(
        spacing: 8,
        runSpacing: 6,
        crossAxisAlignment: WrapCrossAlignment.center,
        children: [
          Icon(Icons.delete_sweep_outlined, size: 16, color: p.amber),
          Text(
            'Quarantine ($root/.tagdeck_duplicates) • ${formatCount(c.totalTrackCount)} track(s)',
            style: TextStyle(fontSize: 12, color: p.amber),
          ),
          Tooltip(
            message: c.selectedTracks.isEmpty
                ? 'Select tracks below to restore them to their original library folders'
                : 'Preview restoring ${c.selectedTracks.length} selected track(s) back to your library',
            child: OutlinedButton(
              onPressed: c.selectedTracks.isEmpty
                  ? null
                  : _previewAndCommitRestoreDuplicates,
              style: OutlinedButton.styleFrom(
                minimumSize: const Size(0, 26),
                padding: const EdgeInsets.symmetric(horizontal: 10),
                textStyle: const TextStyle(fontSize: 11.5),
              ),
              child: Text(
                c.selectedTracks.isEmpty
                    ? 'Restore Selected...'
                    : 'Restore Selected (${c.selectedTracks.length})...',
              ),
            ),
          ),
          Tooltip(
            message:
                'Permanently delete all files inside .tagdeck_duplicates/ (asks for confirmation first)',
            child: FilledButton.tonal(
              key: const ValueKey('empty-duplicates-quarantine-btn'),
              onPressed: c.totalTrackCount == 0
                  ? null
                  : _confirmAndEmptyDuplicatesQuarantine,
              style: FilledButton.styleFrom(
                minimumSize: const Size(0, 26),
                padding: const EdgeInsets.symmetric(horizontal: 10),
                textStyle: const TextStyle(fontSize: 11.5),
              ),
              child: const Text('Empty Quarantine...'),
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildMainWorkspace(TagDeckPalette p, LibraryController c) {
    final table = TrackTable(
      tracks: c.tracks,
      sortBy: c.sortBy,
      sortDir: c.sortDir,
      onSortChanged: c.setSort,
      controller: _tableController,
      onSelectionChanged: c.updateSelectionByIndices,
    );
    final hygieneBanner = _buildHygieneBanner(p, c);
    final stagingBanner = _buildStagingBanner(p, c);
    final duplicatesBanner = _buildDuplicatesQuarantineBanner(p, c);
    final topBanner = hygieneBanner ?? stagingBanner ?? duplicatesBanner;
    final tableArea = topBanner == null
        ? table
        : Column(
            children: [
              topBanner,
              Expanded(child: table),
            ],
          );

    if (!c.showBrowser) {
      return tableArea;
    }

    if (c.browserOnSide) {
      return Row(
        children: [
          ColumnBrowser(controller: c),
          PaneSplitter(
            key: const ValueKey('splitter-browser-side'),
            axis: Axis.vertical,
            onDelta: c.resizeBrowserSideWidth,
            onDragEnd: c.savePrefs,
          ),
          Expanded(child: tableArea),
        ],
      );
    }

    return Column(
      children: [
        ColumnBrowser(controller: c),
        PaneSplitter(
          key: const ValueKey('splitter-browser-top'),
          axis: Axis.horizontal,
          onDelta: c.resizeBrowserHeight,
          onDragEnd: c.savePrefs,
        ),
        Expanded(child: tableArea),
      ],
    );
  }

  Widget _buildWelcomePane(TagDeckPalette p) {
    return Center(
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 440),
        child: Container(
          padding: const EdgeInsets.all(24),
          decoration: BoxDecoration(
            color: p.bgToolbar,
            borderRadius: BorderRadius.circular(8),
            border: Border.all(color: p.borderStrong),
          ),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              Icon(
                Icons.library_music_outlined,
                size: 40,
                color: p.accent,
              ),
              const SizedBox(height: 12),
              const Text(
                'Open a Music Folder to Begin',
                style: TextStyle(fontSize: 16, fontWeight: FontWeight.w600),
              ),
              const SizedBox(height: 8),
              Text(
                'Click Open Music Folder below or drag any folder onto the Playlists sidebar. '
                'TagDeck stores its SQLite/FTS5 index strictly on your local SSD.',
                textAlign: TextAlign.center,
                style: TextStyle(
                  fontSize: 12.5,
                  color: p.textMuted,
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
