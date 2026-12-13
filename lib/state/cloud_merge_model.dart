import 'package:tagdeck/state/tagdeck_backend.dart';

enum CloudMergeField {
  title('Title'),
  artist('Artist'),
  albumArtist('Album Artist'),
  album('Album'),
  date('Date'),
  year('Year'),
  genre('Genre'),
  trackNumber('Track #'),
  totalTracks('Total Tracks'),
  discNumber('Disc #'),
  totalDiscs('Total Discs'),
  discSubtitle('Disc Subtitle'),
  label('Label'),
  catalogNumber('Catalog #'),
  composer('Composer'),
  conductor('Conductor'),
  orchestra('Orchestra'),
  performer('Performer'),
  work('Work');

  const CloudMergeField(this.displayLabel);
  final String displayLabel;
}

const Set<CloudMergeField> protectedClassicalFields = <CloudMergeField>{
  CloudMergeField.composer,
  CloudMergeField.conductor,
  CloudMergeField.orchestra,
  CloudMergeField.performer,
  CloudMergeField.work,
};

enum CloudMergePreset {
  standardProtectClassical,
  fillMissingOnly,
  selectAll,
  clearAll,
}

class CloudMergeRow {
  CloudMergeRow({
    required this.localTrack,
    required this.matchedCloudIndex,
    required this.included,
    required this.checkedFields,
  });

  final TrackRowDto localTrack;
  int? matchedCloudIndex;
  bool included;
  final Set<CloudMergeField> checkedFields;
}

class CloudMergeModel {
  CloudMergeModel({
    required List<TrackRowDto> localTracks,
    required this.release,
    CloudMergePreset initialPreset = CloudMergePreset.standardProtectClassical,
  }) : rows = <CloudMergeRow>[] {
    final usedCloud = <int>{};
    for (var i = 0; i < localTracks.length; i++) {
      final local = localTracks[i];
      final disc = local.discNumber ?? 1;
      int? matchIdx;

      if (local.trackNumber != null) {
        for (var c = 0; c < release.tracks.length; c++) {
          if (usedCloud.contains(c)) continue;
          final ct = release.tracks[c];
          if (ct.discNumber == disc && ct.trackNumber == local.trackNumber) {
            matchIdx = c;
            usedCloud.add(c);
            break;
          }
        }
      }

      if (matchIdx == null && i < release.tracks.length && !usedCloud.contains(i)) {
        matchIdx = i;
        usedCloud.add(i);
      }

      rows.add(
        CloudMergeRow(
          localTrack: local,
          matchedCloudIndex: matchIdx,
          included: matchIdx != null,
          checkedFields: <CloudMergeField>{},
        ),
      );
    }

    applyPreset(initialPreset);
  }

  final CloudReleaseDetailDto release;
  final List<CloudMergeRow> rows;

  CloudTrackCandidateDto? cloudTrackForRow(int rowIndex) {
    final idx = rows[rowIndex].matchedCloudIndex;
    if (idx == null || idx < 0 || idx >= release.tracks.length) return null;
    return release.tracks[idx];
  }

  String? localValue(TrackRowDto t, CloudMergeField field) {
    return switch (field) {
      CloudMergeField.title => t.title,
      CloudMergeField.artist => t.artist,
      CloudMergeField.albumArtist => t.albumArtist,
      CloudMergeField.album => t.album,
      CloudMergeField.date => t.date,
      CloudMergeField.year => t.year?.toString(),
      CloudMergeField.genre => t.genre,
      CloudMergeField.trackNumber => t.trackNumber?.toString(),
      CloudMergeField.totalTracks => t.totalTracks?.toString(),
      CloudMergeField.discNumber => t.discNumber?.toString(),
      CloudMergeField.totalDiscs => t.totalDiscs?.toString(),
      CloudMergeField.discSubtitle => t.discSubtitle,
      CloudMergeField.label => t.label,
      CloudMergeField.catalogNumber => t.catalogNumber,
      CloudMergeField.composer => t.composer,
      CloudMergeField.conductor => t.conductor,
      CloudMergeField.orchestra => t.orchestra,
      CloudMergeField.performer => t.performer,
      CloudMergeField.work => t.work,
    };
  }

  String? incomingValue(CloudTrackCandidateDto? ct, CloudMergeField field) {
    if (ct == null) return null;
    return switch (field) {
      CloudMergeField.title => ct.title,
      CloudMergeField.artist => ct.artist ?? release.albumArtist,
      CloudMergeField.albumArtist => release.albumArtist,
      CloudMergeField.album => release.title,
      CloudMergeField.date => release.date,
      CloudMergeField.year => release.year?.toString(),
      CloudMergeField.genre => release.genre,
      CloudMergeField.trackNumber => ct.trackNumber.toString(),
      CloudMergeField.totalTracks => ct.totalTracksOnDisc?.toString(),
      CloudMergeField.discNumber => ct.discNumber.toString(),
      CloudMergeField.totalDiscs => release.totalDiscs.toString(),
      CloudMergeField.discSubtitle => ct.discSubtitle,
      CloudMergeField.label => release.label,
      CloudMergeField.catalogNumber => release.catalogNumber,
      CloudMergeField.composer => ct.composer,
      CloudMergeField.conductor => ct.conductor,
      CloudMergeField.orchestra => ct.orchestra,
      CloudMergeField.performer => ct.performer,
      CloudMergeField.work => ct.work,
    };
  }

  bool hasValue(String? val) => val != null && val.trim().isNotEmpty;

  bool isDiff(int rowIndex, CloudMergeField field) {
    final row = rows[rowIndex];
    final inc = incomingValue(cloudTrackForRow(rowIndex), field);
    if (!hasValue(inc)) return false;
    final loc = localValue(row.localTrack, field);
    return loc != inc;
  }

  bool isProtectedLocalKept(int rowIndex, CloudMergeField field) {
    if (!protectedClassicalFields.contains(field)) return false;
    final row = rows[rowIndex];
    final loc = localValue(row.localTrack, field);
    final inc = incomingValue(cloudTrackForRow(rowIndex), field);
    return hasValue(loc) &&
        hasValue(inc) &&
        loc != inc &&
        !row.checkedFields.contains(field);
  }

  void applyPreset(CloudMergePreset preset) {
    for (var i = 0; i < rows.length; i++) {
      final row = rows[i];
      row.checkedFields.clear();
      if (preset == CloudMergePreset.clearAll) continue;
      final ct = cloudTrackForRow(i);
      if (ct == null) continue;

      for (final field in CloudMergeField.values) {
        final inc = incomingValue(ct, field);
        if (!hasValue(inc)) continue;
        final loc = localValue(row.localTrack, field);
        if (loc == inc) continue;

        final shouldCheck = switch (preset) {
          CloudMergePreset.selectAll => true,
          CloudMergePreset.fillMissingOnly => !hasValue(loc),
          CloudMergePreset.standardProtectClassical =>
            !protectedClassicalFields.contains(field) || !hasValue(loc),
          CloudMergePreset.clearAll => false,
        };
        if (shouldCheck) {
          row.checkedFields.add(field);
        }
      }
    }
  }

  void setTrackIncluded(int rowIndex, bool included) {
    rows[rowIndex].included = included;
  }

  void setTrackMatch(int rowIndex, int? cloudIndex) {
    rows[rowIndex].matchedCloudIndex = cloudIndex;
    rows[rowIndex].included = cloudIndex != null;
  }

  void toggleCell(int rowIndex, CloudMergeField field, bool checked) {
    if (checked) {
      rows[rowIndex].checkedFields.add(field);
    } else {
      rows[rowIndex].checkedFields.remove(field);
    }
  }

  void toggleColumn(CloudMergeField field, bool checked) {
    for (var i = 0; i < rows.length; i++) {
      if (!rows[i].included) continue;
      final inc = incomingValue(cloudTrackForRow(i), field);
      if (!hasValue(inc)) continue;
      toggleCell(i, field, checked);
    }
  }

  bool isColumnChecked(CloudMergeField field) {
    var anyEligible = false;
    for (var i = 0; i < rows.length; i++) {
      if (!rows[i].included) continue;
      final inc = incomingValue(cloudTrackForRow(i), field);
      if (!hasValue(inc)) continue;
      anyEligible = true;
      if (!rows[i].checkedFields.contains(field)) return false;
    }
    return anyEligible;
  }

  int get selectedPatchCount {
    var count = 0;
    for (var i = 0; i < rows.length; i++) {
      if (rows[i].included && rows[i].checkedFields.isNotEmpty) {
        count++;
      }
    }
    return count;
  }

  List<PerTrackTagPatchDto> buildPerTrackPatches({
    bool includeProviderIds = true,
  }) {
    final out = <PerTrackTagPatchDto>[];

    for (var i = 0; i < rows.length; i++) {
      final row = rows[i];
      if (!row.included) continue;
      final ct = cloudTrackForRow(i);
      if (ct == null) continue;
      if (row.checkedFields.isEmpty && !includeProviderIds) continue;

      StringPatchDto strPatch(CloudMergeField f) {
        if (!row.checkedFields.contains(f)) {
          return const StringPatchDto(kind: PatchKindDto.keep, value: null);
        }
        final v = incomingValue(ct, f);
        if (!hasValue(v)) {
          return const StringPatchDto(kind: PatchKindDto.keep, value: null);
        }
        return StringPatchDto(kind: PatchKindDto.set_, value: v);
      }

      IntPatchDto intPatch(CloudMergeField f) {
        if (!row.checkedFields.contains(f)) {
          return const IntPatchDto(kind: PatchKindDto.keep, value: null);
        }
        final v = int.tryParse(incomingValue(ct, f) ?? '');
        if (v == null) {
          return const IntPatchDto(kind: PatchKindDto.keep, value: null);
        }
        return IntPatchDto(kind: PatchKindDto.set_, value: v);
      }

      UintPatchDto uintPatch(CloudMergeField f) {
        if (!row.checkedFields.contains(f)) {
          return const UintPatchDto(kind: PatchKindDto.keep, value: null);
        }
        final v = int.tryParse(incomingValue(ct, f) ?? '');
        if (v == null || v < 0) {
          return const UintPatchDto(kind: PatchKindDto.keep, value: null);
        }
        return UintPatchDto(kind: PatchKindDto.set_, value: v);
      }

      final extraSet = <ExtraTagEntryDto>[];
      if (includeProviderIds) {
        if (release.provider == CloudProviderDto.musicBrainz) {
          if (hasValue(release.releaseMbid)) {
            extraSet.add(
              ExtraTagEntryDto(
                key: 'MUSICBRAINZ_ALBUMID',
                values: <String>[release.releaseMbid!],
              ),
            );
          }
          if (hasValue(release.artistMbid)) {
            extraSet.add(
              ExtraTagEntryDto(
                key: 'MUSICBRAINZ_ALBUMARTISTID',
                values: <String>[release.artistMbid!],
              ),
            );
          }
          if (hasValue(ct.recordingMbid)) {
            extraSet.add(
              ExtraTagEntryDto(
                key: 'MUSICBRAINZ_TRACKID',
                values: <String>[ct.recordingMbid!],
              ),
            );
          }
        } else if (release.provider == CloudProviderDto.discogs &&
            hasValue(release.releaseId)) {
          extraSet.add(
            ExtraTagEntryDto(
              key: 'DISCOGS_RELEASE_ID',
              values: <String>[release.releaseId],
            ),
          );
        }
      }

      if (row.checkedFields.isEmpty && extraSet.isEmpty) continue;

      out.add(
        PerTrackTagPatchDto(
          trackId: row.localTrack.id,
          patch: TagPatchDto(
            title: strPatch(CloudMergeField.title),
            artist: strPatch(CloudMergeField.artist),
            albumArtist: strPatch(CloudMergeField.albumArtist),
            album: strPatch(CloudMergeField.album),
            genre: strPatch(CloudMergeField.genre),
            year: intPatch(CloudMergeField.year),
            date: strPatch(CloudMergeField.date),
            trackNumber: uintPatch(CloudMergeField.trackNumber),
            totalTracks: uintPatch(CloudMergeField.totalTracks),
            discNumber: uintPatch(CloudMergeField.discNumber),
            totalDiscs: uintPatch(CloudMergeField.totalDiscs),
            composer: strPatch(CloudMergeField.composer),
            conductor: strPatch(CloudMergeField.conductor),
            performer: strPatch(CloudMergeField.performer),
            orchestra: strPatch(CloudMergeField.orchestra),
            work: strPatch(CloudMergeField.work),
            movement: const StringPatchDto(kind: PatchKindDto.keep, value: null),
            discSubtitle: strPatch(CloudMergeField.discSubtitle),
            grouping: const StringPatchDto(kind: PatchKindDto.keep, value: null),
            label: strPatch(CloudMergeField.label),
            catalogNumber: strPatch(CloudMergeField.catalogNumber),
            comment: const StringPatchDto(kind: PatchKindDto.keep, value: null),
            compilation: const BoolPatchDto(kind: PatchKindDto.keep),
          ),
          extraSet: extraSet,
        ),
      );
    }

    return out;
  }
}
