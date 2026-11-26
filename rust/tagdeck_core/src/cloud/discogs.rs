use serde_json::Value;

use crate::cloud::{
    http_get_json, join_opt_csv, push_unique_csv, url_encode, CloudConfig, CloudProvider,
    CloudReleaseDetail, CloudReleaseSummary, CloudSearchQuery, CloudTrackCandidate,
    CoverArtCandidate,
};
use crate::error::{Result, TagDeckError};

pub fn search_releases(
    cfg: &CloudConfig,
    query: &CloudSearchQuery,
) -> Result<Vec<CloudReleaseSummary>> {
    let token = cfg
        .discogs_token
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            TagDeckError::InvalidConfig(
                "Discogs search requires a Personal Access Token (configure in Cloud & LMS Settings)"
                    .to_string(),
            )
        })?;

    let mut params = vec!["type=release".to_string()];
    if let Some(ref artist) = query.artist {
        let t = artist.trim();
        if !t.is_empty() {
            params.push(format!("artist={}", url_encode(t)));
        }
    }
    if let Some(ref album) = query.album {
        let t = album.trim();
        if !t.is_empty() {
            params.push(format!("release_title={}", url_encode(t)));
        }
    }
    if let Some(ref catno) = query.catalog_number {
        let t = catno.trim();
        if !t.is_empty() {
            params.push(format!("catno={}", url_encode(t)));
        }
    }
    if let Some(ref q) = query.query {
        let t = q.trim();
        if !t.is_empty() {
            params.push(format!("q={}", url_encode(t)));
        }
    }
    if params.len() == 1 {
        return Err(TagDeckError::InvalidConfig(
            "Provide at least an artist, album, catalog number, or search query".to_string(),
        ));
    }

    let per_page = query.limit.clamp(1, 25);
    params.push(format!("per_page={per_page}"));

    let base = cfg.discogs_base_url.trim_end_matches('/');
    let url = format!("{base}/database/search?{}", params.join("&"));
    let auth_val = format!("Discogs token={token}");

    let (_, json) = http_get_json(
        cfg,
        CloudProvider::Discogs.rate_key(),
        &url,
        Some(("Authorization", &auth_val)),
        false,
    )?;

    let results = json
        .get("results")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut out = Vec::with_capacity(results.len());
    for (idx, item) in results.iter().enumerate() {
        let id = item
            .get("id")
            .and_then(|v| {
                v.as_u64()
                    .map(|n| n.to_string())
                    .or_else(|| v.as_str().map(ToOwned::to_owned))
            })
            .unwrap_or_default();
        if id.is_empty() {
            continue;
        }
        let raw_title = str_field(item, "title").unwrap_or_else(|| "Untitled".to_string());
        let (artist, title) = split_discogs_search_title(&raw_title);
        let date = item
            .get("year")
            .and_then(|v| {
                v.as_u64()
                    .map(|n| n.to_string())
                    .or_else(|| v.as_str().map(ToOwned::to_owned))
            });
        let country = str_field(item, "country");
        let label = item
            .get("label")
            .and_then(|v| v.as_array())
            .and_then(|arr| arr.first())
            .and_then(|v| v.as_str())
            .map(clean_discogs_artist_name);
        let catalog_number = str_field(item, "catno");

        out.push(CloudReleaseSummary {
            provider: CloudProvider::Discogs,
            release_id: id,
            title,
            artist,
            date,
            country,
            label,
            catalog_number,
            disc_count: 1,
            track_count: 0,
            score: (100usize.saturating_sub(idx * 4)).max(50) as u32,
        });
    }

    Ok(out)
}

pub fn fetch_release_detail(cfg: &CloudConfig, release_id: &str) -> Result<CloudReleaseDetail> {
    let trimmed_id = release_id.trim();
    if trimmed_id.is_empty() {
        return Err(TagDeckError::InvalidConfig(
            "Discogs release ID cannot be empty".to_string(),
        ));
    }
    let base = cfg.discogs_base_url.trim_end_matches('/');
    let url = format!("{base}/releases/{}", url_encode(trimmed_id));
    let auth_val = cfg
        .discogs_token
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|t| format!("Discogs token={t}"));
    let extra_header = auth_val.as_deref().map(|v| ("Authorization", v));

    let (_, rel) = http_get_json(
        cfg,
        CloudProvider::Discogs.rate_key(),
        &url,
        extra_header,
        false,
    )?;

    let title = str_field(&rel, "title").unwrap_or_else(|| "Untitled".to_string());
    let album_artist = parse_discogs_artists(rel.get("artists"));
    let year = rel.get("year").and_then(|v| v.as_i64()).map(|y| y as i32);
    let date = str_field(&rel, "released").or_else(|| year.map(|y| y.to_string()));
    let country = str_field(&rel, "country");
    let genre = rel
        .get("genres")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.first())
        .and_then(|v| v.as_str())
        .map(ToOwned::to_owned);

    let (label, catalog_number) = parse_discogs_labels(rel.get("labels"));

    let mut rel_composers = Vec::new();
    let mut rel_conductors = Vec::new();
    let mut rel_orchestras = Vec::new();
    let mut rel_performers = Vec::new();
    extract_extraartists(
        rel.get("extraartists"),
        &mut rel_composers,
        &mut rel_conductors,
        &mut rel_orchestras,
        &mut rel_performers,
    );

    let raw_tracks = rel
        .get("tracklist")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut tracks = Vec::new();
    let mut current_heading: Option<String> = None;
    let mut max_disc = 1u32;
    let mut per_disc_seq: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();

    for tr in raw_tracks {
        let type_str = str_field(&tr, "type_").unwrap_or_else(|| "track".to_string());
        if type_str == "heading" {
            current_heading = str_field(&tr, "title");
            continue;
        }
        if type_str == "index" {
            if let Some(sub) = tr.get("sub_tracks").and_then(|v| v.as_array()) {
                let work_name = str_field(&tr, "title");
                for sub_tr in sub {
                    push_discogs_track(
                        sub_tr,
                        work_name.as_deref().or(current_heading.as_deref()),
                        &album_artist,
                        (&rel_composers, &rel_conductors, &rel_orchestras, &rel_performers),
                        &mut per_disc_seq,
                        &mut max_disc,
                        &mut tracks,
                    );
                }
                continue;
            }
        }

        push_discogs_track(
            &tr,
            current_heading.as_deref(),
            &album_artist,
            (&rel_composers, &rel_conductors, &rel_orchestras, &rel_performers),
            &mut per_disc_seq,
            &mut max_disc,
            &mut tracks,
        );
    }

    // Fill total_tracks_on_disc now that all tracks are parsed
    for t in &mut tracks {
        t.total_tracks_on_disc = per_disc_seq.get(&t.disc_number).copied();
    }

    let cover_art_urls = parse_discogs_images(rel.get("images"));

    Ok(CloudReleaseDetail {
        provider: CloudProvider::Discogs,
        release_id: trimmed_id.to_string(),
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
        total_discs: max_disc.max(1),
        country,
        release_mbid: None,
        artist_mbid: None,
        tracks,
        cover_art_urls,
    })
}

fn push_discogs_track(
    tr: &Value,
    heading: Option<&str>,
    album_artist: &str,
    rel_credits: (&[String], &[String], &[String], &[String]),
    per_disc_seq: &mut std::collections::HashMap<u32, u32>,
    max_disc: &mut u32,
    tracks: &mut Vec<CloudTrackCandidate>,
) {
    let pos = str_field(tr, "position").unwrap_or_default();
    let (disc_number, parsed_track_no) = parse_discogs_position(&pos);
    let seq = per_disc_seq.entry(disc_number).or_insert(0);
    *seq += 1;
    let track_number = parsed_track_no.unwrap_or(*seq);
    *max_disc = (*max_disc).max(disc_number);

    let title = str_field(tr, "title").unwrap_or_else(|| "Untitled".to_string());
    let tr_artist = parse_discogs_artists(tr.get("artists"));
    let artist = if !tr_artist.is_empty() {
        Some(tr_artist)
    } else if !album_artist.is_empty() {
        Some(album_artist.to_string())
    } else {
        None
    };
    let duration_ms = str_field(tr, "duration").and_then(|d| parse_mm_ss(&d));

    let mut composers = Vec::new();
    let mut conductors = Vec::new();
    let mut orchestras = Vec::new();
    let mut performers = Vec::new();
    extract_extraartists(
        tr.get("extraartists"),
        &mut composers,
        &mut conductors,
        &mut orchestras,
        &mut performers,
    );
    if composers.is_empty() {
        composers = rel_credits.0.to_vec();
    }
    if conductors.is_empty() {
        conductors = rel_credits.1.to_vec();
    }
    if orchestras.is_empty() {
        orchestras = rel_credits.2.to_vec();
    }
    if performers.is_empty() {
        performers = rel_credits.3.to_vec();
    }

    tracks.push(CloudTrackCandidate {
        disc_number,
        track_number,
        total_tracks_on_disc: None,
        disc_subtitle: None,
        title,
        artist,
        duration_ms,
        composer: join_opt_csv(composers),
        conductor: join_opt_csv(conductors),
        orchestra: join_opt_csv(orchestras),
        performer: join_opt_csv(performers),
        work: heading.map(ToOwned::to_owned),
        recording_mbid: None,
    });
}

fn str_field(obj: &Value, key: &str) -> Option<String> {
    obj.get(key)
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

pub fn clean_discogs_artist_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(open) = trimmed.rfind(" (") {
        if trimmed.ends_with(')') {
            let inside = &trimmed[open + 2..trimmed.len() - 1];
            if !inside.is_empty() && inside.chars().all(|c| c.is_ascii_digit()) {
                return trimmed[..open].trim().to_string();
            }
        }
    }
    trimmed.to_string()
}

fn split_discogs_search_title(raw: &str) -> (String, String) {
    if let Some((left, right)) = raw.split_once(" - ") {
        (clean_discogs_artist_name(left), right.trim().to_string())
    } else {
        ("Unknown Artist".to_string(), raw.trim().to_string())
    }
}

fn parse_discogs_artists(val: Option<&Value>) -> String {
    let Some(arr) = val.and_then(|v| v.as_array()) else {
        return String::new();
    };
    let mut out = String::new();
    for (idx, item) in arr.iter().enumerate() {
        let name = str_field(item, "anv")
            .or_else(|| str_field(item, "name"))
            .map(|s| clean_discogs_artist_name(&s))
            .unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        out.push_str(&name);
        if let Some(join) = str_field(item, "join") {
            out.push(' ');
            out.push_str(&join);
            out.push(' ');
        } else if idx + 1 < arr.len() {
            out.push_str(", ");
        }
    }
    out.trim().to_string()
}

fn parse_discogs_labels(val: Option<&Value>) -> (Option<String>, Option<String>) {
    let Some(arr) = val.and_then(|v| v.as_array()) else {
        return (None, None);
    };
    for item in arr {
        let label = str_field(item, "name").map(|s| clean_discogs_artist_name(&s));
        let catno = str_field(item, "catno");
        if label.is_some() || catno.is_some() {
            return (label, catno);
        }
    }
    (None, None)
}

fn extract_extraartists(
    val: Option<&Value>,
    composers: &mut Vec<String>,
    conductors: &mut Vec<String>,
    orchestras: &mut Vec<String>,
    performers: &mut Vec<String>,
) {
    let Some(arr) = val.and_then(|v| v.as_array()) else {
        return;
    };
    for item in arr {
        let role = str_field(item, "role")
            .unwrap_or_default()
            .to_ascii_lowercase();
        let Some(name) = str_field(item, "name").map(|s| clean_discogs_artist_name(&s)) else {
            continue;
        };
        if role.contains("compos") || role.contains("written-by") || role.contains("written by") {
            push_unique_csv(composers, &name);
        } else if role.contains("conductor") {
            push_unique_csv(conductors, &name);
        } else if role.contains("orchestra") || role.contains("ensemble") {
            push_unique_csv(orchestras, &name);
        } else if role.contains("performer")
            || role.contains("soloist")
            || role.contains("piano")
            || role.contains("violin")
            || role.contains("cello")
            || role.contains("vocals")
        {
            push_unique_csv(performers, &name);
        }
    }
}

pub fn parse_discogs_position(pos: &str) -> (u32, Option<u32>) {
    let clean = pos.trim().to_ascii_uppercase();
    if clean.is_empty() {
        return (1, None);
    }
    let stripped = clean.strip_prefix("CD").unwrap_or(&clean);
    for sep in ['-', '.'] {
        if let Some((left, right)) = stripped.split_once(sep) {
            let d = left
                .trim_matches(|c: char| !c.is_ascii_digit())
                .parse::<u32>()
                .ok();
            let t = right
                .trim_matches(|c: char| !c.is_ascii_digit())
                .parse::<u32>()
                .ok();
            if let Some(disc) = d {
                return (disc.max(1), t);
            }
        }
    }
    if let Ok(track) = stripped.parse::<u32>() {
        return (1, Some(track));
    }
    let digits: String = stripped.chars().filter(|c| c.is_ascii_digit()).collect();
    (1, digits.parse::<u32>().ok())
}

fn parse_mm_ss(raw: &str) -> Option<u64> {
    let (m_str, s_str) = raw.trim().split_once(':')?;
    let m: u64 = m_str.trim().parse().ok()?;
    let s: u64 = s_str.trim().parse().ok()?;
    Some((m * 60 + s) * 1000)
}

fn parse_discogs_images(val: Option<&Value>) -> Vec<CoverArtCandidate> {
    let Some(arr) = val.and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in arr {
        let image_url = match str_field(item, "uri") {
            Some(u) => u,
            None => continue,
        };
        let img_type = str_field(item, "type").unwrap_or_else(|| "secondary".to_string());
        let is_front = img_type.eq_ignore_ascii_case("primary");
        let thumb = str_field(item, "uri150");
        let width = item.get("width").and_then(|v| v.as_u64()).map(|n| n as u32);
        let height = item
            .get("height")
            .and_then(|v| v.as_u64())
            .map(|n| n as u32);

        out.push(CoverArtCandidate {
            provider: CloudProvider::Discogs,
            image_url,
            thumbnail_url: thumb,
            is_front,
            types: vec![if is_front {
                "Front".to_string()
            } else {
                img_type
            }],
            width,
            height,
        });
    }
    out
}
