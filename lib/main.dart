import 'dart:io';

import 'package:desktop_drop/desktop_drop.dart' as dd;
import 'package:file_selector/file_selector.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tagdeck/spike/virtual_track_table.dart';
import 'package:tagdeck/src/rust/api/spike.dart';
import 'package:tagdeck/src/rust/frb_generated.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  await RustLib.init();
  runApp(const TagDeckSpikeApp());
}

class TagDeckSpikeApp extends StatefulWidget {
  const TagDeckSpikeApp({super.key});

  @override
  State<TagDeckSpikeApp> createState() => _TagDeckSpikeAppState();
}

class _TagDeckSpikeAppState extends State<TagDeckSpikeApp> {
  bool _showPerfOverlay = false;

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'TagDeck Phase 0 Spike',
      debugShowCheckedModeBanner: false,
      showPerformanceOverlay: _showPerfOverlay,
      theme: ThemeData.dark(useMaterial3: true).copyWith(
        scaffoldBackgroundColor: const Color(0xFF101318),
        colorScheme: const ColorScheme.dark(
          primary: Color(0xFF58A6FF),
          surface: Color(0xFF161B22),
        ),
      ),
      home: SpikeWorkspace(
        showPerfOverlay: _showPerfOverlay,
        onTogglePerfOverlay: (value) {
          setState(() {
            _showPerfOverlay = value;
          });
        },
      ),
    );
  }
}

class _DropLogEntry {
  _DropLogEntry({
    required this.timestamp,
    required this.source,
    required this.path,
    required this.inspection,
  });

  final String timestamp;
  final String source;
  final String path;
  final String inspection;
}

class SpikeWorkspace extends StatefulWidget {
  const SpikeWorkspace({
    super.key,
    required this.showPerfOverlay,
    required this.onTogglePerfOverlay,
  });

  final bool showPerfOverlay;
  final ValueChanged<bool> onTogglePerfOverlay;

  @override
  State<SpikeWorkspace> createState() => _SpikeWorkspaceState();
}

class _SpikeWorkspaceState extends State<SpikeWorkspace> {
  final VirtualTrackTableController _tableController =
      VirtualTrackTableController();
  final List<_DropLogEntry> _dropLogs = <_DropLogEntry>[];

  String _rustPing = 'connecting...';
  int? _loadElapsedMs;
  List<SpikeTrack> _tracks = const <SpikeTrack>[];
  int _selectedCount = 0;
  int? _focusedIndex;
  bool _desktopHovering = false;

  @override
  void initState() {
    super.initState();
    _loadRustData();
  }

  Future<void> _loadRustData() async {
    final ping = pingRust();
    final sw = Stopwatch()..start();
    final tracks = await generateDummyTracks(count: 100000);
    sw.stop();

    if (!mounted) return;
    setState(() {
      _rustPing = ping;
      _tracks = tracks;
      _loadElapsedMs = sw.elapsedMilliseconds;
    });
  }

  String _nowStamp() {
    final now = DateTime.now();
    final hh = now.hour.toString().padLeft(2, '0');
    final mm = now.minute.toString().padLeft(2, '0');
    final ss = now.second.toString().padLeft(2, '0');
    return '$hh:$mm:$ss';
  }

  Future<void> _recordPath(String source, String path) async {
    final inspection = await inspectDroppedPath(path: path);
    if (!mounted) return;
    setState(() {
      _dropLogs.insert(
        0,
        _DropLogEntry(
          timestamp: _nowStamp(),
          source: source,
          path: path,
          inspection: inspection,
        ),
      );
    });
  }

  void _recordRawPayload(String source, String payload) {
    if (!mounted) return;
    setState(() {
      _dropLogs.insert(
        0,
        _DropLogEntry(
          timestamp: _nowStamp(),
          source: source,
          path: payload,
          inspection: 'RAW PAYLOAD (no decoded files)',
        ),
      );
    });
  }

  Future<void> _pickFolderFallback() async {
    final path = await getDirectoryPath(
      confirmButtonText: 'Inspect Folder',
    );
    if (path != null && path.isNotEmpty) {
      await _recordPath('file_selector', path);
    }
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      body: Column(
        children: [
          _buildTopToolbar(),
          Expanded(
            child: Row(
              children: [
                _buildSidebar(),
                const VerticalDivider(width: 1, color: Color(0xFF2B313B)),
                Expanded(
                  child: _tracks.isEmpty
                      ? const Center(child: CircularProgressIndicator())
                      : VirtualTrackTable(
                          tracks: _tracks,
                          controller: _tableController,
                          onSelectionChanged: (count, focused) {
                            setState(() {
                              _selectedCount = count;
                              _focusedIndex = focused;
                            });
                          },
                        ),
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildTopToolbar() {
    final loadText = _loadElapsedMs == null
        ? 'Generating 100k tracks...'
        : '${_tracks.length} tracks from Rust in ${_loadElapsedMs}ms';

    return Container(
      height: 44,
      padding: const EdgeInsets.symmetric(horizontal: 10),
      decoration: const BoxDecoration(
        color: Color(0xFF161B22),
        border: Border(
          bottom: BorderSide(color: Color(0xFF2B313B), width: 1),
        ),
      ),
      child: Row(
        children: [
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
            decoration: BoxDecoration(
              color: const Color(0xFF1B2B1F),
              borderRadius: BorderRadius.circular(5),
              border: Border.all(color: const Color(0xFF2EA043)),
            ),
            child: Text(
              '$_rustPing • $loadText',
              style: const TextStyle(
                fontSize: 11.5,
                color: Color(0xFF7EE787),
                fontWeight: FontWeight.w500,
              ),
            ),
          ),
          const SizedBox(width: 12),
          Text(
            'Selected: $_selectedCount / ${_tracks.length} | Focused: ${_focusedIndex != null ? "#${_focusedIndex! + 1}" : "-"}',
            style: const TextStyle(
              fontSize: 12,
              color: Color(0xFFC9D1D9),
              fontFeatures: [FontFeature.tabularFigures()],
            ),
          ),
          const Spacer(),
          _toolbarButton('Top', () => _tableController.jumpToRow(0)),
          _toolbarButton('50k', () => _tableController.jumpToRow(49999)),
          _toolbarButton('End', () => _tableController.jumpToRow(99999)),
          _toolbarButton('Clear', _tableController.clearSelection),
          const SizedBox(width: 8),
          FilledButton.tonalIcon(
            onPressed: _pickFolderFallback,
            style: FilledButton.styleFrom(
              padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 0),
              minimumSize: const Size(0, 30),
              textStyle: const TextStyle(fontSize: 12),
            ),
            icon: const Icon(Icons.folder_open, size: 15),
            label: const Text('Pick Folder (Fallback)'),
          ),
          const SizedBox(width: 10),
          const Text(
            'Perf Overlay',
            style: TextStyle(fontSize: 12, color: Color(0xFFB1BAC4)),
          ),
          const SizedBox(width: 4),
          Transform.scale(
            scale: 0.78,
            child: Switch(
              value: widget.showPerfOverlay,
              onChanged: widget.onTogglePerfOverlay,
            ),
          ),
        ],
      ),
    );
  }

  Widget _toolbarButton(String label, VoidCallback onPressed) {
    return Padding(
      padding: const EdgeInsets.only(right: 4),
      child: OutlinedButton(
        onPressed: _tracks.isEmpty ? null : onPressed,
        style: OutlinedButton.styleFrom(
          padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 0),
          minimumSize: const Size(0, 28),
          side: const BorderSide(color: Color(0xFF30363D)),
          textStyle: const TextStyle(fontSize: 11.5),
        ),
        child: Text(label),
      ),
    );
  }

  Widget _buildSidebar() {
    return SizedBox(
      width: 280,
      child: Container(
        color: const Color(0xFF13171E),
        padding: const EdgeInsets.all(10),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            const Text(
              'WAYLAND FOLDER DnD PROBE',
              style: TextStyle(
                fontSize: 11,
                fontWeight: FontWeight.w700,
                letterSpacing: 0.7,
                color: Color(0xFF8B949E),
              ),
            ),
            const SizedBox(height: 8),
            _buildDesktopDropZone(),
            const SizedBox(height: 12),
            Row(
              children: [
                const Text(
                  'DROP EVENT LOG',
                  style: TextStyle(
                    fontSize: 11,
                    fontWeight: FontWeight.w700,
                    letterSpacing: 0.7,
                    color: Color(0xFF8B949E),
                  ),
                ),
                const Spacer(),
                if (_dropLogs.isNotEmpty)
                  TextButton(
                    onPressed: () => setState(_dropLogs.clear),
                    style: TextButton.styleFrom(
                      padding: const EdgeInsets.symmetric(horizontal: 6),
                      minimumSize: const Size(0, 22),
                      textStyle: const TextStyle(fontSize: 11),
                    ),
                    child: const Text('Clear'),
                  ),
              ],
            ),
            const SizedBox(height: 4),
            Expanded(
              child: Container(
                padding: const EdgeInsets.all(8),
                decoration: BoxDecoration(
                  color: const Color(0xFF0D1117),
                  borderRadius: BorderRadius.circular(6),
                  border: Border.all(color: const Color(0xFF262C36)),
                ),
                child: _dropLogs.isEmpty
                    ? const Text(
                        'Drag a folder from your file manager onto the OS Folder Drop Zone above.\n\n'
                        'Testing solo desktop_drop on Wayland (no super_drag_and_drop GTK hook conflict).',
                        style: TextStyle(
                          fontSize: 11.5,
                          color: Color(0xFF8B949E),
                          height: 1.35,
                        ),
                      )
                    : ListView.separated(
                        itemCount: _dropLogs.length,
                        separatorBuilder: (_, _) =>
                            const Divider(height: 10, color: Color(0xFF21262D)),
                        itemBuilder: (context, index) {
                          final entry = _dropLogs[index];
                          return SelectableText(
                            '[${entry.timestamp}] ${entry.source}\n'
                            '${entry.path}\n'
                            '→ ${entry.inspection}',
                            style: const TextStyle(
                              fontFamily: 'monospace',
                              fontSize: 11,
                              color: Color(0xFFE6EDF3),
                              height: 1.3,
                            ),
                          );
                        },
                      ),
              ),
            ),
          ],
        ),
      ),
    );
  }

  Widget _buildDesktopDropZone() {
    return dd.DropTarget(
      onDragEntered: (_) => setState(() => _desktopHovering = true),
      onDragExited: (_) => setState(() => _desktopHovering = false),
      onDragDone: (details) async {
        setState(() => _desktopHovering = false);
        if (details.files.isEmpty) {
          final raw = details.rawText?.trim();
          _recordRawPayload(
            'desktop_drop (empty files)',
            (raw == null || raw.isEmpty) ? '<empty payload>' : raw,
          );
          return;
        }
        for (final item in details.files) {
          final kind = FileSystemEntity.isDirectorySync(item.path)
              ? 'desktop_drop (dir)'
              : 'desktop_drop (file)';
          await _recordPath(kind, item.path);
        }
      },
      child: AnimatedContainer(
        duration: const Duration(milliseconds: 120),
        height: 130,
        padding: const EdgeInsets.all(12),
        decoration: BoxDecoration(
          color: _desktopHovering
              ? const Color(0xFFD2A8FF).withValues(alpha: 0.16)
              : const Color(0xFF181D25),
          borderRadius: BorderRadius.circular(8),
          border: Border.all(
            color: _desktopHovering
                ? const Color(0xFFD2A8FF)
                : const Color(0xFF30363D),
            width: _desktopHovering ? 2 : 1,
          ),
        ),
        child: Column(
          mainAxisAlignment: MainAxisAlignment.center,
          children: [
            Icon(
              Icons.drive_folder_upload_outlined,
              size: 26,
              color: _desktopHovering
                  ? const Color(0xFFD2A8FF)
                  : const Color(0xFF8B949E),
            ),
            const SizedBox(height: 8),
            Text(
              'OS Folder Drop Zone (desktop_drop)',
              textAlign: TextAlign.center,
              style: TextStyle(
                fontSize: 12.5,
                fontWeight: FontWeight.w600,
                color: _desktopHovering
                    ? const Color(0xFFD2A8FF)
                    : const Color(0xFFE6EDF3),
              ),
            ),
            const SizedBox(height: 2),
            const Text(
              'DropTarget(onDragDone)',
              style: TextStyle(fontSize: 11, color: Color(0xFF8B949E)),
            ),
          ],
        ),
      ),
    );
  }
}
