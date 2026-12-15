import 'package:file_selector/file_selector.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tagdeck/state/library_controller.dart';
import 'package:tagdeck/state/tagdeck_backend.dart';
import 'package:tagdeck/theme/tagdeck_theme.dart';

class IntegrationsDialog extends StatefulWidget {
  const IntegrationsDialog({
    super.key,
    required this.controller,
  });

  final LibraryController controller;

  @override
  State<IntegrationsDialog> createState() => _IntegrationsDialogState();
}

class _IntegrationsDialogState extends State<IntegrationsDialog> {
  late final TextEditingController _serverRootCtrl;
  late final TextEditingController _lmsUrlCtrl;
  late final TextEditingController _lmsUserCtrl;
  late final TextEditingController _lmsPassCtrl;
  late final TextEditingController _volumioUrlCtrl;
  late final TextEditingController _volumioUriPrefixCtrl;
  late final TextEditingController _discogsTokenCtrl;
  late final TextEditingController _acoustidKeyCtrl;
  late final TextEditingController _fpcalcPathCtrl;
  late final TextEditingController _ffmpegPathCtrl;

  late bool _lmsAutoRescan;
  late bool _volumioAutoRescan;
  late bool _keepLibraryOrganized;
  late CoverArtModeDto _coverArtMode;
  FpcalcStatusDto? _fpcalcStatus;
  int _fpcalcNonce = 0;
  FfmpegStatusDto? _ffmpegStatus;
  int _ffmpegNonce = 0;
  bool _testingLms = false;
  String? _lmsTestResult;
  bool _lmsTestOk = false;
  bool _testingVolumio = false;
  String? _volumioTestResult;
  bool _volumioTestOk = false;

  @override
  void initState() {
    super.initState();
    final c = widget.controller;
    _serverRootCtrl = TextEditingController(text: c.serverLibraryRoot ?? '');
    _lmsUrlCtrl = TextEditingController(text: c.lmsUrl ?? '');
    _lmsUserCtrl = TextEditingController(text: c.lmsUsername ?? '');
    _lmsPassCtrl = TextEditingController(text: c.lmsPassword ?? '');
    _volumioUrlCtrl = TextEditingController(text: c.volumioUrl ?? '');
    _volumioUriPrefixCtrl =
        TextEditingController(text: c.volumioUriPrefix ?? '');
    _discogsTokenCtrl = TextEditingController(text: c.discogsToken ?? '');
    _acoustidKeyCtrl = TextEditingController(text: c.acoustidApiKey ?? '');
    _fpcalcPathCtrl = TextEditingController(text: c.fpcalcPath ?? '');
    _ffmpegPathCtrl = TextEditingController(text: c.ffmpegPath ?? '');
    _lmsAutoRescan = c.lmsAutoRescan;
    _volumioAutoRescan = c.volumioAutoRescan;
    _keepLibraryOrganized = c.keepLibraryOrganized;
    _coverArtMode = c.defaultCoverArtMode;
    _refreshFpcalc();
    _refreshFfmpeg();
  }

  @override
  void dispose() {
    _serverRootCtrl.dispose();
    _lmsUrlCtrl.dispose();
    _lmsUserCtrl.dispose();
    _lmsPassCtrl.dispose();
    _volumioUrlCtrl.dispose();
    _volumioUriPrefixCtrl.dispose();
    _discogsTokenCtrl.dispose();
    _acoustidKeyCtrl.dispose();
    _fpcalcPathCtrl.dispose();
    _ffmpegPathCtrl.dispose();
    super.dispose();
  }

  Future<void> _refreshFpcalc() async {
    final nonce = ++_fpcalcNonce;
    try {
      final st = await widget.controller.backend.detectFpcalc(
        customPath: _fpcalcPathCtrl.text.trim().isEmpty
            ? null
            : _fpcalcPathCtrl.text.trim(),
      );
      if (mounted && nonce == _fpcalcNonce) {
        setState(() => _fpcalcStatus = st);
      }
    } catch (_) {}
  }

  Future<void> _refreshFfmpeg() async {
    final nonce = ++_ffmpegNonce;
    try {
      final st = await widget.controller.backend.detectFfmpeg(
        customPath: _ffmpegPathCtrl.text.trim().isEmpty
            ? null
            : _ffmpegPathCtrl.text.trim(),
      );
      if (mounted && nonce == _ffmpegNonce) {
        setState(() => _ffmpegStatus = st);
      }
    } catch (_) {}
  }

  LmsConfigDto _draftLmsConfig() => LmsConfigDto(
    baseUrl: _lmsUrlCtrl.text.trim(),
    username: _lmsUserCtrl.text.trim().isEmpty
        ? null
        : _lmsUserCtrl.text.trim(),
    password: _lmsPassCtrl.text.isEmpty ? null : _lmsPassCtrl.text,
  );

  Future<void> _testLmsConnection() async {
    setState(() {
      _testingLms = true;
      _lmsTestResult = null;
    });
    try {
      final st = await widget.controller.lmsPing(_draftLmsConfig());
      if (!mounted) return;
      setState(() {
        _lmsTestOk = true;
        _lmsTestResult =
            'Connected • LMS ${st.version ?? 'unknown'} • '
            '${st.totalSongs ?? 0} songs, ${st.totalAlbums ?? 0} albums'
            '${st.rescanning ? ' (rescanning)' : ''}';
      });
    } catch (e) {
      if (mounted) {
        setState(() {
          _lmsTestOk = false;
          _lmsTestResult = e.toString();
        });
      }
    } finally {
      if (mounted) setState(() => _testingLms = false);
    }
  }

  Future<void> _triggerManualRescan() async {
    setState(() {
      _testingLms = true;
      _lmsTestResult = null;
    });
    try {
      final msg = await widget.controller.lmsTriggerRescan(_draftLmsConfig());
      if (mounted) {
        setState(() {
          _lmsTestOk = true;
          _lmsTestResult = msg;
        });
      }
    } catch (e) {
      if (mounted) {
        setState(() {
          _lmsTestOk = false;
          _lmsTestResult = e.toString();
        });
      }
    } finally {
      if (mounted) setState(() => _testingLms = false);
    }
  }

  VolumioConfigDto _draftVolumioConfig() => VolumioConfigDto(
    baseUrl: _volumioUrlCtrl.text.trim(),
    uriPrefix: _volumioUriPrefixCtrl.text.trim().isEmpty
        ? null
        : _volumioUriPrefixCtrl.text.trim(),
  );

  Future<void> _testVolumioConnection() async {
    setState(() {
      _testingVolumio = true;
      _volumioTestResult = null;
    });
    try {
      final info = await widget.controller.volumioPing(_draftVolumioConfig());
      if (!mounted) return;
      final ver =
          (info.systemVersion != null && info.systemVersion!.trim().isNotEmpty)
              ? ' ${info.systemVersion!.trim()}'
              : '';
      final stats = (info.songs != null || info.albums != null)
          ? ' • ${info.songs ?? 0} songs, ${info.albums ?? 0} albums'
          : '';
      setState(() {
        _volumioTestOk = true;
        _volumioTestResult =
            'Connected • ${info.name ?? 'Volumio'}$ver$stats';
      });
    } catch (e) {
      if (mounted) {
        setState(() {
          _volumioTestOk = false;
          _volumioTestResult = e.toString();
        });
      }
    } finally {
      if (mounted) setState(() => _testingVolumio = false);
    }
  }

  Future<void> _triggerVolumioRescan(VolumioRescanModeDto mode) async {
    setState(() {
      _testingVolumio = true;
      _volumioTestResult = null;
    });
    try {
      final msg = await widget.controller.volumioTriggerRescan(
        _draftVolumioConfig(),
        mode: mode,
      );
      if (mounted) {
        setState(() {
          _volumioTestOk = true;
          _volumioTestResult = msg;
        });
      }
    } catch (e) {
      if (mounted) {
        setState(() {
          _volumioTestOk = false;
          _volumioTestResult = e.toString();
        });
      }
    } finally {
      if (mounted) setState(() => _testingVolumio = false);
    }
  }

  Future<void> _saveAndClose() async {
    try {
      await widget.controller.updateIntegrationsSettings(
        serverLibraryRoot: _serverRootCtrl.text,
        lmsUrl: _lmsUrlCtrl.text,
        lmsUsername: _lmsUserCtrl.text,
        lmsPassword: _lmsPassCtrl.text,
        lmsAutoRescan: _lmsAutoRescan,
        volumioUrl: _volumioUrlCtrl.text,
        volumioUriPrefix: _volumioUriPrefixCtrl.text,
        volumioAutoRescan: _volumioAutoRescan,
        discogsToken: _discogsTokenCtrl.text,
        acoustidApiKey: _acoustidKeyCtrl.text,
        fpcalcPath: _fpcalcPathCtrl.text,
        ffmpegPath: _ffmpegPathCtrl.text,
        keepLibraryOrganized: _keepLibraryOrganized,
        defaultCoverArtMode: _coverArtMode,
      );
      if (mounted) Navigator.of(context).pop(true);
    } catch (e) {
      if (mounted) {
        setState(() {
          _lmsTestOk = false;
          _lmsTestResult = e.toString();
        });
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final p = TagDeckPalette.of(context);
    final srvPreview = _serverRootCtrl.text.trim().isEmpty
        ? '/music'
        : _serverRootCtrl.text.trim().replaceAll('\\', '/').replaceFirst(
            RegExp(r'/+$'),
            '',
          );
    final rawVolPrefix = _volumioUriPrefixCtrl.text
        .trim()
        .replaceAll('\\', '/')
        .replaceAll(RegExp(r'^/+|/+$'), '');
    final volPreview = rawVolPrefix.isEmpty ? 'mnt/NAS/Music' : rawVolPrefix;

    return AlertDialog(
      backgroundColor: p.bgToolbar,
      title: Row(
        children: [
          Icon(Icons.tune, size: 18, color: p.accent),
          const SizedBox(width: 8),
          const Text(
            'Integrations & Server Settings',
            style: TextStyle(fontSize: 15, fontWeight: FontWeight.w600),
          ),
        ],
      ),
      content: SizedBox(
        width: 580,
        child: SingleChildScrollView(
          padding: const EdgeInsets.only(right: 14),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            mainAxisSize: MainAxisSize.min,
            children: [
              Text(
                'LYRION MUSIC SERVER (LMS) & PATH MAPPING',
                style: TextStyle(
                  fontSize: 10.5,
                  fontWeight: FontWeight.w700,
                  letterSpacing: 0.8,
                  color: p.textMuted,
                ),
              ),
              const SizedBox(height: 8),
              TextField(
                controller: _serverRootCtrl,
                decoration: const InputDecoration(
                  labelText: 'Server Library Root (for .m3u8 export)',
                  hintText: '/srv/music or /music',
                  isDense: true,
                ),
                onChanged: (_) => setState(() {}),
              ),
              const SizedBox(height: 4),
              Text(
                'Example POSIX .m3u8 path: $srvPreview/Artist/Album/01 - Track.flac',
                style: TextStyle(
                  fontFamily: 'monospace',
                  fontSize: 10.5,
                  color: p.textFaint,
                ),
              ),
              const SizedBox(height: 10),
              TextField(
                controller: _lmsUrlCtrl,
                decoration: const InputDecoration(
                  labelText: 'LMS Base URL',
                  hintText: 'http://lms.local:9000',
                  isDense: true,
                ),
              ),
              const SizedBox(height: 8),
              Row(
                children: [
                  Expanded(
                    child: TextField(
                      controller: _lmsUserCtrl,
                      decoration: const InputDecoration(
                        labelText: 'LMS Username (optional)',
                        isDense: true,
                      ),
                    ),
                  ),
                  const SizedBox(width: 8),
                  Expanded(
                    child: TextField(
                      controller: _lmsPassCtrl,
                      obscureText: true,
                      decoration: const InputDecoration(
                        labelText: 'LMS Password (optional)',
                        isDense: true,
                      ),
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 8),
              Row(
                children: [
                  OutlinedButton.icon(
                    key: const ValueKey('lms-test-btn'),
                    onPressed: _testingLms ? null : _testLmsConnection,
                    icon: const Icon(Icons.network_check, size: 15),
                    label: const Text('Test Connection'),
                  ),
                  const SizedBox(width: 8),
                  OutlinedButton.icon(
                    key: const ValueKey('lms-rescan-btn'),
                    onPressed: _testingLms ? null : _triggerManualRescan,
                    icon: const Icon(Icons.refresh, size: 15),
                    label: const Text('Rescan LMS Now'),
                  ),
                ],
              ),
              if (_lmsTestResult != null) ...[
                const SizedBox(height: 6),
                Text(
                  _lmsTestResult!,
                  style: TextStyle(
                    fontSize: 11.5,
                    color: _lmsTestOk ? p.success : p.danger,
                  ),
                ),
              ],
              SwitchListTile(
                contentPadding: EdgeInsets.zero,
                dense: true,
                title: const Text(
                  'Auto-rescan LMS after committing tag/move batches',
                  style: TextStyle(fontSize: 12.5),
                ),
                value: _lmsAutoRescan,
                onChanged: (v) => setState(() => _lmsAutoRescan = v),
              ),
              Divider(height: 20, color: p.border),
              Text(
                'VOLUMIO',
                style: TextStyle(
                  fontSize: 10.5,
                  fontWeight: FontWeight.w700,
                  letterSpacing: 0.8,
                  color: p.textMuted,
                ),
              ),
              const SizedBox(height: 8),
              TextField(
                key: const ValueKey('volumio-url-field'),
                controller: _volumioUrlCtrl,
                decoration: const InputDecoration(
                  labelText: 'Volumio Base URL',
                  hintText: 'http://volumio.local',
                  isDense: true,
                ),
              ),
              const SizedBox(height: 8),
              TextField(
                key: const ValueKey('volumio-uri-prefix-field'),
                controller: _volumioUriPrefixCtrl,
                decoration: const InputDecoration(
                  labelText: 'Volumio URI Prefix (for .json playlist export)',
                  hintText: 'mnt/NAS/Music',
                  isDense: true,
                ),
                onChanged: (_) => setState(() {}),
              ),
              const SizedBox(height: 4),
              Text(
                'Example Volumio URI: $volPreview/Artist/Album/01 - Track.flac',
                style: TextStyle(
                  fontFamily: 'monospace',
                  fontSize: 10.5,
                  color: p.textFaint,
                ),
              ),
              const SizedBox(height: 8),
              Wrap(
                spacing: 8,
                runSpacing: 8,
                children: [
                  OutlinedButton.icon(
                    key: const ValueKey('volumio-test-btn'),
                    onPressed: _testingVolumio ? null : _testVolumioConnection,
                    icon: const Icon(Icons.network_check, size: 15),
                    label: const Text('Test Connection'),
                  ),
                  OutlinedButton.icon(
                    key: const ValueKey('volumio-update-btn'),
                    onPressed: _testingVolumio
                        ? null
                        : () => _triggerVolumioRescan(
                              VolumioRescanModeDto.updateDb,
                            ),
                    icon: const Icon(Icons.update, size: 15),
                    label: const Text('Update Library'),
                  ),
                  OutlinedButton.icon(
                    key: const ValueKey('volumio-rescan-btn'),
                    onPressed: _testingVolumio
                        ? null
                        : () => _triggerVolumioRescan(
                              VolumioRescanModeDto.rescanDb,
                            ),
                    icon: const Icon(Icons.refresh, size: 15),
                    label: const Text('Full Rescan'),
                  ),
                ],
              ),
              if (_volumioTestResult != null) ...[
                const SizedBox(height: 6),
                Text(
                  _volumioTestResult!,
                  style: TextStyle(
                    fontSize: 11.5,
                    color: _volumioTestOk ? p.success : p.danger,
                  ),
                ),
              ],
              SwitchListTile(
                key: const ValueKey('volumio-auto-rescan-switch'),
                contentPadding: EdgeInsets.zero,
                dense: true,
                title: const Text(
                  'Auto-update Volumio after saving tags',
                  style: TextStyle(fontSize: 12.5),
                ),
                value: _volumioAutoRescan,
                onChanged: (v) => setState(() => _volumioAutoRescan = v),
              ),
              Divider(height: 20, color: p.border),
              Text(
                'CLOUD TAGGING & COVER ART',
                style: TextStyle(
                  fontSize: 10.5,
                  fontWeight: FontWeight.w700,
                  letterSpacing: 0.8,
                  color: p.textMuted,
                ),
              ),
              const SizedBox(height: 8),
              TextField(
                controller: _discogsTokenCtrl,
                obscureText: true,
                decoration: const InputDecoration(
                  labelText: 'Discogs Personal Access Token (optional)',
                  isDense: true,
                ),
              ),
              const SizedBox(height: 8),
              TextField(
                controller: _acoustidKeyCtrl,
                obscureText: true,
                decoration: const InputDecoration(
                  labelText: 'AcoustID Client API Key (optional)',
                  isDense: true,
                ),
              ),
              const SizedBox(height: 8),
              Row(
                children: [
                  Expanded(
                    child: TextField(
                      controller: _fpcalcPathCtrl,
                      decoration: const InputDecoration(
                        labelText: 'fpcalc Binary Path (auto-detected if blank)',
                        isDense: true,
                      ),
                      onChanged: (_) => _refreshFpcalc(),
                    ),
                  ),
                  const SizedBox(width: 8),
                  OutlinedButton(
                    onPressed: () async {
                      final f = await openFile();
                      if (f != null) {
                        _fpcalcPathCtrl.text = f.path;
                        await _refreshFpcalc();
                      }
                    },
                    child: const Text('Browse...'),
                  ),
                ],
              ),
              if (_fpcalcStatus != null) ...[
                const SizedBox(height: 4),
                Text(
                  _fpcalcStatus!.available
                      ? 'Detected: ${_fpcalcStatus!.resolvedPath} (${_fpcalcStatus!.version ?? ''})'
                      : _fpcalcStatus!.message,
                  style: TextStyle(
                    fontSize: 11,
                    color: _fpcalcStatus!.available ? p.success : p.amber,
                  ),
                ),
              ],
              const SizedBox(height: 8),
              Row(
                children: [
                  Expanded(
                    child: TextField(
                      key: const ValueKey('ffmpeg-path-field'),
                      controller: _ffmpegPathCtrl,
                      decoration: const InputDecoration(
                        labelText:
                            'ffmpeg Binary Path (CUE splitting; auto-detected if blank)',
                        isDense: true,
                      ),
                      onChanged: (_) => _refreshFfmpeg(),
                    ),
                  ),
                  const SizedBox(width: 8),
                  OutlinedButton(
                    key: const ValueKey('ffmpeg-browse-btn'),
                    onPressed: () async {
                      final f = await openFile();
                      if (f != null) {
                        _ffmpegPathCtrl.text = f.path;
                        await _refreshFfmpeg();
                      }
                    },
                    child: const Text('Browse...'),
                  ),
                ],
              ),
              if (_ffmpegStatus != null) ...[
                const SizedBox(height: 4),
                Text(
                  _ffmpegStatus!.available
                      ? 'Detected: ${_ffmpegStatus!.resolvedPath} (${_ffmpegStatus!.version ?? ''})'
                      : _ffmpegStatus!.message,
                  style: TextStyle(
                    fontSize: 11,
                    color: _ffmpegStatus!.available ? p.success : p.amber,
                  ),
                ),
              ],
              const SizedBox(height: 10),
              Wrap(
                spacing: 10,
                runSpacing: 8,
                crossAxisAlignment: WrapCrossAlignment.center,
                children: [
                  const Text(
                    'Default Cover Art Target:',
                    style: TextStyle(fontSize: 12),
                  ),
                  ChoiceChip(
                    label: const Text('front.jpg'),
                    selected: _coverArtMode == CoverArtModeDto.sidecarFrontFile,
                    onSelected: (_) => setState(
                      () => _coverArtMode = CoverArtModeDto.sidecarFrontFile,
                    ),
                  ),
                  ChoiceChip(
                    label: const Text('Embed'),
                    selected: _coverArtMode == CoverArtModeDto.embedInAudio,
                    onSelected: (_) => setState(
                      () => _coverArtMode = CoverArtModeDto.embedInAudio,
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 12),
              Divider(height: 1, color: p.border),
              const SizedBox(height: 8),
              SwitchListTile(
                key: const ValueKey('keep-library-organized-switch'),
                contentPadding: EdgeInsets.zero,
                dense: true,
                title: const Text(
                  'Keep library folder organized (auto-rename on tag edits)',
                  style: TextStyle(fontSize: 12),
                ),
                subtitle: Text(
                  'When enabled, editing Artist, Album, Title, or Track/Disc # also previews renaming the folder and file in the same Undo Journal batch.',
                  style: TextStyle(fontSize: 11, color: p.textMuted),
                ),
                value: _keepLibraryOrganized,
                onChanged: (v) => setState(() => _keepLibraryOrganized = v),
              ),
            ],
          ),
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(false),
          child: const Text('Cancel'),
        ),
        FilledButton(
          key: const ValueKey('integrations-save-btn'),
          onPressed: _saveAndClose,
          child: const Text('Save'),
        ),
      ],
    );
  }
}
