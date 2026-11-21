use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct SpikeTrack {
    pub id: u32,
    pub track_number: u16,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub year: u16,
    pub format: String,
    pub duration_secs: u32,
}

#[flutter_rust_bridge::frb(sync)]
pub fn ping_rust() -> String {
    "tagdeck_core Rust FFI online".to_string()
}

pub fn generate_dummy_tracks(count: u32) -> Vec<SpikeTrack> {
    const TITLES: &[&str] = &[
        "Vivaldi: The Four Seasons — Concerto No. 1 in E Major, Op. 8, RV 269 \"Spring\": I. Allegro",
        "Bach: Goldberg Variations, BWV 988: Aria",
        "Mahler: Symphony No. 9 in D Major: IV. Adagio (Sehr langsam und noch zurückhaltend)",
        "Shostakovich: String Quartet No. 8 in C Minor, Op. 110: II. Allegro molto",
        "Debussy: Préludes, Book I, L. 117: VIII. La fille aux cheveux de lin",
        "Kind of Blue — So What (Master Take)",
        "A Love Supreme, Pt. I: Acknowledgement",
        "Music for Airports 1/1 (2004 Remaster)",
        "Idioteque (Live in Paris 2001)",
        "Clair de Lune (Suite bergamasque, L. 75)",
    ];
    const ARTISTS: &[&str] = &[
        "Il Giardino Armonico & Giovanni Antonini",
        "Glenn Gould",
        "Berliner Philharmoniker / Claudio Abbado",
        "Borodin String Quartet",
        "Krystian Zimerman",
        "Miles Davis",
        "John Coltrane",
        "Brian Eno",
        "Radiohead",
        "Martha Argerich",
    ];
    const ALBUMS: &[&str] = &[
        "Vivaldi: Il Cimento dell'Armonia e dell'Inventione (24-bit)",
        "Bach: The Goldberg Variations (1981 Studio Recording)",
        "Mahler: Symphonies Nos. 1–9 [Box Set]",
        "Shostakovich: Complete String Quartets (Disc 3)",
        "Debussy: Préludes & Images",
        "Kind of Blue (Legacy Edition)",
        "A Love Supreme (Deluxe Edition)",
        "Ambient 1: Music for Airports",
        "I Might Be Wrong: Live Recordings",
        "French Piano Masterworks: Live in Lugano",
    ];
    const GENRES: &[&str] = &[
        "Classical / Baroque",
        "Classical / Keyboard",
        "Classical / Symphony",
        "Classical / Chamber",
        "Classical / Impressionist",
        "Jazz / Modal",
        "Jazz / Spiritual",
        "Electronic / Ambient",
        "Alternative / Art Rock",
        "Classical / Solo Piano",
    ];
    const FORMATS: &[&str] = &[
        "FLAC 24/96",
        "FLAC 16/44",
        "ALAC 24/48",
        "MP3 320",
        "Opus 192",
    ];

    let mut tracks = Vec::with_capacity(count as usize);
    for i in 0..count {
        let idx = i as usize;
        let album_idx = (idx / 12) % ALBUMS.len();
        let title_base = TITLES[idx % TITLES.len()];
        let cycle = idx / TITLES.len();
        let title = if cycle == 0 {
            title_base.to_string()
        } else {
            format!("{title_base} [Take #{cycle}]")
        };

        tracks.push(SpikeTrack {
            id: i + 1,
            track_number: ((idx % 12) + 1) as u16,
            title,
            artist: ARTISTS[album_idx].to_string(),
            album: ALBUMS[album_idx].to_string(),
            genre: GENRES[album_idx].to_string(),
            year: 1959 + ((album_idx as u16 * 7) % 65),
            format: FORMATS[idx % FORMATS.len()].to_string(),
            duration_secs: 145 + ((i * 37) % 540),
        });
    }
    tracks
}

pub fn inspect_dropped_path(path: String) -> String {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return "ERROR: Empty path".to_string();
    }

    let p = Path::new(trimmed);
    let meta = match fs::metadata(p) {
        Ok(m) => m,
        Err(e) => return format!("ERROR: {e}"),
    };

    if meta.is_dir() {
        match fs::read_dir(p) {
            Ok(entries) => {
                let mut total = 0usize;
                let mut dirs = 0usize;
                let mut files = 0usize;
                for entry in entries.flatten() {
                    total += 1;
                    if let Ok(ft) = entry.file_type() {
                        if ft.is_dir() {
                            dirs += 1;
                        } else if ft.is_file() {
                            files += 1;
                        }
                    }
                }
                format!("DIR | {total} immediate entries ({dirs} dirs, {files} files)")
            }
            Err(e) => format!("DIR | read_dir failed: {e}"),
        }
    } else if meta.is_file() {
        format!("FILE | {} bytes", meta.len())
    } else {
        "OTHER | special filesystem entry".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_expected_track_count() {
        let tracks = generate_dummy_tracks(1000);
        assert_eq!(tracks.len(), 1000);
        assert_eq!(tracks[0].id, 1);
        assert!(!tracks[0].title.is_empty());
        assert!(!tracks[999].album.is_empty());
        assert!(tracks[0].title.contains(':'));
    }

    #[test]
    fn inspects_existing_directory_read_only() {
        let temp_dir = std::env::temp_dir();
        let result = inspect_dropped_path(temp_dir.to_string_lossy().into_owned());
        assert!(result.starts_with("DIR |"), "unexpected result: {result}");
    }

    #[test]
    fn inspects_missing_path_gracefully() {
        let result = inspect_dropped_path("/nonexistent/tagdeck_phase0_path_check".to_string());
        assert!(result.starts_with("ERROR:"), "unexpected result: {result}");
    }
}
