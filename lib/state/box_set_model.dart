import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart';

import 'package:tagdeck/state/tagdeck_backend.dart';

/// Natural case-insensitive alphanumeric comparison so `CD 2` sorts before `CD 10`.
int compareNatural(String a, String b) {
  final re = RegExp(r'(\d+|\D+)');
  final ta = re.allMatches(a).map((m) => m.group(0)!).toList();
  final tb = re.allMatches(b).map((m) => m.group(0)!).toList();
  final len = ta.length < tb.length ? ta.length : tb.length;

  for (var i = 0; i < len; i++) {
    final sa = ta[i];
    final sb = tb[i];
    final na = int.tryParse(sa);
    final nb = int.tryParse(sb);
    if (na != null && nb != null) {
      final cmp = na.compareTo(nb);
      if (cmp != 0) return cmp;
      if (sa.length != sb.length) return sa.length.compareTo(sb.length);
    } else {
      final cmp = sa.toLowerCase().compareTo(sb.toLowerCase());
      if (cmp != 0) return cmp;
    }
  }
  return ta.length.compareTo(tb.length);
}

/// Returns the immediate parent folder name of `relPath`, or `''` if at root.
String parentFolderName(String relPath) {
  final norm = relPath.replaceAll('\\', '/');
  final slash = norm.lastIndexOf('/');
  if (slash <= 0) return '';
  final dirPath = norm.substring(0, slash);
  final prevSlash = dirPath.lastIndexOf('/');
  return prevSlash >= 0 ? dirPath.substring(prevSlash + 1) : dirPath;
}

/// Returns the common grandparent folder name if all tracks share one non-staging parent root.
String _commonBatchFolderName(List<TrackRowDto> tracks) {
  final parents = <String>{};
  for (final t in tracks) {
    final norm = t.relPath.replaceAll('\\', '/');
    final parts = norm.split('/');
    if (parts.length >= 3) {
      // e.g. .tagdeck_staging/<batch>/CD 1/01.flac -> <batch>
      final candidate = parts[parts.length - 3];
      if (candidate != '.tagdeck_staging') {
        parents.add(candidate);
      }
    }
  }
  return parents.length == 1 ? parents.first : '';
}

/// Strips a leading `Box Title - ` (or `:`, `/`, `|`) prefix from a disc
/// album/folder name so `DISCSUBTITLE` does not repeat the Box Title.
String stripBoxTitlePrefix(String raw, String boxTitle) {
  final trimmed = raw.trim();
  final prefix = boxTitle.trim();
  if (trimmed.isEmpty || prefix.isEmpty) return trimmed;
  if (!trimmed.toLowerCase().startsWith(prefix.toLowerCase())) return trimmed;
  final rest = trimmed.substring(prefix.length).trimLeft();
  if (rest.isEmpty) return '';
  final match = RegExp(r'^[-–—:/|]+\s*').firstMatch(rest);
  if (match == null) return trimmed;
  return rest.substring(match.end).trim();
}

/// Strips leading disc prefixes (`CD 01 - `, `Disc 2: `, `Disk 3 — `, `D1 - `)
/// and trailing disc suffixes (` CD01`, ` - Disc 2`, ` (CD 1)`)
/// so folder names convert cleanly into `DISCSUBTITLE`.
String stripDiscFolderPrefix(String folderName) {
  final trimmed = folderName.trim();
  if (trimmed.isEmpty) return '';
  // Pure disc-only folder name like "CD01" or "Disc 2" carries no subtitle.
  if (RegExp(
    r'^(?:(?:cd|disc|disk)\s*0*\d+|d0*\d+)$',
    caseSensitive: false,
  ).hasMatch(trimmed)) {
    return '';
  }
  final clean = trimmed
      .replaceFirst(
        RegExp(
          r'^(?:(?:cd|disc|disk)\s*0*\d+|d0*\d+)\s*(?:[-–—:_]+\s*|\s+)',
          caseSensitive: false,
        ),
        '',
      )
      .replaceFirst(
        RegExp(
          r'(?:\s*[-–—:_]\s*|\s+)[\(\[]?(?:(?:cd|disc|disk)\s*0*\d+|d0*\d+)[\)\]]?$',
          caseSensitive: false,
        ),
        '',
      )
      .trim();
  return clean;
}

class BoxSetDiscDraft {
  BoxSetDiscDraft({
    required this.discNumber,
    required this.subtitle,
    required this.tracks,
    required this.sourceFolder,
  });

  int discNumber;
  String subtitle;
  final List<TrackRowDto> tracks;
  final String sourceFolder;
}

/// Editable Box Set Wizard model supporting natural folder/disc grouping and
/// surgical non-destructive updates for blank optional box fields.
class BoxSetDraft {
  BoxSetDraft({
    required this.boxTitle,
    required this.grouping,
    required this.albumArtist,
    required this.composer,
    required this.conductor,
    required this.orchestra,
    required this.genre,
    required this.label,
    required this.catalogNumber,
    required this.yearText,
    required this.totalDiscsText,
    required this.discs,
    this.setTotalTracksPerDisc = true,
  });

  String boxTitle;
  String grouping;
  String albumArtist;
  String composer;
  String conductor;
  String orchestra;
  String genre;
  String label;
  String catalogNumber;
  String yearText;
  String totalDiscsText;
  bool setTotalTracksPerDisc;
  final List<BoxSetDiscDraft> discs;

  factory BoxSetDraft.fromTracks(List<TrackRowDto> tracks) {
    final sortedTracks = List<TrackRowDto>.from(tracks)
      ..sort((a, b) {
        final da = a.discNumber ?? 0;
        final db = b.discNumber ?? 0;
        if (da != db) return da.compareTo(db);
        final pathCmp = compareNatural(a.relPath, b.relPath);
        if (pathCmp != 0) return pathCmp;
        final ta = a.trackNumber ?? 0;
        final tb = b.trackNumber ?? 0;
        return ta.compareTo(tb);
      });

    String? uniformStr(String? Function(TrackRowDto) pick) {
      String? shared;
      for (final t in sortedTracks) {
        final val = pick(t)?.trim();
        if (val == null || val.isEmpty) return null;
        if (shared == null) {
          shared = val;
        } else if (shared != val) {
          return null;
        }
      }
      return shared;
    }

    int? uniformInt(int? Function(TrackRowDto) pick) {
      int? shared;
      for (final t in sortedTracks) {
        final val = pick(t);
        if (val == null) return null;
        if (shared == null) {
          shared = val;
        } else if (shared != val) {
          return null;
        }
      }
      return shared;
    }

    final distinctDiscNums = sortedTracks
        .map((t) => t.discNumber)
        .whereType<int>()
        .where((n) => n > 0)
        .toSet();
    final hasMissingDiscNum = sortedTracks.any(
      (t) => t.discNumber == null || t.discNumber! <= 0,
    );
    final distinctFolders =
        sortedTracks.map((t) => parentFolderName(t.relPath)).toSet();

    final uniformAlbum = uniformStr((t) => t.album);
    final boxTitle = (uniformAlbum != null && uniformAlbum.isNotEmpty)
        ? uniformAlbum
        : _commonBatchFolderName(sortedTracks);

    final discs = <BoxSetDiscDraft>[];

    if (distinctDiscNums.length > 1 &&
        !(hasMissingDiscNum && distinctFolders.length > 1)) {
      final byDisc = <int, List<TrackRowDto>>{};
      for (final t in sortedTracks) {
        final d = (t.discNumber != null && t.discNumber! > 0) ? t.discNumber! : 1;
        byDisc.putIfAbsent(d, () => <TrackRowDto>[]).add(t);
      }
      final discKeys = byDisc.keys.toList()..sort();
      for (final d in discKeys) {
        final group = byDisc[d]!;
        final folder = parentFolderName(group.first.relPath);
        discs.add(
          BoxSetDiscDraft(
            discNumber: d,
            subtitle: _initialDiscSubtitle(
              group,
              folder,
              boxTitle: boxTitle,
              multipleFolders: distinctFolders.length > 1,
            ),
            tracks: group,
            sourceFolder: folder,
          ),
        );
      }
    } else if (distinctFolders.length > 1) {
      final byFolder = <String, List<TrackRowDto>>{};
      for (final t in sortedTracks) {
        final f = parentFolderName(t.relPath);
        byFolder.putIfAbsent(f, () => <TrackRowDto>[]).add(t);
      }
      final folderKeys = byFolder.keys.toList()..sort(compareNatural);
      for (var i = 0; i < folderKeys.length; i++) {
        final f = folderKeys[i];
        final group = byFolder[f]!;
        discs.add(
          BoxSetDiscDraft(
            discNumber: i + 1,
            subtitle: _initialDiscSubtitle(
              group,
              f,
              boxTitle: boxTitle,
              multipleFolders: true,
            ),
            tracks: group,
            sourceFolder: f,
          ),
        );
      }
    } else {
      final folder = sortedTracks.isNotEmpty
          ? parentFolderName(sortedTracks.first.relPath)
          : '';
      discs.add(
        BoxSetDiscDraft(
          discNumber: sortedTracks.isNotEmpty
              ? (sortedTracks.first.discNumber ?? 1)
              : 1,
          subtitle: _initialDiscSubtitle(
            sortedTracks,
            folder,
            boxTitle: boxTitle,
            multipleFolders: false,
          ),
          tracks: sortedTracks,
          sourceFolder: folder,
        ),
      );
    }

    return BoxSetDraft(
      boxTitle: boxTitle,
      grouping: uniformStr((t) => t.grouping) ?? '',
      albumArtist: uniformStr((t) => t.albumArtist) ?? '',
      composer: uniformStr((t) => t.composer) ?? '',
      conductor: uniformStr((t) => t.conductor) ?? '',
      orchestra: uniformStr((t) => t.orchestra) ?? '',
      genre: uniformStr((t) => t.genre) ?? '',
      label: uniformStr((t) => t.label) ?? '',
      catalogNumber: uniformStr((t) => t.catalogNumber) ?? '',
      yearText: uniformInt((t) => t.year)?.toString() ?? '',
      totalDiscsText: discs.length.toString(),
      discs: discs,
    );
  }

  static String _initialDiscSubtitle(
    List<TrackRowDto> group,
    String sourceFolder, {
    required String boxTitle,
    required bool multipleFolders,
  }) {
    final existingSub = _uniformDiscValue(group, (t) => t.discSubtitle);
    if (existingSub != null) return existingSub;
    if (multipleFolders && sourceFolder.isNotEmpty) {
      return stripBoxTitlePrefix(
        stripDiscFolderPrefix(sourceFolder),
        boxTitle,
      );
    }
    final album = _uniformDiscValue(group, (t) => t.album);
    return album == null ? '' : stripBoxTitlePrefix(album, boxTitle);
  }

  static String? _uniformDiscValue(
    List<TrackRowDto> group,
    String? Function(TrackRowDto) pick,
  ) {
    String? shared;
    for (final t in group) {
      final v = pick(t)?.trim();
      if (v == null || v.isEmpty) return null;
      if (shared == null) {
        shared = v;
      } else if (shared != v) {
        return null;
      }
    }
    return shared;
  }

  void deriveSubtitlesFromFolders() {
    for (final d in discs) {
      if (d.sourceFolder.isNotEmpty) {
        d.subtitle = stripBoxTitlePrefix(
          stripDiscFolderPrefix(d.sourceFolder),
          boxTitle,
        );
      }
    }
  }

  void deriveSubtitlesFromAlbums() {
    for (final d in discs) {
      final album = _uniformDiscValue(d.tracks, (t) => t.album);
      if (album != null) {
        d.subtitle = stripBoxTitlePrefix(album, boxTitle);
      }
    }
  }

  String? validate() {
    if (boxTitle.trim().isEmpty) {
      return 'Box Title (ALBUM) is required.';
    }
    final total = int.tryParse(totalDiscsText.trim());
    if (total == null || total < 1) {
      return 'Total Discs must be a positive integer.';
    }
    final trimmedYear = yearText.trim();
    if (trimmedYear.isNotEmpty && int.tryParse(trimmedYear) == null) {
      return 'Year must be a valid integer or left blank.';
    }
    if (discs.isEmpty || discs.every((d) => d.tracks.isEmpty)) {
      return 'At least one track is required.';
    }
    for (final d in discs) {
      if (d.discNumber < 1) {
        return 'Each disc number must be at least 1.';
      }
    }
    return null;
  }

  BoxSetBatchRequestDto toRequestDto() {
    String? opt(String raw) {
      final t = raw.trim();
      return t.isEmpty ? null : t;
    }

    final trimmedYear = yearText.trim();
    final parsedYear = trimmedYear.isEmpty ? null : int.tryParse(trimmedYear);
    final totalDiscs = int.parse(totalDiscsText.trim());

    return BoxSetBatchRequestDto(
      boxTitle: boxTitle.trim(),
      grouping: opt(grouping),
      albumArtist: opt(albumArtist),
      composer: opt(composer),
      conductor: opt(conductor),
      orchestra: opt(orchestra),
      genre: opt(genre),
      label: opt(label),
      catalogNumber: opt(catalogNumber),
      year: parsedYear,
      totalDiscs: totalDiscs,
      discs: discs
          .map(
            (d) => BoxSetDiscPlanDto(
              discNumber: d.discNumber,
              discSubtitle: opt(d.subtitle),
              trackIds: Int64List.fromList(
                d.tracks.map((t) => t.id).toList(),
              ),
              setTotalTracks: setTotalTracksPerDisc,
            ),
          )
          .toList(),
      description: 'Box Set: ${boxTitle.trim()} ($totalDiscs disc(s))',
    );
  }
}
