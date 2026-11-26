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
  late final TextEditingController _discogsTokenCtrl;
  late final TextEditingController _acoustidKeyCtrl;
  late final TextEditingController _fpcalcPathCtrl;

  late bool _lmsAutoRescan;
  late CoverArtModeDto _coverArtMode;
  FpcalcStatusDto? _fpcalcStatus;
  int _fpcalcNonce = 0;
  bool _testingLms = false;
  String? _lmsTestResult;
  bool _lmsTestOk = false;

  @override
  void initState() {
    super.initState();
    final c = widget.controller;
    _serverRootCtrl = TextEditingController(text: c.serverLibraryRoot ?? '');
    _lmsUrlCtrl = TextEditingController(text: c.lmsUrl ?? '');
    _lmsUserCtrl = TextEditingController(text: c.lmsUsername ?? '');
    _lmsPassCtrl = TextEditingController(text: c.lmsPassword ?? '');
    _discogsTokenCtrl = TextEditingController(text: c.discogsToken ?? '');
    _acoustidKeyCtrl = TextEditingController(text: c.acoustidApiKey ?? '');
    _fpcalcPathCtrl = TextEditingController(text: c.fpcalcPath ?? '');
    _lmsAutoRescan = c.lmsAutoRescan;
    _coverArtMode = c.defaultCoverArtMode;
    _refreshFpcalc();
  }

  @override
  void dispose() {
    _serverRootCtrl.dispose();
    _lmsUrlCtrl.dispose();
    _lmsUserCtrl.dispose();
    _lmsPassCtrl.dispose();
    _discogsTokenCtrl.dispose();
    _acoustidKeyCtrl.dispose();
    _fpcalcPathCtrl.dispose();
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

  Future<void> _saveAndClose() async {
    try {
      await widget.controller.updateIntegrationsSettings(
        serverLibraryRoot: _serverRootCtrl.text,
        lmsUrl: _lmsUrlCtrl.text,
        lmsUsername: _lmsUserCtrl.text,
        lmsPassword: _lmsPassCtrl.text,
        lmsAutoRescan: _lmsAutoRescan,
        discogsToken: _discogsTokenCtrl.text,
        acoustidApiKey: _acoustidKeyCtrl.text,
        fpcalcPath: _fpcalcPathCtrl.text,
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

    return AlertDialog(
      backgroundColor: p.bgToolbar,
      title: Row(
        children: [
          Icon(Icons.tune, size: 18, color: p.accent),
          const SizedBox(width: 8),
          const Text(
            'Cloud Tagging & LMS Settings',
            style: TextStyle(fontSize: 15, fontWeight: FontWeight.w600),
          ),
        ],
      ),
      content: SizedBox(
        width: 580,
        child: SingleChildScrollView(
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
