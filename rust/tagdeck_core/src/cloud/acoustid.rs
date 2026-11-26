use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

use crate::cloud::{
    http_get_json, url_encode, CloudConfig, CloudProvider, CloudReleaseSummary, FpcalcStatus,
};
use crate::error::{Result, TagDeckError};

pub fn detect_fpcalc(custom_path: Option<&str>) -> FpcalcStatus {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Some(custom) = custom_path.map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(output) = Command::new(custom).arg("-version").output() {
            if output.status.success() {
                let ver_raw = String::from_utf8_lossy(&output.stdout).trim().to_string();
                return FpcalcStatus {
                    available: true,
                    resolved_path: Some(custom.to_string()),
                    version: (!ver_raw.is_empty()).then_some(ver_raw),
                    message: "Chromaprint fpcalc ready".to_string(),
                };
            }
        }
        return FpcalcStatus {
            available: false,
            resolved_path: None,
            version: None,
            message: format!("Configured fpcalc path not executable: {custom}"),
        };
    }

    let bin_name = if cfg!(windows) { "fpcalc.exe" } else { "fpcalc" };
    candidates.push(PathBuf::from(bin_name));

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join(bin_name));
        }
    }

    #[cfg(not(windows))]
    {
        candidates.push(PathBuf::from("/usr/bin/fpcalc"));
        candidates.push(PathBuf::from("/usr/local/bin/fpcalc"));
        candidates.push(PathBuf::from("/opt/homebrew/bin/fpcalc"));
    }

    for cand in candidates {
        if let Ok(output) = Command::new(&cand).arg("-version").output() {
            if output.status.success() {
                let ver_raw = String::from_utf8_lossy(&output.stdout).trim().to_string();
                let version = if ver_raw.is_empty() {
                    None
                } else {
                    Some(ver_raw)
                };
                return FpcalcStatus {
                    available: true,
                    resolved_path: Some(cand.to_string_lossy().into_owned()),
                    version,
                    message: "Chromaprint fpcalc ready".to_string(),
                };
            }
        }
    }

    FpcalcStatus {
        available: false,
        resolved_path: None,
        version: None,
        message: "fpcalc not found. Install Chromaprint or set fpcalc path in Integrations Settings.".to_string(),
    }
}

pub fn fingerprint_audio(custom_path: Option<&str>, audio_path: &Path) -> Result<(u64, String)> {
    let status = detect_fpcalc(custom_path);
    let bin = status
        .resolved_path
        .ok_or_else(|| TagDeckError::ExternalTool(status.message))?;

    let output = Command::new(&bin)
        .arg("-json")
        .arg(audio_path)
        .output()
        .map_err(|e| TagDeckError::ExternalTool(format!("Failed to spawn {bin}: {e}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(TagDeckError::ExternalTool(format!(
            "fpcalc failed on '{}': {stderr}",
            audio_path.display()
        )));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    if let Ok(val) = serde_json::from_str::<Value>(&stdout) {
        let dur = val
            .get("duration")
            .and_then(|v| v.as_f64().map(|f| f.round() as u64).or_else(|| v.as_u64()));
        let fp = val
            .get("fingerprint")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        if let (Some(d), Some(f)) = (dur, fp) {
            return Ok((d, f));
        }
    }

    // Fallback for older fpcalc text output
    let mut duration: Option<u64> = None;
    let mut fingerprint: Option<String> = None;
    for line in stdout.lines() {
        if let Some(rest) = line.strip_prefix("DURATION=") {
            duration = rest.trim().parse::<f64>().ok().map(|f| f.round() as u64);
        } else if let Some(rest) = line.strip_prefix("FINGERPRINT=") {
            let t = rest.trim();
            if !t.is_empty() {
                fingerprint = Some(t.to_string());
            }
        }
    }

    match (duration, fingerprint) {
        (Some(d), Some(f)) => Ok((d, f)),
        _ => Err(TagDeckError::ExternalTool(
            "Could not parse duration/fingerprint from fpcalc output".to_string(),
        )),
    }
}

pub fn identify_track_acoustid(
    cfg: &CloudConfig,
    audio_path: &Path,
) -> Result<Vec<CloudReleaseSummary>> {
    let api_key = cfg
        .acoustid_api_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            TagDeckError::InvalidConfig(
                "AcoustID lookup requires an AcoustID Client API Key (configure in Integrations Settings)"
                    .to_string(),
            )
        })?;

    let (duration, fingerprint) = fingerprint_audio(cfg.fpcalc_path.as_deref(), audio_path)?;
    let base = cfg.acoustid_base_url.trim_end_matches('/');
    let url = format!(
        "{base}/v2/lookup?client={}&duration={duration}&fingerprint={}&meta=recordings+releasegroups+releases+compress",
        url_encode(api_key),
        url_encode(&fingerprint)
    );

    let (_, json) = http_get_json(cfg, CloudProvider::AcoustId.rate_key(), &url, None, false)?;
    if json.get("status").and_then(|v| v.as_str()) == Some("error") {
        let msg = json
            .get("error")
            .and_then(|e| e.get("message"))
            .and_then(|m| m.as_str())
            .unwrap_or("Unknown AcoustID error");
        return Err(TagDeckError::Network(format!("AcoustID error: {msg}")));
    }

    let mut seen_ids = HashSet::new();
    let mut out = Vec::new();

    let results = json
        .get("results")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    for res in results {
        let score_pct = res
            .get("score")
            .and_then(|v| v.as_f64())
            .map(|f| (f * 100.0).round() as u32)
            .unwrap_or(0);
        let recordings = res
            .get("recordings")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();

        for rec in recordings {
            let rec_artist = rec
                .get("artists")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|a| a.get("name").and_then(|n| n.as_str()))
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .filter(|s| !s.is_empty());

            let rgs = rec
                .get("releasegroups")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();

            for rg in rgs {
                let rg_title = rg
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Untitled");
                let releases = rg
                    .get("releases")
                    .and_then(|v| v.as_array())
                    .cloned()
                    .unwrap_or_default();

                for rel in releases {
                    let Some(id) = rel.get("id").and_then(|v| v.as_str()) else {
                        continue;
                    };
                    if !seen_ids.insert(id.to_string()) {
                        continue;
                    }
                    let title = rel
                        .get("title")
                        .and_then(|v| v.as_str())
                        .unwrap_or(rg_title)
                        .to_string();
                    let date = rel
                        .get("date")
                        .and_then(|d| d.get("year").and_then(|y| y.as_u64()))
                        .map(|y| y.to_string());
                    let country = rel
                        .get("country")
                        .and_then(|v| v.as_str())
                        .map(ToOwned::to_owned);
                    let disc_count = rel
                        .get("medium_count")
                        .and_then(|v| v.as_u64())
                        .map(|n| n as u32)
                        .unwrap_or(1);
                    let track_count = rel
                        .get("track_count")
                        .and_then(|v| v.as_u64())
                        .map(|n| n as u32)
                        .unwrap_or(0);

                    out.push(CloudReleaseSummary {
                        provider: CloudProvider::MusicBrainz,
                        release_id: id.to_string(),
                        title,
                        artist: rec_artist
                            .clone()
                            .unwrap_or_else(|| "Unknown Artist".to_string()),
                        date,
                        country,
                        label: None,
                        catalog_number: None,
                        disc_count,
                        track_count,
                        score: score_pct,
                    });
                }
            }
        }
    }

    out.sort_by_key(|a| std::cmp::Reverse(a.score));
    Ok(out)
}
