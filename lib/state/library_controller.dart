import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tagdeck/state/inspector_model.dart';
import 'package:tagdeck/state/tagdeck_backend.dart';
import 'package:tagdeck/state/ui_prefs.dart';
import 'package:tagdeck/utils/formatters.dart';

enum LibraryViewSource {
  allTracks,
  staging,
  duplicatesQuarantine,
  playlist,
  hygiene,
}

enum BrowserPresetMode {
  standard,
  classical,
  archival,
  custom,
}

String browserDimensionLabel(BrowserDimensionDto dim) {
  return switch (dim) {
    BrowserDimensionDto.genre => 'Genre',
    BrowserDimensionDto.artist => 'Artist',
    BrowserDimensionDto.albumArtist => 'Album Artist',
    BrowserDimensionDto.composer => 'Composer',
    BrowserDimensionDto.conductor => 'Conductor',
    BrowserDimensionDto.performer => 'Performer',
    BrowserDimensionDto.orchestra => 'Orchestra',
    BrowserDimensionDto.work => 'Work',
    BrowserDimensionDto.album => 'Album',
    BrowserDimensionDto.discSubtitle => 'Disc Subtitle',
    BrowserDimensionDto.grouping => 'Grouping',
    BrowserDimensionDto.year => 'Year',
    BrowserDimensionDto.format => 'Format',
    BrowserDimensionDto.audioSpec => 'Audio Spec',
    BrowserDimensionDto.label => 'Label',
    BrowserDimensionDto.catalogNumber => 'Catalog #',
    BrowserDimensionDto.topFolder => 'Top Folder',
  };
}

String hygieneIssueLabel(HygieneIssueKindDto kind) {
  return switch (kind) {
    HygieneIssueKindDto.leadingTrailingWhitespace => 'Leading/Trailing Spaces',
    HygieneIssueKindDto.doubleSpaces => 'Double Spaces',
    HygieneIssueKindDto.duplicateArtistVariants => 'Artist Name Variants',
    HygieneIssueKindDto.sameAlbumDuplicates => 'Same-Album Duplicates',
    HygieneIssueKindDto.crossAlbumDuplicates => 'Cross-Album Duplicates',
    HygieneIssueKindDto.missingTitle => 'Missing Title',
    HygieneIssueKindDto.missingArtist => 'Missing Artist',
    HygieneIssueKindDto.missingGenre => 'Missing Genre',
    HygieneIssueKindDto.missingTrackNumber => 'Missing Track #',
    HygieneIssueKindDto.missingYear => 'Missing Year',
  };
}

class LibraryController extends ChangeNotifier {
  static const int maxBrowserPanes = 8;

  static const List<BrowserDimensionDto> standardPreset = <BrowserDimensionDto>[
    BrowserDimensionDto.genre,
    BrowserDimensionDto.artist,
    BrowserDimensionDto.album,
  ];

  static const List<BrowserDimensionDto> classicalPreset =
      <BrowserDimensionDto>[
    BrowserDimensionDto.composer,
    BrowserDimensionDto.conductor,
    BrowserDimensionDto.orchestra,
    BrowserDimensionDto.album,
    BrowserDimensionDto.discSubtitle,
  ];

  static const List<BrowserDimensionDto> archivalPreset =
      <BrowserDimensionDto>[
    BrowserDimensionDto.topFolder,
    BrowserDimensionDto.format,
    BrowserDimensionDto.genre,
    BrowserDimensionDto.artist,
    BrowserDimensionDto.album,
  ];

  LibraryController({
    required this.backend,
    String Function()? dbPathResolver,
    this.prefsPathResolver,
  }) : _dbPathResolver = dbPathResolver ?? resolveLocalDbPath {
    final path = prefsPathResolver?.call();
    if (path != null) {
      final prefs = loadUiPrefsSync(path);
      lastLibraryRoot = prefs.lastLibraryRoot;
      showBrowser = prefs.showBrowser;
      browserOnSide = prefs.browserOnSide;
      showInspector = prefs.showInspector;
      browserHeight = prefs.browserHeight;
      browserSideWidth = prefs.browserSideWidth;
      sidebarWidth = prefs.sidebarWidth;
      inspectorWidth = prefs.inspectorWidth;
      themeMode = prefs.themeMode;
      stagingWatchFolder = prefs.stagingWatchFolder;
      watchFolderAutoPoll = prefs.watchFolderAutoPoll;
      serverLibraryRoot = prefs.serverLibraryRoot;
      lmsUrl = prefs.lmsUrl;
      lmsUsername = prefs.lmsUsername;
      lmsPassword = prefs.lmsPassword;
      lmsAutoRescan = prefs.lmsAutoRescan;
      volumioUrl = prefs.volumioUrl;
      volumioUriPrefix = prefs.volumioUriPrefix;
      volumioAutoRescan = prefs.volumioAutoRescan;
      discogsToken = prefs.discogsToken;
      acoustidApiKey = prefs.acoustidApiKey;
      fpcalcPath = prefs.fpcalcPath;
      ffmpegPath = prefs.ffmpegPath;
      keepLibraryOrganized = prefs.keepLibraryOrganized;
      importMoveFiles = prefs.importMoveFiles;
      defaultCoverArtMode = prefs.defaultCoverArtMode;
      backend.setKeepLibraryOrganized(enabled: keepLibraryOrganized);
      _resetPanes(prefs.browserDimensions, widths: prefs.browserPaneWidths);
    } else {
      _resetPanes(standardPreset);
    }
  }

  BrowserPresetMode get activeBrowserPreset {
    if (listEquals(browserDimensions, standardPreset)) {
      return BrowserPresetMode.standard;
    }
    if (listEquals(browserDimensions, classicalPreset)) {
      return BrowserPresetMode.classical;
    }
    if (listEquals(browserDimensions, archivalPreset)) {
      return BrowserPresetMode.archival;
    }
    return BrowserPresetMode.custom;
  }

  final TagDeckBackend backend;
  final String Function() _dbPathResolver;
  final String? Function()? prefsPathResolver;

  Timer? _searchDebounce;
  Timer? _watchTimer;
  int _refreshNonce = 0;
  int _coverArtNonce = 0;
  bool _disposed = false;

  LibraryStatusDto? status;
  ScanReportDto? lastScanReport;
  ScanProgressDto? liveScanProgress;
  HygieneSummaryDto? hygieneSummary;
  bool isScanning = false;
  bool isIngesting = false;
  bool isLoading = false;
  String? errorMessage;
  String? statusBanner;
  String? lastLibraryRoot;
  String? stagingWatchFolder;
  bool watchFolderAutoPoll = false;

  // Phase 4: Cloud, LMS & Volumio integrations
  String? serverLibraryRoot;
  String? lmsUrl;
  String? lmsUsername;
  String? lmsPassword;
  bool lmsAutoRescan = false;
  String? volumioUrl;
  String? volumioUriPrefix;
  bool volumioAutoRescan = false;
  String? discogsToken;
  String? acoustidApiKey;
  String? fpcalcPath;
  String? ffmpegPath;
  bool keepLibraryOrganized = false;
  bool importMoveFiles = false;
  CoverArtModeDto defaultCoverArtMode = CoverArtModeDto.sidecarFrontFile;
  TrackCoverArtDto? selectedTrackCoverArt;
  int? _loadedCoverArtTrackId;

  // Sidebar navigation
  LibraryViewSource viewSource = LibraryViewSource.allTracks;
  int? activePlaylistId;
  final Set<int> activePlaylistIds = <int>{};
  int? _playlistSelectionAnchorId;
  HygieneIssueKindDto? activeHygieneIssue;
  List<PlaylistDto> playlists = const <PlaylistDto>[];

  // Pane & Column Browser state
  bool showBrowser = true;
  bool browserOnSide = false;
  ThemeMode themeMode = ThemeMode.dark;
  double browserHeight = 240.0;
  double browserSideWidth = 340.0;
  double sidebarWidth = 240.0;
  double inspectorWidth = 320.0;
  List<BrowserDimensionDto> browserDimensions = <BrowserDimensionDto>[];
  List<double> browserPaneWidths = <double>[];
  List<Set<String>> paneSelections = <Set<String>>[];
  List<List<BrowserBucketDto>> paneBuckets = <List<BrowserBucketDto>>[];

  // Swinsian/iTunes-style autocomplete cache per dimension
  final Map<BrowserDimensionDto, List<String>> _autocompleteCache =
      <BrowserDimensionDto, List<String>>{};
  final Set<BrowserDimensionDto> _autocompleteInFlight =
      <BrowserDimensionDto>{};

  void clearAutocompleteCache() {
    _autocompleteCache.clear();
    _autocompleteInFlight.clear();
  }

  List<String> cachedAutocompleteSuggestions(BrowserDimensionDto dim) {
    return _autocompleteCache[dim] ?? const <String>[];
  }

  Future<List<String>> prefetchAutocomplete(BrowserDimensionDto dim) async {
    final existing = _autocompleteCache[dim];
    if (existing != null) return existing;
    if (status == null || _autocompleteInFlight.contains(dim)) {
      return const <String>[];
    }
    _autocompleteInFlight.add(dim);
    try {
      final buckets = await backend.queryBrowserPane(
        target: dim,
        upstreamFilters: const <BrowserFilterDto>[],
        includeStaging: true,
      );
      final seen = <String>{};
      final values = <String>[];
      for (final b in buckets) {
        final v = b.value.trim();
        if (v.isEmpty || v == '\x01COMPILATIONS') continue;
        if (seen.add(v)) {
          values.add(v);
        }
      }
      _autocompleteCache[dim] = values;
      notifyListeners();
      return values;
    } catch (_) {
      return const <String>[];
    } finally {
      _autocompleteInFlight.remove(dim);
    }
  }

  // Inspector & Journal state
  bool showInspector = true;
  String? lastCommittedBatchId;
  List<JournalBatchSummaryDto> recentBatches = const <JournalBatchSummaryDto>[];

  // Search & Sort
  String _searchQuery = '';
  String get searchQuery => _searchQuery;
  TrackSortFieldDto sortBy = TrackSortFieldDto.relPath;
  SortDirectionDto sortDir = SortDirectionDto.asc;

  // Track rows & selection
  int totalTrackCount = 0;
  List<TrackRowDto> tracks = const <TrackRowDto>[];
  List<TrackRowDto> selectedTracks = const <TrackRowDto>[];
  int? focusedTrackIndex;
  late InspectorDraft inspectorDraft = InspectorDraft(const <TrackRowDto>[]);

  bool get hasOpenLibrary => status != null;

  bool get isViewingStagingPlaylist =>
      viewSource == LibraryViewSource.playlist &&
      activePlaylistIds.isNotEmpty &&
      playlists.any((p) => activePlaylistIds.contains(p.id) && p.isStaging);

  TrackRowDto? get primarySelectedTrack =>
      selectedTracks.isNotEmpty ? selectedTracks.first : null;

  @override
  void notifyListeners() {
    if (!_disposed) {
      super.notifyListeners();
    }
  }

  @override
  void dispose() {
    _disposed = true;
    _searchDebounce?.cancel();
    _watchTimer?.cancel();
    super.dispose();
  }

  void _syncWatchTimer() {
    _watchTimer?.cancel();
    _watchTimer = null;
    if (watchFolderAutoPoll &&
        stagingWatchFolder != null &&
        hasOpenLibrary &&
        !_disposed) {
      _watchTimer = Timer.periodic(
        const Duration(seconds: 10),
        (_) {
          if (!isIngesting && !isScanning) {
            checkWatchFolder(silentIfEmpty: true);
          }
        },
      );
    }
  }

  void savePrefs() {
    final path = prefsPathResolver?.call();
    if (path == null) return;
    saveUiPrefsSync(
      path,
      UiPrefs(
        lastLibraryRoot: lastLibraryRoot,
        browserDimensions: browserDimensions,
        browserPaneWidths: browserPaneWidths,
        browserHeight: browserHeight,
        browserSideWidth: browserSideWidth,
        sidebarWidth: sidebarWidth,
        inspectorWidth: inspectorWidth,
        browserOnSide: browserOnSide,
        showBrowser: showBrowser,
        showInspector: showInspector,
        themeMode: themeMode,
        stagingWatchFolder: stagingWatchFolder,
        watchFolderAutoPoll: watchFolderAutoPoll,
        serverLibraryRoot: serverLibraryRoot,
        lmsUrl: lmsUrl,
        lmsUsername: lmsUsername,
        lmsPassword: lmsPassword,
        lmsAutoRescan: lmsAutoRescan,
        volumioUrl: volumioUrl,
        volumioUriPrefix: volumioUriPrefix,
        volumioAutoRescan: volumioAutoRescan,
        discogsToken: discogsToken,
        acoustidApiKey: acoustidApiKey,
        fpcalcPath: fpcalcPath,
        ffmpegPath: ffmpegPath,
        keepLibraryOrganized: keepLibraryOrganized,
        importMoveFiles: importMoveFiles,
        defaultCoverArtMode: defaultCoverArtMode,
      ),
    );
  }

  void setThemeMode(ThemeMode mode) {
    if (themeMode == mode) return;
    themeMode = mode;
    savePrefs();
    notifyListeners();
  }

  void cycleThemeMode() {
    final next = switch (themeMode) {
      ThemeMode.dark => ThemeMode.light,
      ThemeMode.light => ThemeMode.system,
      ThemeMode.system => ThemeMode.dark,
    };
    setThemeMode(next);
  }

  void _resetPanes(List<BrowserDimensionDto> dims, {List<double>? widths}) {
    browserDimensions = List<BrowserDimensionDto>.from(dims);
    browserPaneWidths = List<double>.generate(
      browserDimensions.length,
      (i) => (widths != null && i < widths.length)
          ? widths[i].clamp(110.0, 520.0)
          : defaultPaneWidthFor(browserDimensions[i]),
    );
    paneSelections = List<Set<String>>.generate(
      browserDimensions.length,
      (_) => <String>{},
    );
    paneBuckets = List<List<BrowserBucketDto>>.generate(
      browserDimensions.length,
      (_) => const <BrowserBucketDto>[],
    );
  }

  void resizeSidebar(double delta) {
    sidebarWidth = (sidebarWidth + delta).clamp(180.0, 380.0);
    notifyListeners();
  }

  void resizeInspector(double delta) {
    inspectorWidth = (inspectorWidth + delta).clamp(260.0, 520.0);
    notifyListeners();
  }

  void resizeBrowserHeight(double delta) {
    browserHeight = (browserHeight + delta).clamp(120.0, 560.0);
    notifyListeners();
  }

  void resizeBrowserSideWidth(double delta) {
    browserSideWidth = (browserSideWidth + delta).clamp(220.0, 640.0);
    notifyListeners();
  }

  void resizeBrowserPane(int index, double delta) {
    if (index < 0 || index >= browserPaneWidths.length) return;
    browserPaneWidths[index] =
        (browserPaneWidths[index] + delta).clamp(110.0, 520.0);
    notifyListeners();
  }

  Future<void> openCachedLibrary(
    String localLibraryRoot, {
    String? serverLibraryRoot,
  }) async {
    isLoading = true;
    errorMessage = null;
    statusBanner = 'Loading cached index...';
    notifyListeners();

    try {
      final dbPath = _dbPathResolver();
      final effectiveServerRoot = serverLibraryRoot ?? this.serverLibraryRoot;
      status = await backend.openLibrary(
        localLibraryRoot: localLibraryRoot,
        dbPath: dbPath,
        serverLibraryRoot: effectiveServerRoot,
      );
      clearAutocompleteCache();
      lastLibraryRoot = localLibraryRoot;
      if (serverLibraryRoot != null) {
        this.serverLibraryRoot = serverLibraryRoot;
      }
      savePrefs();
      playlists = await backend.listPlaylists();
      recentBatches = await backend.listJournalBatches(limit: 10);
      hygieneSummary = await backend.queryHygieneSummary(includeStaging: true);
      await refreshAll(fromPane: 0);
      _syncWatchTimer();
      statusBanner =
          'Loaded cached index (${formatCount(status!.totalTracks.toInt())} tracks) • Ctrl+R to rescan';
    } catch (e) {
      errorMessage = e.toString();
      statusBanner = null;
    } finally {
      isLoading = false;
      notifyListeners();
    }
  }

  Future<void> openAndScanLibrary(
    String localLibraryRoot, {
    String? serverLibraryRoot,
  }) async {
    isLoading = true;
    errorMessage = null;
    statusBanner = 'Opening library...';
    notifyListeners();

    try {
      final dbPath = _dbPathResolver();
      final effectiveServerRoot = serverLibraryRoot ?? this.serverLibraryRoot;
      status = await backend.openLibrary(
        localLibraryRoot: localLibraryRoot,
        dbPath: dbPath,
        serverLibraryRoot: effectiveServerRoot,
      );
      clearAutocompleteCache();
      lastLibraryRoot = localLibraryRoot;
      if (serverLibraryRoot != null) {
        this.serverLibraryRoot = serverLibraryRoot;
      }
      savePrefs();
      playlists = await backend.listPlaylists();
      recentBatches = await backend.listJournalBatches(limit: 10);
      hygieneSummary = await backend.queryHygieneSummary(includeStaging: true);
      if (status!.totalTracks > BigInt.zero) {
        await refreshAll(fromPane: 0);
      }
      _syncWatchTimer();
      await rescanLibrary();
    } catch (e) {
      errorMessage = e.toString();
      statusBanner = null;
    } finally {
      isLoading = false;
      notifyListeners();
    }
  }

  Future<void> rescanLibrary() async {
    if (status == null || isScanning) return;
    isScanning = true;
    errorMessage = null;
    liveScanProgress = null;
    statusBanner = 'Walking ${status!.localLibraryRoot}...';
    notifyListeners();

    final progressTimer = Timer.periodic(
      const Duration(milliseconds: 300),
      (_) {
        final prog = backend.getScanProgress();
        if (!prog.active) return;
        liveScanProgress = prog;
        if (prog.phase == 'walking') {
          statusBanner =
              'Walking folders... ${formatCount(prog.discovered.toInt())} audio files found '
              '(${formatCount(prog.unchanged.toInt())} unchanged)';
        } else if (prog.phase == 'scanning') {
          final secs = prog.elapsedMs.toDouble() / 1000.0;
          final rate = secs > 0.1 ? (prog.processed.toInt() / secs).round() : 0;
          statusBanner =
              'Scanning: ${formatCount(prog.processed.toInt())} / ${formatCount(prog.totalToRead.toInt())} • '
              '+${formatCount(prog.added.toInt())} added, ${formatCount(prog.updated.toInt())} updated ($rate/s)';
        } else {
          statusBanner = 'Finalizing scan...';
        }
        notifyListeners();
      },
    );

    try {
      final report = await backend.scanLibraryIncremental(includeStaging: true);
      clearAutocompleteCache();
      lastScanReport = report;
      status = await backend.getLibraryStatus();
      hygieneSummary = await backend.queryHygieneSummary(includeStaging: true);
      statusBanner =
          'Scan: +${formatCount(report.added.toInt())} added, '
          '${formatCount(report.updated.toInt())} updated, '
          '${formatCount(report.unchanged.toInt())} unchanged '
          '(${formatCount(report.filesOpened.toInt())} opened in ${formatDurationMs(report.elapsedMs.toInt())})';
      await refreshAll(fromPane: 0);
    } catch (e) {
      errorMessage = e.toString();
    } finally {
      progressTimer.cancel();
      liveScanProgress = null;
      isScanning = false;
      notifyListeners();
    }
  }

  void toggleBrowser() {
    showBrowser = !showBrowser;
    savePrefs();
    notifyListeners();
  }

  void toggleBrowserLayout() {
    browserOnSide = !browserOnSide;
    savePrefs();
    notifyListeners();
  }

  void toggleInspector() {
    showInspector = !showInspector;
    savePrefs();
    notifyListeners();
  }

  Future<void> setViewSource(
    LibraryViewSource source, {
    int? playlistId,
    HygieneIssueKindDto? hygieneIssue,
  }) async {
    viewSource = source;
    activePlaylistIds.clear();
    if (source == LibraryViewSource.playlist && playlistId != null) {
      activePlaylistIds.add(playlistId);
      activePlaylistId = playlistId;
      _playlistSelectionAnchorId = playlistId;
    } else {
      activePlaylistId = null;
      _playlistSelectionAnchorId = null;
    }
    activeHygieneIssue =
        source == LibraryViewSource.hygiene ? hygieneIssue : null;
    for (final s in paneSelections) {
      s.clear();
    }
    await refreshAll(fromPane: 0);
  }

  Future<void> selectPlaylist(
    int playlistId, {
    bool additive = false,
    bool range = false,
  }) async {
    if (viewSource != LibraryViewSource.playlist || (!additive && !range)) {
      await setViewSource(LibraryViewSource.playlist, playlistId: playlistId);
      return;
    }

    if (range && playlists.isNotEmpty) {
      final anchorId = _playlistSelectionAnchorId ??
          (activePlaylistIds.isNotEmpty ? activePlaylistIds.first : playlistId);
      final anchorIdx = playlists.indexWhere((p) => p.id == anchorId);
      final targetIdx = playlists.indexWhere((p) => p.id == playlistId);
      if (anchorIdx >= 0 && targetIdx >= 0) {
        final lo = anchorIdx < targetIdx ? anchorIdx : targetIdx;
        final hi = anchorIdx < targetIdx ? targetIdx : anchorIdx;
        if (!additive) {
          activePlaylistIds.clear();
        }
        for (var i = lo; i <= hi; i++) {
          activePlaylistIds.add(playlists[i].id);
        }
      } else {
        activePlaylistIds.add(playlistId);
      }
    } else if (additive) {
      if (activePlaylistIds.contains(playlistId)) {
        activePlaylistIds.remove(playlistId);
      } else {
        activePlaylistIds.add(playlistId);
      }
      _playlistSelectionAnchorId = playlistId;
    }

    if (activePlaylistIds.isEmpty) {
      await setViewSource(LibraryViewSource.allTracks);
      return;
    }

    activePlaylistId = activePlaylistIds.first;
    for (final s in paneSelections) {
      s.clear();
    }
    await refreshAll(fromPane: 0);
  }

  Future<void> selectAllPlaylists() async {
    if (playlists.isEmpty) return;
    viewSource = LibraryViewSource.playlist;
    activeHygieneIssue = null;
    activePlaylistIds
      ..clear()
      ..addAll(playlists.map((p) => p.id));
    activePlaylistId = playlists.first.id;
    _playlistSelectionAnchorId = playlists.first.id;
    for (final s in paneSelections) {
      s.clear();
    }
    await refreshAll(fromPane: 0);
  }

  Future<void> createNewPlaylist(String name) async {
    if (status == null) return;
    try {
      await backend.createPlaylist(name: name, isStaging: false);
      playlists = await backend.listPlaylists();
      notifyListeners();
    } catch (e) {
      errorMessage = e.toString();
      notifyListeners();
    }
  }

  Future<void> deletePlaylistById(int playlistId) async {
    if (status == null) return;
    try {
      await backend.deletePlaylist(playlistId: playlistId);
      playlists = await backend.listPlaylists();
      if (viewSource == LibraryViewSource.playlist &&
          activePlaylistIds.contains(playlistId)) {
        activePlaylistIds.remove(playlistId);
        if (activePlaylistIds.isEmpty) {
          await setViewSource(LibraryViewSource.allTracks);
        } else {
          activePlaylistId = activePlaylistIds.first;
          await refreshAll(fromPane: 0);
        }
      } else {
        notifyListeners();
      }
    } catch (e) {
      errorMessage = e.toString();
      notifyListeners();
    }
  }

  void setSearchQuery(String query) {
    _searchQuery = query;
    _searchDebounce?.cancel();
    _searchDebounce = Timer(const Duration(milliseconds: 180), () {
      refreshAll(fromPane: 0);
    });
  }

  Future<void> setSort(TrackSortFieldDto field) async {
    if (sortBy == field) {
      sortDir = sortDir == SortDirectionDto.asc
          ? SortDirectionDto.desc
          : SortDirectionDto.asc;
    } else {
      sortBy = field;
      sortDir = SortDirectionDto.asc;
    }
    await _refreshTracksOnly();
  }

  Future<void> selectPaneBucket(
    int paneIndex,
    String? bucketValue, {
    bool additive = false,
  }) async {
    if (paneIndex < 0 || paneIndex >= paneSelections.length) return;

    final sel = paneSelections[paneIndex];
    if (bucketValue == null) {
      sel.clear();
    } else if (additive) {
      if (!sel.remove(bucketValue)) {
        sel.add(bucketValue);
      }
    } else {
      if (sel.length == 1 && sel.contains(bucketValue)) {
        sel.clear();
      } else {
        sel
          ..clear()
          ..add(bucketValue);
      }
    }

    for (var j = paneIndex + 1; j < paneSelections.length; j++) {
      paneSelections[j].clear();
    }
    await refreshAll(fromPane: paneIndex + 1);
  }

  Future<void> clearAllBrowserFilters() async {
    for (final sel in paneSelections) {
      sel.clear();
    }
    await refreshAll(fromPane: 0);
  }

  Future<void> applyStandardPreset() async {
    _resetPanes(standardPreset);
    savePrefs();
    await refreshAll(fromPane: 0);
  }

  Future<void> applyClassicalPreset() async {
    _resetPanes(classicalPreset);
    savePrefs();
    await refreshAll(fromPane: 0);
  }

  Future<void> applyArchivalPreset() async {
    _resetPanes(archivalPreset);
    savePrefs();
    await refreshAll(fromPane: 0);
  }

  Future<void> changeBrowserDimension(
    int paneIndex,
    BrowserDimensionDto newDimension,
  ) async {
    if (paneIndex < 0 || paneIndex >= browserDimensions.length) return;
    browserDimensions[paneIndex] = newDimension;
    for (var j = paneIndex; j < paneSelections.length; j++) {
      paneSelections[j].clear();
    }
    savePrefs();
    await refreshAll(fromPane: paneIndex);
  }

  Future<void> toggleBrowserDimension(BrowserDimensionDto dimension) async {
    final existingIdx = browserDimensions.indexOf(dimension);
    if (existingIdx >= 0) {
      await removeBrowserPane(existingIdx);
    } else {
      await addBrowserPane(dimension);
    }
  }

  Future<void> addBrowserPane(BrowserDimensionDto dimension) async {
    if (browserDimensions.length >= maxBrowserPanes) return;
    browserDimensions.add(dimension);
    browserPaneWidths.add(defaultPaneWidthFor(dimension));
    paneSelections.add(<String>{});
    paneBuckets.add(const <BrowserBucketDto>[]);
    savePrefs();
    await refreshAll(fromPane: browserDimensions.length - 1);
  }

  Future<void> removeBrowserPane(int paneIndex) async {
    if (browserDimensions.length <= 1) return;
    if (paneIndex < 0 || paneIndex >= browserDimensions.length) return;
    browserDimensions.removeAt(paneIndex);
    browserPaneWidths.removeAt(paneIndex);
    paneSelections.removeAt(paneIndex);
    paneBuckets.removeAt(paneIndex);
    savePrefs();
    await refreshAll(fromPane: paneIndex.clamp(0, browserDimensions.length - 1));
  }

  Future<void> moveBrowserPane(int oldIndex, int newIndex) async {
    if (oldIndex < 0 ||
        oldIndex >= browserDimensions.length ||
        newIndex < 0 ||
        newIndex >= browserDimensions.length ||
        oldIndex == newIndex) {
      return;
    }
    final dim = browserDimensions.removeAt(oldIndex);
    final width = browserPaneWidths.removeAt(oldIndex);
    browserDimensions.insert(newIndex, dim);
    browserPaneWidths.insert(newIndex, width);
    for (final s in paneSelections) {
      s.clear();
    }
    savePrefs();
    await refreshAll(fromPane: 0);
  }

  void updateSelectionByIndices(List<int> indices, int? focusedIndex) {
    focusedTrackIndex = focusedIndex;
    final picked = <TrackRowDto>[];
    for (final idx in indices) {
      if (idx >= 0 && idx < tracks.length) {
        picked.add(tracks[idx]);
      }
    }
    selectedTracks = picked;
    inspectorDraft = InspectorDraft(picked);
    notifyListeners();
    _loadSelectedCoverArt(primarySelectedTrack);
  }

  Future<void> refreshAll({required int fromPane}) async {
    if (status == null) {
      notifyListeners();
      return;
    }

    final nonce = ++_refreshNonce;
    isLoading = true;
    notifyListeners();

    try {
      final includeStaging = viewSource != LibraryViewSource.allTracks;
      final selectedPlaylistIds = viewSource == LibraryViewSource.playlist &&
              activePlaylistIds.isNotEmpty
          ? activePlaylistIds.toList()
          : null;
      final hygieneFilter =
          viewSource == LibraryViewSource.hygiene ? activeHygieneIssue : null;
      final trimmedSearch =
          _searchQuery.trim().isEmpty ? null : _searchQuery.trim();

      for (var i = fromPane; i < browserDimensions.length; i++) {
        final upstream = _filtersUpTo(i);
        final buckets = await backend.queryBrowserPane(
          target: browserDimensions[i],
          upstreamFilters: upstream,
          searchFts: trimmedSearch,
          playlistId: selectedPlaylistIds?.length == 1
              ? selectedPlaylistIds!.first
              : null,
          playlistIds: selectedPlaylistIds,
          includeStaging: includeStaging,
          hygieneFilter: hygieneFilter,
        );
        if (nonce != _refreshNonce) return;
        paneBuckets[i] = buckets;
      }

      await _loadTracksInternal(nonce);
    } catch (e) {
      if (nonce == _refreshNonce) {
        errorMessage = e.toString();
      }
    } finally {
      if (nonce == _refreshNonce) {
        isLoading = false;
        notifyListeners();
      }
    }
  }

  Future<void> _refreshTracksOnly() async {
    if (status == null) return;
    final nonce = ++_refreshNonce;
    isLoading = true;
    notifyListeners();
    try {
      await _loadTracksInternal(nonce);
    } catch (e) {
      if (nonce == _refreshNonce) {
        errorMessage = e.toString();
      }
    } finally {
      if (nonce == _refreshNonce) {
        isLoading = false;
        notifyListeners();
      }
    }
  }

  Future<void> _loadTracksInternal(int nonce) async {
    final trimmedSearch =
        _searchQuery.trim().isEmpty ? null : _searchQuery.trim();
    final selectedPlaylistIds = viewSource == LibraryViewSource.playlist &&
            activePlaylistIds.isNotEmpty
        ? activePlaylistIds.toList()
        : null;
    final query = TrackQueryDto(
      filters: _filtersUpTo(browserDimensions.length),
      searchFts: trimmedSearch,
      playlistId: selectedPlaylistIds?.length == 1
          ? selectedPlaylistIds!.first
          : null,
      playlistIds: selectedPlaylistIds == null
          ? null
          : Int64List.fromList(selectedPlaylistIds),
      includeStaging: viewSource != LibraryViewSource.allTracks,
      stagingOnly: viewSource == LibraryViewSource.staging,
      duplicatesOnly: viewSource == LibraryViewSource.duplicatesQuarantine,
      hygieneFilter:
          viewSource == LibraryViewSource.hygiene ? activeHygieneIssue : null,
      sortBy: sortBy,
      sortDir: sortDir,
      limit: 100000,
      offset: 0,
    );

    final page = await backend.queryTracksPage(query: query);
    if (nonce != _refreshNonce) return;

    final prevFocusedId =
        (focusedTrackIndex != null &&
                focusedTrackIndex! >= 0 &&
                focusedTrackIndex! < tracks.length)
            ? tracks[focusedTrackIndex!].id
            : null;

    totalTrackCount = page.totalCount.toInt();
    tracks = page.tracks;

    final selectedIdSet = selectedTracks.map((t) => t.id).toSet();
    final updatedSelected =
        tracks.where((t) => selectedIdSet.contains(t.id)).toList();
    selectedTracks = updatedSelected;
    if (prevFocusedId != null) {
      final newFocus = tracks.indexWhere((t) => t.id == prevFocusedId);
      focusedTrackIndex = newFocus >= 0 ? newFocus : null;
    } else {
      focusedTrackIndex = null;
    }
    inspectorDraft = InspectorDraft(updatedSelected);
    _loadSelectedCoverArt(primarySelectedTrack, force: true);
  }

  List<BrowserFilterDto> _filtersUpTo(int endExclusive) {
    final filters = <BrowserFilterDto>[];
    for (var i = 0; i < endExclusive; i++) {
      final sel = paneSelections[i];
      if (sel.isNotEmpty) {
        filters.add(
          BrowserFilterDto(
            dimension: browserDimensions[i],
            values: sel.toList(),
          ),
        );
      }
    }
    return filters;
  }

  Future<BatchPlanPreviewDto?> previewInspectorChanges() async {
    if (!inspectorDraft.hasSelection ||
        !inspectorDraft.isDirty ||
        inspectorDraft.hasValidationErrors) {
      return null;
    }

    errorMessage = null;
    final ids = selectedTracks.map((t) => t.id).toList();
    final patch = inspectorDraft.toTagPatchDto();
    final desc = ids.length == 1
        ? 'Edit tags on ${selectedTracks.first.title ?? selectedTracks.first.relPath}'
        : 'Bulk edit tags on ${ids.length} tracks';

    try {
      return await backend.previewTagBatch(
        trackIds: ids,
        patch: patch,
        description: desc,
      );
    } catch (e) {
      errorMessage = e.toString();
      notifyListeners();
      return null;
    }
  }

  Future<BatchPlanPreviewDto?> _previewWhitespaceClean({
    List<int>? trackIds,
    required bool collapseDoubleSpaces,
    required String description,
  }) async {
    errorMessage = null;
    try {
      return await backend.previewTrimWhitespaceBatch(
        trackIds: trackIds,
        collapseDoubleSpaces: collapseDoubleSpaces,
        description: description,
      );
    } catch (e) {
      errorMessage = e.toString();
      notifyListeners();
      return null;
    }
  }

  Future<BatchPlanPreviewDto?> previewTrimAllWhitespace() =>
      _previewWhitespaceClean(
        collapseDoubleSpaces: false,
        description: 'Trim leading & trailing whitespace across library',
      );

  Future<BatchPlanPreviewDto?> previewFixDoubleSpaces() =>
      _previewWhitespaceClean(
        collapseDoubleSpaces: true,
        description: 'Fix double spaces across library',
      );

  Future<BatchPlanPreviewDto?> previewFixSelectedWhitespace() async {
    if (selectedTracks.isEmpty) return null;
    final ids = selectedTracks.map((t) => t.id).toList();
    final desc = ids.length == 1
        ? 'Clean whitespace on ${selectedTracks.first.title ?? selectedTracks.first.relPath}'
        : 'Clean whitespace on ${ids.length} selected tracks';
    return _previewWhitespaceClean(
      trackIds: ids,
      collapseDoubleSpaces: true,
      description: desc,
    );
  }

  void setImportMoveFiles(bool move) {
    if (importMoveFiles == move) return;
    importMoveFiles = move;
    savePrefs();
    notifyListeners();
  }

  Future<IngestPrecheckReportDto?> inspectIngestCandidates(
    List<String> paths,
  ) async {
    if (status == null || paths.isEmpty) return null;
    errorMessage = null;
    try {
      return await backend.inspectIngestCandidates(
        sourcePaths: paths,
        ffmpegPath: ffmpegPath,
      );
    } catch (e) {
      errorMessage = e.toString();
      notifyListeners();
      return null;
    }
  }

  Future<IngestReportDto?> ingestPathsToStaging(
    List<String> paths, {
    String? playlistName,
    bool? moveSourcesOverride,
    List<String> skipSourcePaths = const <String>[],
  }) async {
    if (status == null || isIngesting || paths.isEmpty) return null;
    final useMove = moveSourcesOverride ?? importMoveFiles;
    isIngesting = true;
    errorMessage = null;
    statusBanner = useMove
        ? 'Moving to Staging quarantine...'
        : 'Copying to Staging quarantine...';
    notifyListeners();

    try {
      final report = await backend.ingestPathsToStaging(
        sourcePaths: paths,
        playlistName: playlistName,
        ffmpegPath: ffmpegPath,
        moveSources: useMove,
        skipSourcePaths: skipSourcePaths,
      );
      status = await backend.getLibraryStatus();
      playlists = await backend.listPlaylists();
      hygieneSummary = await backend.queryHygieneSummary(includeStaging: true);

      if (report.errorCount > BigInt.zero && report.firstErrors.isNotEmpty) {
        errorMessage = report.firstErrors.first;
      }

      if (report.playlistId != null) {
        final verb = useMove ? 'Moved' : 'Staged';
        final skippedSuffix = report.skippedCount > BigInt.zero
            ? ' (${formatCount(report.skippedCount.toInt())} skipped)'
            : '';
        statusBanner =
            '$verb ${formatCount(report.importedCount.toInt())} track(s) in "${report.playlistName ?? 'Untitled Playlist'}"$skippedSuffix';
        await setViewSource(
          LibraryViewSource.playlist,
          playlistId: report.playlistId,
        );
      } else if (report.skippedCount > BigInt.zero) {
        statusBanner =
            'Skipped ${formatCount(report.skippedCount.toInt())} duplicate track(s); nothing new to stage.';
      } else {
        statusBanner = 'No supported audio files found to stage.';
      }
      return report;
    } catch (e) {
      errorMessage = e.toString();
      statusBanner = null;
      notifyListeners();
      return null;
    } finally {
      isIngesting = false;
      notifyListeners();
    }
  }

  Future<IngestReportDto?> checkWatchFolder({bool silentIfEmpty = false}) async {
    final watchDir = stagingWatchFolder;
    if (status == null || watchDir == null || watchDir.isEmpty || isIngesting) {
      return null;
    }
    isIngesting = true;
    errorMessage = null;
    if (!silentIfEmpty) {
      statusBanner = 'Checking watch folder...';
      notifyListeners();
    }

    try {
      final report = await backend.scanWatchFolder(
        watchDir: watchDir,
        ffmpegPath: ffmpegPath,
      );
      if (!silentIfEmpty &&
          report.errorCount > BigInt.zero &&
          report.firstErrors.isNotEmpty) {
        errorMessage = report.firstErrors.first;
      }
      if (report.importedCount > BigInt.zero) {
        status = await backend.getLibraryStatus();
        playlists = await backend.listPlaylists();
        hygieneSummary = await backend.queryHygieneSummary(includeStaging: true);
        statusBanner =
            'Watch import: +${formatCount(report.importedCount.toInt())} track(s) into "${report.playlistName ?? 'Watch Import'}"';
        if (report.playlistId != null) {
          await setViewSource(
            LibraryViewSource.playlist,
            playlistId: report.playlistId,
          );
        }
      } else if (!silentIfEmpty) {
        statusBanner =
            'Watch folder up to date (${formatCount(report.skippedCount.toInt())} already imported)';
      }
      return report;
    } catch (e) {
      if (!silentIfEmpty) {
        errorMessage = e.toString();
        statusBanner = null;
      }
      notifyListeners();
      return null;
    } finally {
      isIngesting = false;
      notifyListeners();
    }
  }

  void setStagingWatchFolder(String? path) {
    final trimmed = path?.trim();
    stagingWatchFolder = (trimmed == null || trimmed.isEmpty) ? null : trimmed;
    if (stagingWatchFolder == null) {
      watchFolderAutoPoll = false;
    }
    savePrefs();
    _syncWatchTimer();
    notifyListeners();
  }

  void setWatchFolderAutoPoll(bool enabled) {
    watchFolderAutoPoll = enabled && stagingWatchFolder != null;
    savePrefs();
    _syncWatchTimer();
    notifyListeners();
  }

  Future<BatchPlanPreviewDto?> previewAutoFileTracks(
    List<int> trackIds, {
    required String description,
  }) async {
    if (trackIds.isEmpty) return null;
    errorMessage = null;
    try {
      return await backend.previewAutoFileBatch(
        trackIds: trackIds,
        description: description,
      );
    } catch (e) {
      errorMessage = e.toString();
      notifyListeners();
      return null;
    }
  }

  Future<BatchPlanPreviewDto?> previewQuarantineDuplicates(
    List<int> trackIds,
  ) async {
    if (trackIds.isEmpty) return null;
    errorMessage = null;
    try {
      return await backend.previewQuarantineDuplicatesBatch(
        trackIds: trackIds,
        description:
            'Quarantine ${trackIds.length} duplicate track(s) to .tagdeck_duplicates/',
      );
    } catch (e) {
      errorMessage = e.toString();
      notifyListeners();
      return null;
    }
  }

  Future<BatchPlanPreviewDto?> previewRestoreDuplicates(
    List<int> trackIds,
  ) async {
    if (trackIds.isEmpty) return null;
    errorMessage = null;
    try {
      return await backend.previewRestoreDuplicatesBatch(
        trackIds: trackIds,
        description:
            'Restore ${trackIds.length} track(s) from Duplicates Quarantine',
      );
    } catch (e) {
      errorMessage = e.toString();
      notifyListeners();
      return null;
    }
  }

  Future<int?> emptyDuplicatesQuarantine() async {
    errorMessage = null;
    try {
      final removed = await backend.emptyDuplicatesQuarantine();
      statusBanner =
          'Permanently deleted ${formatCount(removed)} quarantined track(s)';
      status = await backend.getLibraryStatus();
      await refreshAll(fromPane: 0);
      return removed;
    } catch (e) {
      errorMessage = e.toString();
      notifyListeners();
      return null;
    }
  }

  Future<PermanentDeleteReportDto?> permanentlyDeleteTracks(
    List<int> trackIds,
  ) async {
    if (trackIds.isEmpty) return null;
    errorMessage = null;
    try {
      final report = await backend.permanentlyDeleteStagedOrQuarantinedTracks(
        trackIds: trackIds,
      );
      statusBanner =
          'Permanently deleted ${formatCount(report.deletedCount.toInt())} file(s)';
      status = await backend.getLibraryStatus();
      playlists = await backend.listPlaylists();
      if (viewSource == LibraryViewSource.playlist &&
          activePlaylistIds.isNotEmpty &&
          activePlaylistIds.every(
            (id) => !playlists.any((p) => p.id == id),
          )) {
        viewSource = LibraryViewSource.staging;
        activePlaylistId = null;
        activePlaylistIds.clear();
      }
      await refreshAll(fromPane: 0);
      return report;
    } catch (e) {
      errorMessage = e.toString();
      notifyListeners();
      return null;
    }
  }

  Future<List<LyricsLookupResultDto>?> fetchTrackLyrics(
    List<int> trackIds,
  ) async {
    if (trackIds.isEmpty) return null;
    errorMessage = null;
    try {
      return await backend.fetchTrackLyrics(trackIds: trackIds);
    } catch (e) {
      errorMessage = e.toString();
      notifyListeners();
      return null;
    }
  }

  Future<LrcSidecarReportDto?> writeTrackLrcSidecars(
    List<LrcSidecarWriteDto> items,
  ) async {
    if (items.isEmpty) return null;
    errorMessage = null;
    try {
      final rep = await backend.writeTrackLrcSidecars(items: items);
      if (rep.failedCount > BigInt.zero && rep.errors.isNotEmpty) {
        errorMessage = rep.errors.first;
      }
      return rep;
    } catch (e) {
      errorMessage = e.toString();
      notifyListeners();
      return null;
    }
  }

  Future<BatchPlanPreviewDto?> previewBoxSet(
    BoxSetBatchRequestDto request,
  ) async {
    errorMessage = null;
    try {
      return await backend.previewBoxSetBatch(request: request);
    } catch (e) {
      errorMessage = e.toString();
      notifyListeners();
      return null;
    }
  }

  Future<BatchCommitReportDto?> commitPlan(String planId) async {
    errorMessage = null;
    try {
      final report = await backend.commitTagBatch(planId: planId);
      clearAutocompleteCache();
      lastCommittedBatchId = report.batchId;
      status = await backend.getLibraryStatus();
      playlists = await backend.listPlaylists();
      recentBatches = await backend.listJournalBatches(limit: 10);
      hygieneSummary = await backend.queryHygieneSummary(includeStaging: true);
      statusBanner =
          'Committed ${formatCount(report.applied.toInt())} track(s) '
          '(${formatCount(report.inPlaceFlacWrites.toInt())} FLAC in-place)'
          '${report.failed > BigInt.zero ? ' • ${report.failed} failed' : ''}';
      await refreshAll(fromPane: 0);
      if (report.applied > BigInt.zero &&
          lmsAutoRescan &&
          lmsUrl != null &&
          lmsUrl!.trim().isNotEmpty) {
        unawaited(_triggerAutoLmsRescan());
      }
      if (report.applied > BigInt.zero &&
          volumioAutoRescan &&
          volumioUrl != null &&
          volumioUrl!.trim().isNotEmpty) {
        unawaited(_triggerAutoVolumioUpdate());
      }
      return report;
    } catch (e) {
      errorMessage = e.toString();
      notifyListeners();
      return null;
    }
  }

  Future<void> discardPlan(String planId) async {
    try {
      await backend.discardTagPlan(planId: planId);
    } catch (_) {}
  }

  Future<BatchRollbackReportDto?> rollbackBatch(String batchId) async {
    errorMessage = null;
    try {
      final report = await backend.rollbackJournalBatch(batchId: batchId);
      clearAutocompleteCache();
      if (lastCommittedBatchId == batchId) {
        lastCommittedBatchId = null;
      }
      status = await backend.getLibraryStatus();
      playlists = await backend.listPlaylists();
      recentBatches = await backend.listJournalBatches(limit: 10);
      hygieneSummary = await backend.queryHygieneSummary(includeStaging: true);
      statusBanner =
          'Rolled back ${formatCount(report.rolledBack.toInt())} change(s)'
          '${report.failed > BigInt.zero ? ' • ${report.failed} failed' : ''}';
      await refreshAll(fromPane: 0);
      return report;
    } catch (e) {
      errorMessage = e.toString();
      notifyListeners();
      return null;
    }
  }

  Future<void> _loadSelectedCoverArt(
    TrackRowDto? primary, {
    bool force = false,
  }) async {
    if (primary == null) {
      _coverArtNonce++;
      _loadedCoverArtTrackId = null;
      if (selectedTrackCoverArt != null) {
        selectedTrackCoverArt = null;
        notifyListeners();
      }
      return;
    }
    if (!force && _loadedCoverArtTrackId == primary.id) return;
    final nonce = ++_coverArtNonce;
    try {
      final art = await backend.readTrackCoverArt(trackId: primary.id);
      if (nonce != _coverArtNonce || _disposed) return;
      _loadedCoverArtTrackId = primary.id;
      selectedTrackCoverArt = art;
      notifyListeners();
    } catch (_) {
      if (nonce != _coverArtNonce || _disposed) return;
      selectedTrackCoverArt = null;
      notifyListeners();
    }
  }

  String? _cleanOpt(String? raw) {
    final t = raw?.trim();
    return (t == null || t.isEmpty) ? null : t;
  }

  LmsConfigDto? get currentLmsConfig {
    final url = _cleanOpt(lmsUrl);
    if (url == null) return null;
    return LmsConfigDto(
      baseUrl: url,
      username: _cleanOpt(lmsUsername),
      password: lmsPassword == null || lmsPassword!.isEmpty ? null : lmsPassword,
    );
  }

  VolumioConfigDto? get currentVolumioConfig {
    final url = _cleanOpt(volumioUrl);
    if (url == null) return null;
    return VolumioConfigDto(
      baseUrl: url,
      uriPrefix: _cleanOpt(volumioUriPrefix),
    );
  }

  Future<void> updateIntegrationsSettings({
    String? serverLibraryRoot,
    String? lmsUrl,
    String? lmsUsername,
    String? lmsPassword,
    required bool lmsAutoRescan,
    String? volumioUrl,
    String? volumioUriPrefix,
    bool volumioAutoRescan = false,
    String? discogsToken,
    String? acoustidApiKey,
    String? fpcalcPath,
    String? ffmpegPath,
    bool? keepLibraryOrganized,
    required CoverArtModeDto defaultCoverArtMode,
  }) async {
    this.serverLibraryRoot = _cleanOpt(serverLibraryRoot);
    this.lmsUrl = _cleanOpt(lmsUrl);
    this.lmsUsername = _cleanOpt(lmsUsername);
    this.lmsPassword =
        (lmsPassword == null || lmsPassword.isEmpty) ? null : lmsPassword;
    this.lmsAutoRescan = lmsAutoRescan;
    this.volumioUrl = _cleanOpt(volumioUrl);
    this.volumioUriPrefix = _cleanOpt(volumioUriPrefix);
    this.volumioAutoRescan = volumioAutoRescan;
    this.discogsToken = _cleanOpt(discogsToken);
    this.acoustidApiKey = _cleanOpt(acoustidApiKey);
    this.fpcalcPath = _cleanOpt(fpcalcPath);
    if (ffmpegPath != null) {
      this.ffmpegPath = _cleanOpt(ffmpegPath);
    }
    if (keepLibraryOrganized != null) {
      this.keepLibraryOrganized = keepLibraryOrganized;
      await backend.setKeepLibraryOrganized(enabled: keepLibraryOrganized);
    }
    this.defaultCoverArtMode = defaultCoverArtMode;
    savePrefs();
    if (hasOpenLibrary) {
      try {
        status = await backend.setServerLibraryRoot(
          serverLibraryRoot: this.serverLibraryRoot,
        );
      } catch (e) {
        errorMessage = e.toString();
        notifyListeners();
        rethrow;
      }
    }
    notifyListeners();
  }

  Future<void> _triggerAutoLmsRescan() async {
    final cfg = currentLmsConfig;
    if (cfg == null) return;
    try {
      await backend.lmsTriggerRescan(config: cfg, wipeCache: false);
      if (!_disposed) {
        statusBanner = '${statusBanner ?? 'Committed'} • LMS rescan triggered';
        notifyListeners();
      }
    } catch (e) {
      if (!_disposed) {
        statusBanner =
            '${statusBanner ?? 'Committed'} • LMS rescan skipped ($e)';
        notifyListeners();
      }
    }
  }

  Future<FpcalcStatusDto> detectFpcalc() =>
      backend.detectFpcalc(customPath: fpcalcPath);

  Future<FfmpegStatusDto> detectFfmpeg() =>
      backend.detectFfmpeg(customPath: ffmpegPath);

  Future<void> _triggerAutoVolumioUpdate() async {
    final cfg = currentVolumioConfig;
    if (cfg == null) return;
    try {
      await backend.volumioTriggerRescan(
        config: cfg,
        mode: VolumioRescanModeDto.updateDb,
      );
      if (!_disposed) {
        statusBanner =
            '${statusBanner ?? 'Committed'} • Volumio update triggered';
        notifyListeners();
      }
    } catch (e) {
      if (!_disposed) {
        statusBanner =
            '${statusBanner ?? 'Committed'} • Volumio update skipped ($e)';
        notifyListeners();
      }
    }
  }

  Future<List<CloudReleaseSummaryDto>> cloudSearchReleases({
    required CloudProviderDto provider,
    String? artist,
    String? album,
    String? catalogNumber,
    String? query,
    int limit = 15,
  }) =>
      backend.cloudSearchReleases(
        request: CloudSearchRequestDto(
          provider: provider,
          artist: artist,
          album: album,
          catalogNumber: catalogNumber,
          query: query,
          limit: limit,
          discogsToken: discogsToken,
        ),
      );

  Future<CloudReleaseDetailDto> cloudFetchRelease({
    required CloudProviderDto provider,
    required String releaseId,
  }) =>
      backend.cloudFetchRelease(
        request: CloudFetchReleaseRequestDto(
          provider: provider,
          releaseId: releaseId,
          discogsToken: discogsToken,
        ),
      );

  Future<List<CloudReleaseSummaryDto>> cloudIdentifyTrackAcoustid(int trackId) {
    final key = _cleanOpt(acoustidApiKey);
    if (key == null) {
      return Future<List<CloudReleaseSummaryDto>>.error(
        'AcoustID API Key is not configured (open Cloud & LMS Settings).',
      );
    }
    return backend.cloudIdentifyTrackAcoustid(
      trackId: trackId,
      acoustidApiKey: key,
      fpcalcPath: fpcalcPath,
    );
  }

  Future<BatchPlanPreviewDto?> previewCloudMerge(
    List<PerTrackTagPatchDto> items, {
    required String description,
  }) async {
    if (items.isEmpty) return null;
    errorMessage = null;
    try {
      return await backend.previewCloudMergeBatch(
        items: items,
        description: description,
      );
    } catch (e) {
      errorMessage = e.toString();
      notifyListeners();
      return null;
    }
  }

  Future<List<CoverArtCandidateDto>> fetchCoverArtCandidates({
    required CloudProviderDto provider,
    required String releaseId,
  }) =>
      backend.fetchCoverArtCandidates(
        provider: provider,
        releaseId: releaseId,
        discogsToken: discogsToken,
      );

  Future<CoverArtApplyReportDto?> applyCoverArt({
    required List<int> trackIds,
    required String imageUrl,
    required CoverArtModeDto mode,
  }) async {
    errorMessage = null;
    try {
      final rep = await backend.applyCoverArtFromUrl(
        trackIds: trackIds,
        imageUrl: imageUrl,
        mode: mode,
        discogsToken: discogsToken,
      );
      if (mode == CoverArtModeDto.embedInAudio) {
        await refreshAll(fromPane: 0);
      } else {
        await _loadSelectedCoverArt(primarySelectedTrack, force: true);
      }
      statusBanner = mode == CoverArtModeDto.sidecarFrontFile
          ? 'Saved front cover (${rep.filesWritten} folder(s))'
          : 'Embedded cover art into ${rep.tracksUpdated} track(s) (${rep.inPlaceFlacWrites} FLAC in-place)';
      notifyListeners();
      return rep;
    } catch (e) {
      errorMessage = e.toString();
      notifyListeners();
      return null;
    }
  }

  Future<LmsServerStatusDto> lmsPing(LmsConfigDto cfg) =>
      backend.lmsPing(config: cfg);

  Future<String> lmsTriggerRescan(LmsConfigDto cfg, {bool wipeCache = false}) =>
      backend.lmsTriggerRescan(config: cfg, wipeCache: wipeCache);

  Future<M3u8ExportReportDto?> exportPlaylistM3u8({
    required int playlistId,
    required String destPath,
    required bool useServerPaths,
  }) async {
    errorMessage = null;
    try {
      final rep = await backend.exportPlaylistM3u8(
        playlistId: playlistId,
        destPath: destPath,
        useServerPaths: useServerPaths,
      );
      statusBanner =
          'Exported ${formatCount(rep.trackCount.toInt())} track(s) to ${rep.outputPath}';
      notifyListeners();
      return rep;
    } catch (e) {
      errorMessage = e.toString();
      notifyListeners();
      return null;
    }
  }

  Future<M3u8ExportReportDto?> exportTracksM3u8({
    required List<int> trackIds,
    required String destPath,
    required bool useServerPaths,
  }) async {
    errorMessage = null;
    try {
      final rep = await backend.exportTracksM3u8(
        trackIds: trackIds,
        destPath: destPath,
        useServerPaths: useServerPaths,
      );
      statusBanner =
          'Exported ${formatCount(rep.trackCount.toInt())} track(s) to ${rep.outputPath}';
      notifyListeners();
      return rep;
    } catch (e) {
      errorMessage = e.toString();
      notifyListeners();
      return null;
    }
  }

  Future<VolumioSystemInfoDto> volumioPing(VolumioConfigDto cfg) =>
      backend.volumioPing(config: cfg);

  Future<String> volumioTriggerRescan(
    VolumioConfigDto cfg, {
    VolumioRescanModeDto mode = VolumioRescanModeDto.updateDb,
  }) =>
      backend.volumioTriggerRescan(config: cfg, mode: mode);

  Future<VolumioPlaylistExportReportDto?> exportPlaylistVolumio({
    required int playlistId,
    required String destPath,
    String? uriPrefix,
  }) async {
    errorMessage = null;
    try {
      final rep = await backend.exportPlaylistVolumio(
        playlistId: playlistId,
        destPath: destPath,
        uriPrefix: _cleanOpt(uriPrefix ?? volumioUriPrefix),
      );
      statusBanner =
          'Exported ${formatCount(rep.trackCount.toInt())} track(s) to ${rep.outputPath}';
      notifyListeners();
      return rep;
    } catch (e) {
      errorMessage = e.toString();
      notifyListeners();
      return null;
    }
  }

  Future<VolumioPlaylistExportReportDto?> exportTracksVolumio({
    required List<int> trackIds,
    required String destPath,
    String? uriPrefix,
  }) async {
    errorMessage = null;
    try {
      final rep = await backend.exportTracksVolumio(
        trackIds: trackIds,
        destPath: destPath,
        uriPrefix: _cleanOpt(uriPrefix ?? volumioUriPrefix),
      );
      statusBanner =
          'Exported ${formatCount(rep.trackCount.toInt())} track(s) to ${rep.outputPath}';
      notifyListeners();
      return rep;
    } catch (e) {
      errorMessage = e.toString();
      notifyListeners();
      return null;
    }
  }
}
