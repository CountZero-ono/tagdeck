use serde_json::Value;

use crate::cloud::{
    http_get_json, join_opt_csv, push_unique_csv, url_encode, CloudConfig, CloudProvider,
    CloudReleaseDetail, CloudReleaseSummary, CloudSearchQuery, CloudTrackCandidate,
};
use crate::error::{Result, TagDeckError};
use crate::model::parse_year_prefix;

pub fn search_releases(
    cfg: &CloudConfig,
    query: &CloudSearchQuery,
) -> Result<Vec<CloudReleaseSummary>> {
    let lucene = build_lucene_query(query)?;
    let limit = query.limit.clamp(1, 25);
    let base = cfg.musicbrainz_base_url.trim_end_matches('/');
    let url = format!(
        "{base}/ws/2/release?query={}&fmt=json&limit={limit}",
        url_encode(&lucene)
    );

    let (_, json) = http_get_json(cfg, CloudProvider::MusicBrainz.rate_key(), &url, None, false)?;
    let releases = json
        .get("releases")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut out = Vec::with_capacity(releases.len());
    for rel in releases {
        let id = str_field(&rel, "id").unwrap_or_default();
        if id.is_empty() {
            continue;
        }
        let title = str_field(&rel, "title").unwrap_or_else(|| "Untitled".to_string());
        let (artist, _) = parse_artist_credit(rel.get("artist-credit"));
        let date = str_field(&rel, "date");
        let country = str_field(&rel, "country");
        let (label, catalog_number) = parse_label_info(rel.get("label-info"));
        let media = rel.get("media").and_then(|v| v.as_array());
        let disc_count = media.map(|m| m.len() as u32).unwrap_or(1).max(1);
        let track_count = rel
            .get("track-count")
            .and_then(|v| v.as_u64())
            .map(|v| v as u32)
            .unwrap_or_else(|| {
                media
                    .map(|ms| {
                        ms.iter()
                            .filter_map(|m| m.get("track-count").and_then(|c| c.as_u64()))
                            .sum::<u64>() as u32
                    })
                    .unwrap_or(0)
            });
        let score = rel
            .get("score")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u32;

        out.push(CloudReleaseSummary {
            provider: CloudProvider::MusicBrainz,
            release_id: id,
            title,
            artist: if artist.is_empty() {
                "Unknown Artist".to_string()
            } else {
                artist
            },
            date,
            country,
            label,
            catalog_number,
            disc_count,
            track_count,
            score,
        });
    }

    Ok(out)
}

pub fn fetch_release_detail(cfg: &CloudConfig, mbid: &str) -> Result<CloudReleaseDetail> {
    let trimmed_id = mbid.trim();
    if trimmed_id.is_empty() {
        return Err(TagDeckError::InvalidConfig(
            "MusicBrainz release MBID cannot be empty".to_string(),
        ));
    }
    let base = cfg.musicbrainz_base_url.trim_end_matches('/');
    let url = format!(
        "{base}/ws/2/release/{}?inc=recordings+artists+labels+release-groups+artist-rels+work-rels+recording-level-rels+work-level-rels&fmt=json",
        url_encode(trimmed_id)
    );

    let (_, rel) = http_get_json(cfg, CloudProvider::MusicBrainz.rate_key(), &url, None, false)?;
    let release_id = str_field(&rel, "id").unwrap_or_else(|| trimmed_id.to_string());
    let title = str_field(&rel, "title").unwrap_or_else(|| "Untitled".to_string());
    let (album_artist, artist_mbid) = parse_artist_credit(rel.get("artist-credit"));
    let date = str_field(&rel, "date");
    let year = date.as_deref().and_then(parse_year_prefix);
    let country = str_field(&rel, "country");
    let (label, catalog_number) = parse_label_info(rel.get("label-info"));
    let genre = parse_primary_genre(&rel);

    let mut rel_composers = Vec::new();
    let mut rel_conductors = Vec::new();
    let mut rel_orchestras = Vec::new();
    let mut rel_performers = Vec::new();
    let mut rel_works = Vec::new();
    extract_relations_into(
        rel.get("relations"),
        &mut rel_composers,
        &mut rel_conductors,
        &mut rel_orchestras,
        &mut rel_performers,
        &mut rel_works,
    );

    let media = rel
        .get("media")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let total_discs = (media.len() as u32).max(1);
    let mut tracks = Vec::new();

    for (m_idx, medium) in media.iter().enumerate() {
        let disc_number = medium
            .get("position")
            .and_then(|v| v.as_u64())
            .map(|v| v as u32)
            .unwrap_or((m_idx + 1) as u32);
        let disc_subtitle = str_field(medium, "title");
        let raw_tracks = medium
            .get("tracks")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let total_tracks_on_disc = Some(
            medium
                .get("track-count")
                .and_then(|v| v.as_u64())
                .map(|v| v as u32)
                .unwrap_or(raw_tracks.len() as u32),
        );

        for (t_idx, tr) in raw_tracks.iter().enumerate() {
            let track_number = tr
                .get("position")
                .and_then(|v| v.as_u64())
                .map(|v| v as u32)
                .or_else(|| str_field(tr, "number").and_then(|s| s.parse::<u32>().ok()))
                .unwrap_or((t_idx + 1) as u32);

            let rec = tr.get("recording").unwrap_or(&Value::Null);
            let tr_title = str_field(tr, "title")
                .or_else(|| str_field(rec, "title"))
                .unwrap_or_else(|| "Untitled".to_string());
            let (tr_artist, _) = parse_artist_credit(tr.get("artist-credit"));
            let (rec_artist, _) = parse_artist_credit(rec.get("artist-credit"));
            let artist = if !tr_artist.is_empty() {
                Some(tr_artist)
            } else if !rec_artist.is_empty() {
                Some(rec_artist)
            } else if !album_artist.is_empty() {
                Some(album_artist.clone())
            } else {
                None
            };
            let duration_ms = tr
                .get("length")
                .and_then(|v| v.as_u64())
                .or_else(|| rec.get("length").and_then(|v| v.as_u64()));
            let recording_mbid = str_field(rec, "id");

            let mut composers = Vec::new();
            let mut conductors = Vec::new();
            let mut orchestras = Vec::new();
            let mut performers = Vec::new();
            let mut works = Vec::new();

            extract_relations_into(
                rec.get("relations"),
                &mut composers,
                &mut conductors,
                &mut orchestras,
                &mut performers,
                &mut works,
            );

            if composers.is_empty() {
                composers = rel_composers.clone();
            }
            if conductors.is_empty() {
                conductors = rel_conductors.clone();
            }
            if orchestras.is_empty() {
                orchestras = rel_orchestras.clone();
            }
            if performers.is_empty() {
                performers = rel_performers.clone();
            }
            if works.is_empty() {
                works = rel_works.clone();
            }

            tracks.push(CloudTrackCandidate {
                disc_number,
                track_number,
                total_tracks_on_disc,
                disc_subtitle: disc_subtitle.clone(),
                title: tr_title,
                artist,
                duration_ms,
                composer: join_opt_csv(composers),
                conductor: join_opt_csv(conductors),
                orchestra: join_opt_csv(orchestras),
                performer: join_opt_csv(performers),
                work: join_opt_csv(works),
                recording_mbid,
            });
        }
    }

    Ok(CloudReleaseDetail {
        provider: CloudProvider::MusicBrainz,
        release_id: release_id.clone(),
        title,
        album_artist: if album_artist.is_empty() {
            "Unknown Artist".to_string()
        } else {
            album_artist
        },
        date,
        year,
        genre,
        label,
        catalog_number,
        total_discs,
        country,
        release_mbid: Some(release_id),
        artist_mbid,
        tracks,
        cover_art_urls: Vec::new(),
    })
}

fn build_lucene_query(query: &CloudSearchQuery) -> Result<String> {
    let mut parts = Vec::new();
    if let Some(ref artist) = query.artist {
        let t = artist.trim();
        if !t.is_empty() {
            parts.push(format!("artist:\"{}\"", escape_lucene(t)));
        }
    }
    if let Some(ref album) = query.album {
        let t = album.trim();
        if !t.is_empty() {
            parts.push(format!("release:\"{}\"", escape_lucene(t)));
        }
    }
    if let Some(ref catno) = query.catalog_number {
        let t = catno.trim();
        if !t.is_empty() {
            parts.push(format!("catno:\"{}\"", escape_lucene(t)));
        }
    }
    if let Some(ref q) = query.query {
        let t = q.trim();
        if !t.is_empty() {
            parts.push(t.to_string());
        }
    }
    if parts.is_empty() {
        return Err(TagDeckError::InvalidConfig(
            "Provide at least an artist, album, catalog number, or search query".to_string(),
        ));
    }
    Ok(parts.join(" AND "))
}

fn escape_lucene(raw: &str) -> String {
    raw.replace('\\', "\\\\").replace('"', "\\\"")
}

fn str_field(obj: &Value, key: &str) -> Option<String> {
    obj.get(key)
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

fn parse_artist_credit(credit_val: Option<&Value>) -> (String, Option<String>) {
    let Some(arr) = credit_val.and_then(|v| v.as_array()) else {
        return (String::new(), None);
    };
    let mut joined = String::new();
    let mut first_mbid = None;
    for entry in arr {
        let name = str_field(entry, "name")
            .or_else(|| entry.get("artist").and_then(|a| str_field(a, "name")))
            .unwrap_or_default();
        if first_mbid.is_none() {
            first_mbid = entry.get("artist").and_then(|a| str_field(a, "id"));
        }
        joined.push_str(&name);
        if let Some(jp) = entry.get("joinphrase").and_then(|v| v.as_str()) {
            joined.push_str(jp);
        }
    }
    (joined.trim().to_string(), first_mbid)
}

fn parse_label_info(label_info_val: Option<&Value>) -> (Option<String>, Option<String>) {
    let Some(arr) = label_info_val.and_then(|v| v.as_array()) else {
        return (None, None);
    };
    let mut label = None;
    let mut catno = None;
    for item in arr {
        if label.is_none() {
            label = item.get("label").and_then(|l| str_field(l, "name"));
        }
        if catno.is_none() {
            catno = str_field(item, "catalog-number");
        }
        if label.is_some() && catno.is_some() {
            break;
        }
    }
    (label, catno)
}

fn parse_primary_genre(rel: &Value) -> Option<String> {
    let from_tags = |obj: &Value, key: &str| -> Option<String> {
        obj.get(key)?
            .as_array()?
            .iter()
            .filter_map(|item| str_field(item, "name"))
            .next()
    };
    from_tags(rel, "genres")
        .or_else(|| rel.get("release-group").and_then(|rg| from_tags(rg, "genres")))
        .or_else(|| from_tags(rel, "tags"))
        .or_else(|| rel.get("release-group").and_then(|rg| from_tags(rg, "tags")))
}

fn extract_relations_into(
    rels_val: Option<&Value>,
    composers: &mut Vec<String>,
    conductors: &mut Vec<String>,
    orchestras: &mut Vec<String>,
    performers: &mut Vec<String>,
    works: &mut Vec<String>,
) {
    let Some(rels) = rels_val.and_then(|v| v.as_array()) else {
        return;
    };
    for rel in rels {
        let rel_type = str_field(rel, "type")
            .unwrap_or_default()
            .to_ascii_lowercase();
        let target_type = str_field(rel, "target-type")
            .unwrap_or_default()
            .to_ascii_lowercase();

        if target_type == "work" || rel.get("work").is_some() {
            if let Some(work) = rel.get("work") {
                if rel_type == "performance" || rel_type == "medley" || rel_type.is_empty() {
                    if let Some(w_title) = str_field(work, "title") {
                        push_unique_csv(works, &w_title);
                    }
                }
                extract_work_relations(work.get("relations"), composers);
            }
            continue;
        }

        if let Some(artist_name) = rel.get("artist").and_then(|a| str_field(a, "name")) {
            let attrs: Vec<String> = rel
                .get("attributes")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str())
                        .map(|s| s.to_ascii_lowercase())
                        .collect()
                })
                .unwrap_or_default();

            let is_orchestra = attrs
                .iter()
                .any(|a| a.contains("orchestra") || a.contains("ensemble"));

            match rel_type.as_str() {
                "composer" | "writer" => push_unique_csv(composers, &artist_name),
                "conductor" => push_unique_csv(conductors, &artist_name),
                "orchestra" | "ensemble" => push_unique_csv(orchestras, &artist_name),
                "instrument" | "vocal" | "performer" | "performing orchestra" => {
                    if is_orchestra || rel_type == "performing orchestra" {
                        push_unique_csv(orchestras, &artist_name);
                    } else {
                        push_unique_csv(performers, &artist_name);
                    }
                }
                _ => {}
            }
        }
    }
}

fn extract_work_relations(rels_val: Option<&Value>, composers: &mut Vec<String>) {
    let Some(rels) = rels_val.and_then(|v| v.as_array()) else {
        return;
    };
    for rel in rels {
        let rel_type = str_field(rel, "type")
            .unwrap_or_default()
            .to_ascii_lowercase();
        if matches!(rel_type.as_str(), "composer" | "writer") {
            if let Some(name) = rel.get("artist").and_then(|a| str_field(a, "name")) {
                push_unique_csv(composers, &name);
            }
        }
    }
}
