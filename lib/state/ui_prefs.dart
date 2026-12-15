import 'dart:convert';
import 'dart:io';

import 'package:material_ui/material_ui.dart';
import 'package:tagdeck/state/tagdeck_backend.dart';

double defaultPaneWidthFor(BrowserDimensionDto dim) {
  return switch (dim) {
    BrowserDimensionDto.year || BrowserDimensionDto.format => 110.0,
    BrowserDimensionDto.audioSpec => 140.0,
    _ => 230.0,
  };
}

class UiPrefs {
  UiPrefs({
    this.lastLibraryRoot,
    List<BrowserDimensionDto>? browserDimensions,
    List<double>? browserPaneWidths,
    this.browserHeight = 240.0,
    this.browserSideWidth = 340.0,
    this.sidebarWidth = 240.0,
    this.inspectorWidth = 320.0,
    this.browserOnSide = false,
    this.showBrowser = true,
    this.showInspector = true,
    this.themeMode = ThemeMode.dark,
    this.stagingWatchFolder,
    this.watchFolderAutoPoll = false,
    this.serverLibraryRoot,
    this.lmsUrl,
    this.lmsUsername,
    this.lmsPassword,
    this.lmsAutoRescan = false,
    this.volumioUrl,
    this.volumioUriPrefix,
    this.volumioAutoRescan = false,
    this.discogsToken,
    this.acoustidApiKey,
    this.fpcalcPath,
    this.ffmpegPath,
    this.keepLibraryOrganized = false,
    this.importMoveFiles = false,
    this.defaultCoverArtMode = CoverArtModeDto.sidecarFrontFile,
  }) : browserDimensions =
           browserDimensions ??
           <BrowserDimensionDto>[
             BrowserDimensionDto.genre,
             BrowserDimensionDto.artist,
             BrowserDimensionDto.album,
           ],
       browserPaneWidths =
           browserPaneWidths ??
           (browserDimensions ??
                   <BrowserDimensionDto>[
                     BrowserDimensionDto.genre,
                     BrowserDimensionDto.artist,
                     BrowserDimensionDto.album,
                   ])
               .map(defaultPaneWidthFor)
               .toList();

  final String? lastLibraryRoot;
  final List<BrowserDimensionDto> browserDimensions;
  final List<double> browserPaneWidths;
  final double browserHeight;
  final double browserSideWidth;
  final double sidebarWidth;
  final double inspectorWidth;
  final bool browserOnSide;
  final bool showBrowser;
  final bool showInspector;
  final ThemeMode themeMode;
  final String? stagingWatchFolder;
  final bool watchFolderAutoPoll;
  final String? serverLibraryRoot;
  final String? lmsUrl;
  final String? lmsUsername;
  final String? lmsPassword;
  final bool lmsAutoRescan;
  final String? volumioUrl;
  final String? volumioUriPrefix;
  final bool volumioAutoRescan;
  final String? discogsToken;
  final String? acoustidApiKey;
  final String? fpcalcPath;
  final String? ffmpegPath;
  final bool keepLibraryOrganized;
  final bool importMoveFiles;
  final CoverArtModeDto defaultCoverArtMode;

  Map<String, dynamic> toJson() => <String, dynamic>{
    'lastLibraryRoot': lastLibraryRoot,
    'browserDimensions': browserDimensions.map((d) => d.name).toList(),
    'browserPaneWidths': browserPaneWidths,
    'browserHeight': browserHeight,
    'browserSideWidth': browserSideWidth,
    'sidebarWidth': sidebarWidth,
    'inspectorWidth': inspectorWidth,
    'browserOnSide': browserOnSide,
    'showBrowser': showBrowser,
    'showInspector': showInspector,
    'themeMode': themeMode.name,
    'stagingWatchFolder': stagingWatchFolder,
    'watchFolderAutoPoll': watchFolderAutoPoll,
    'serverLibraryRoot': serverLibraryRoot,
    'lmsUrl': lmsUrl,
    'lmsUsername': lmsUsername,
    'lmsPassword': lmsPassword,
    'lmsAutoRescan': lmsAutoRescan,
    'volumioUrl': volumioUrl,
    'volumioUriPrefix': volumioUriPrefix,
    'volumioAutoRescan': volumioAutoRescan,
    'discogsToken': discogsToken,
    'acoustidApiKey': acoustidApiKey,
    'fpcalcPath': fpcalcPath,
    'ffmpegPath': ffmpegPath,
    'keepLibraryOrganized': keepLibraryOrganized,
    'importMoveFiles': importMoveFiles,
    'defaultCoverArtMode': defaultCoverArtMode.name,
  };

  factory UiPrefs.fromJson(Map<String, dynamic> json) {
    final dimByName = <String, BrowserDimensionDto>{
      for (final d in BrowserDimensionDto.values) d.name: d,
    };

    final dims = <BrowserDimensionDto>[];
    final seenDims = <BrowserDimensionDto>{};
    final rawDims = json['browserDimensions'];
    if (rawDims is List) {
      for (final entry in rawDims) {
        if (dims.length >= 8) break;
        final d = dimByName[entry?.toString()];
        if (d != null && seenDims.add(d)) {
          dims.add(d);
        }
      }
    }
    if (dims.isEmpty) {
      dims.addAll(const <BrowserDimensionDto>[
        BrowserDimensionDto.genre,
        BrowserDimensionDto.artist,
        BrowserDimensionDto.album,
      ]);
    }

    final widths = <double>[];
    final rawWidths = json['browserPaneWidths'];
    for (var i = 0; i < dims.length; i++) {
      double w = defaultPaneWidthFor(dims[i]);
      if (rawWidths is List && i < rawWidths.length && rawWidths[i] is num) {
        w = (rawWidths[i] as num).toDouble().clamp(110.0, 520.0);
      }
      widths.add(w);
    }

    double numOr(String key, double fallback, double min, double max) {
      final v = json[key];
      if (v is num) return v.toDouble().clamp(min, max);
      return fallback;
    }

    bool boolOr(String key, bool fallback) {
      final v = json[key];
      return v is bool ? v : fallback;
    }

    final rawRoot = json['lastLibraryRoot'];
    final lastRoot = (rawRoot is String && rawRoot.trim().isNotEmpty)
        ? rawRoot
        : null;

    final rawTheme = json['themeMode']?.toString();
    final themeMode = switch (rawTheme) {
      'light' => ThemeMode.light,
      'system' => ThemeMode.system,
      _ => ThemeMode.dark,
    };

    final rawWatch = json['stagingWatchFolder'];
    final stagingWatchFolder =
        (rawWatch is String && rawWatch.trim().isNotEmpty)
            ? rawWatch.trim()
            : null;

    String? optStr(String key) {
      final raw = json[key];
      if (raw is String && raw.trim().isNotEmpty) return raw.trim();
      return null;
    }

    final rawCoverMode = json['defaultCoverArtMode']?.toString();
    final defaultCoverArtMode = rawCoverMode == CoverArtModeDto.embedInAudio.name
        ? CoverArtModeDto.embedInAudio
        : CoverArtModeDto.sidecarFrontFile;

    return UiPrefs(
      lastLibraryRoot: lastRoot,
      browserDimensions: dims,
      browserPaneWidths: widths,
      browserHeight: numOr('browserHeight', 240.0, 120.0, 560.0),
      browserSideWidth: numOr('browserSideWidth', 340.0, 220.0, 640.0),
      sidebarWidth: numOr('sidebarWidth', 240.0, 180.0, 380.0),
      inspectorWidth: numOr('inspectorWidth', 320.0, 260.0, 520.0),
      browserOnSide: boolOr('browserOnSide', false),
      showBrowser: boolOr('showBrowser', true),
      showInspector: boolOr('showInspector', true),
      themeMode: themeMode,
      stagingWatchFolder: stagingWatchFolder,
      watchFolderAutoPoll: boolOr('watchFolderAutoPoll', false),
      serverLibraryRoot: optStr('serverLibraryRoot'),
      lmsUrl: optStr('lmsUrl'),
      lmsUsername: optStr('lmsUsername'),
      lmsPassword: optStr('lmsPassword'),
      lmsAutoRescan: boolOr('lmsAutoRescan', false),
      volumioUrl: optStr('volumioUrl'),
      volumioUriPrefix: optStr('volumioUriPrefix'),
      volumioAutoRescan: boolOr('volumioAutoRescan', false),
      discogsToken: optStr('discogsToken'),
      acoustidApiKey: optStr('acoustidApiKey'),
      fpcalcPath: optStr('fpcalcPath'),
      ffmpegPath: optStr('ffmpegPath'),
      keepLibraryOrganized: boolOr('keepLibraryOrganized', false),
      importMoveFiles: boolOr('importMoveFiles', false),
      defaultCoverArtMode: defaultCoverArtMode,
    );
  }
}

/// Resolves the UI preferences file strictly in the same OS user app-data
/// directory as the SQLite index (never on SMB/NAS shares).
String resolveUiPrefsPath({
  Map<String, String>? environment,
  bool? isWindows,
  bool? isMacOS,
}) {
  final dbPath = resolveLocalDbPath(
    environment: environment,
    isWindows: isWindows,
    isMacOS: isMacOS,
  );
  final sep = dbPath.contains('\\') ? '\\' : '/';
  final lastSep = dbPath.lastIndexOf(sep);
  final dir = lastSep >= 0 ? dbPath.substring(0, lastSep) : '.';
  return '$dir${sep}ui_prefs.json';
}

UiPrefs loadUiPrefsSync(String path) {
  try {
    final file = File(path);
    if (!file.existsSync()) return UiPrefs();
    final decoded = jsonDecode(file.readAsStringSync());
    if (decoded is Map<String, dynamic>) {
      return UiPrefs.fromJson(decoded);
    }
  } catch (_) {}
  return UiPrefs();
}

void saveUiPrefsSync(String path, UiPrefs prefs) {
  try {
    final file = File(path);
    file.parent.createSync(recursive: true);
    final tmp = File('$path.tmp');
    tmp.writeAsStringSync(jsonEncode(prefs.toJson()));
    tmp.renameSync(path);
    if (!Platform.isWindows) {
      try {
        Process.runSync('chmod', <String>['600', path]);
      } catch (_) {}
    }
  } catch (_) {}
}
