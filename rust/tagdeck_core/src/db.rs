use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, types::Value, Connection, OptionalExtension};

use crate::error::{Result, TagDeckError};
use crate::model::{
    parse_compilation_flag, AudioFormat, AudioProperties, BrowserBucket, BrowserDimension,
    BrowserFilter, HygieneIssueKind, HygieneSummary, SortDirection, TrackMetadata, TrackQuery,
    TrackRecord, TrackSortField,
};

const CURRENT_SCHEMA_VERSION: i32 = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanIndexEntry {
    pub id: i64,
    pub file_size: u64,
    pub mtime_secs: i64,
    pub mtime_nanos: u32,
    pub in_staging: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PlaylistRecord {
    pub id: i64,
    pub name: String,
    pub is_staging: bool,
    pub track_count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveLibraryMatchEntry {
    pub id: i64,
    pub rel_path: String,
    pub artist: Option<String>,
    pub album_artist: Option<String>,
    pub album: Option<String>,
    pub title: Option<String>,
    pub duration_ms: u64,
    pub format: String,
    pub bit_depth: Option<u8>,
    pub sample_rate_hz: Option<u32>,
    pub bitrate_kbps: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct UpsertTrackInput {
    pub rel_path: String,
    pub file_size: u64,
    pub mtime_secs: i64,
    pub mtime_nanos: u32,
    pub in_staging: bool,
    pub metadata: TrackMetadata,
    pub properties: AudioProperties,
}

pub struct LibraryDb {
    conn: Connection,
}

impl LibraryDb {
    pub fn open(db_path: &Path) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let conn = Connection::open(db_path)?;
        let mut db = Self { conn };
        db.configure_pragmas(false)?;
        db.migrate()?;
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let mut db = Self { conn };
        db.configure_pragmas(true)?;
        db.migrate()?;
        Ok(db)
    }

    pub(crate) fn conn(&self) -> &Connection {
        &self.conn
    }

    pub(crate) fn conn_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }

    fn configure_pragmas(&self, in_memory: bool) -> Result<()> {
        if !in_memory {
            self.conn.pragma_update(None, "journal_mode", "WAL")?;
        }
        self.conn.pragma_update(None, "synchronous", "NORMAL")?;
        self.conn.pragma_update(None, "foreign_keys", "ON")?;
        self.conn.pragma_update(None, "busy_timeout", 5000)?;
        self.conn.pragma_update(None, "temp_store", "MEMORY")?;
        Ok(())
    }

    fn migrate(&mut self) -> Result<()> {
        let version: i32 = self
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))?;

        if version < CURRENT_SCHEMA_VERSION {
            self.conn.execute_batch(
                r#"
                CREATE TABLE IF NOT EXISTS tracks (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    rel_path TEXT NOT NULL UNIQUE,
                    file_size INTEGER NOT NULL,
                    mtime_secs INTEGER NOT NULL,
                    mtime_nanos INTEGER NOT NULL,
                    in_staging INTEGER NOT NULL DEFAULT 0,
                    format TEXT NOT NULL,
                    duration_ms INTEGER NOT NULL DEFAULT 0,
                    bitrate_kbps INTEGER,
                    sample_rate_hz INTEGER,
                    bit_depth INTEGER,
                    channels INTEGER,
                    title TEXT,
                    artist TEXT,
                    album_artist TEXT,
                    album TEXT,
                    genre TEXT,
                    year INTEGER,
                    date TEXT,
                    track_number INTEGER,
                    total_tracks INTEGER,
                    disc_number INTEGER,
                    total_discs INTEGER,
                    composer TEXT,
                    conductor TEXT,
                    performer TEXT,
                    orchestra TEXT,
                    work TEXT,
                    movement TEXT,
                    disc_subtitle TEXT,
                    grouping TEXT,
                    label TEXT,
                    catalog_number TEXT,
                    comment TEXT,
                    compilation INTEGER NOT NULL DEFAULT 0,
                    has_artwork INTEGER NOT NULL DEFAULT 0,
                    artwork_count INTEGER NOT NULL DEFAULT 0,
                    extra_tags_json TEXT NOT NULL DEFAULT '{}',
                    date_added INTEGER NOT NULL
                );

                CREATE INDEX IF NOT EXISTS idx_tracks_in_staging ON tracks(in_staging);
                CREATE INDEX IF NOT EXISTS idx_tracks_genre ON tracks(genre);
                CREATE INDEX IF NOT EXISTS idx_tracks_artist ON tracks(artist);
                CREATE INDEX IF NOT EXISTS idx_tracks_album_artist ON tracks(album_artist);
                CREATE INDEX IF NOT EXISTS idx_tracks_composer ON tracks(composer);
                CREATE INDEX IF NOT EXISTS idx_tracks_conductor ON tracks(conductor);
                CREATE INDEX IF NOT EXISTS idx_tracks_album ON tracks(album);
                CREATE INDEX IF NOT EXISTS idx_tracks_disc_subtitle ON tracks(disc_subtitle);
                CREATE INDEX IF NOT EXISTS idx_tracks_grouping ON tracks(grouping);
                CREATE INDEX IF NOT EXISTS idx_tracks_year ON tracks(year);
                CREATE INDEX IF NOT EXISTS idx_tracks_format ON tracks(format);
                CREATE INDEX IF NOT EXISTS idx_tracks_label ON tracks(label);

                CREATE VIRTUAL TABLE IF NOT EXISTS tracks_fts USING fts5(
                    title,
                    artist,
                    album_artist,
                    album,
                    composer,
                    conductor,
                    genre,
                    disc_subtitle,
                    grouping,
                    work,
                    label,
                    rel_path,
                    content='tracks',
                    content_rowid='id',
                    tokenize='unicode61 remove_diacritics 2'
                );

                CREATE TRIGGER IF NOT EXISTS tracks_ai AFTER INSERT ON tracks BEGIN
                    INSERT INTO tracks_fts(
                        rowid, title, artist, album_artist, album, composer, conductor,
                        genre, disc_subtitle, grouping, work, label, rel_path
                    ) VALUES (
                        new.id, new.title, new.artist, new.album_artist, new.album,
                        new.composer, new.conductor, new.genre, new.disc_subtitle,
                        new.grouping, new.work, new.label, new.rel_path
                    );
                END;

                CREATE TRIGGER IF NOT EXISTS tracks_ad AFTER DELETE ON tracks BEGIN
                    INSERT INTO tracks_fts(
                        tracks_fts, rowid, title, artist, album_artist, album, composer, conductor,
                        genre, disc_subtitle, grouping, work, label, rel_path
                    ) VALUES (
                        'delete', old.id, old.title, old.artist, old.album_artist, old.album,
                        old.composer, old.conductor, old.genre, old.disc_subtitle,
                        old.grouping, old.work, old.label, old.rel_path
                    );
                END;

                CREATE TRIGGER IF NOT EXISTS tracks_au AFTER UPDATE ON tracks BEGIN
                    INSERT INTO tracks_fts(
                        tracks_fts, rowid, title, artist, album_artist, album, composer, conductor,
                        genre, disc_subtitle, grouping, work, label, rel_path
                    ) VALUES (
                        'delete', old.id, old.title, old.artist, old.album_artist, old.album,
                        old.composer, old.conductor, old.genre, old.disc_subtitle,
                        old.grouping, old.work, old.label, old.rel_path
                    );
                    INSERT INTO tracks_fts(
                        rowid, title, artist, album_artist, album, composer, conductor,
                        genre, disc_subtitle, grouping, work, label, rel_path
                    ) VALUES (
                        new.id, new.title, new.artist, new.album_artist, new.album,
                        new.composer, new.conductor, new.genre, new.disc_subtitle,
                        new.grouping, new.work, new.label, new.rel_path
                    );
                END;

                CREATE TABLE IF NOT EXISTS playlists (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    name TEXT NOT NULL,
                    is_staging INTEGER NOT NULL DEFAULT 0,
                    created_at INTEGER NOT NULL
                );

                CREATE TABLE IF NOT EXISTS playlist_tracks (
                    playlist_id INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
                    track_id INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
                    position INTEGER NOT NULL,
                    PRIMARY KEY (playlist_id, track_id)
                );

                CREATE TABLE IF NOT EXISTS journal_batches (
                    id TEXT PRIMARY KEY,
                    kind TEXT NOT NULL,
                    status TEXT NOT NULL,
                    description TEXT NOT NULL,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL
                );

                CREATE TABLE IF NOT EXISTS journal_entries (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    batch_id TEXT NOT NULL REFERENCES journal_batches(id) ON DELETE CASCADE,
                    seq INTEGER NOT NULL,
                    op_kind TEXT NOT NULL,
                    track_id INTEGER,
                    target_rel_path TEXT NOT NULL,
                    before_json TEXT NOT NULL,
                    after_json TEXT NOT NULL,
                    status TEXT NOT NULL,
                    error_msg TEXT
                );

                CREATE INDEX IF NOT EXISTS idx_journal_entries_batch ON journal_entries(batch_id, seq);
                "#,
            )?;
        }

        if version < 2 {
            self.conn.execute_batch(
                r#"
                CREATE TABLE IF NOT EXISTS watch_imported (
                    source_path TEXT PRIMARY KEY,
                    file_size INTEGER NOT NULL,
                    mtime_secs INTEGER NOT NULL,
                    imported_at INTEGER NOT NULL
                );
                "#,
            )?;
        }

        if version < 3 {
            let has_compilation_col = {
                let mut stmt = self.conn.prepare("PRAGMA table_info(tracks)")?;
                let cols = stmt.query_map([], |row| row.get::<_, String>(1))?;
                let mut found = false;
                for col in cols {
                    if col? == "compilation" {
                        found = true;
                        break;
                    }
                }
                found
            };
            if !has_compilation_col {
                self.conn.execute(
                    "ALTER TABLE tracks ADD COLUMN compilation INTEGER NOT NULL DEFAULT 0",
                    [],
                )?;
            }
            self.conn.execute(
                "CREATE INDEX IF NOT EXISTS idx_tracks_compilation ON tracks(compilation)",
                [],
            )?;

            // Backfill compilation=1 from legacy extra_tags_json entries and strip COMPILATION key.
            let candidates: Vec<(i64, String)> = {
                let mut stmt = self.conn.prepare(
                    "SELECT id, extra_tags_json FROM tracks WHERE extra_tags_json LIKE '%COMPILATION%' COLLATE NOCASE",
                )?;
                let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
                let mut out = Vec::new();
                for r in rows {
                    out.push(r?);
                }
                out
            };
            if !candidates.is_empty() {
                let tx = self.conn.transaction()?;
                {
                    let mut upd = tx.prepare(
                        "UPDATE tracks SET compilation = CASE WHEN compilation = 1 OR ?2 = 1 THEN 1 ELSE 0 END, extra_tags_json = ?3 WHERE id = ?1",
                    )?;
                    for (id, raw_json) in candidates {
                        let Ok(mut map) =
                            serde_json::from_str::<BTreeMap<String, Vec<String>>>(&raw_json)
                        else {
                            continue;
                        };
                        let comp_keys: Vec<String> = map
                            .keys()
                            .filter(|k| k.eq_ignore_ascii_case("COMPILATION"))
                            .cloned()
                            .collect();
                        if comp_keys.is_empty() {
                            continue;
                        }
                        let mut is_comp = false;
                        for k in comp_keys {
                            if let Some(vals) = map.remove(&k) {
                                if vals.iter().any(|v| parse_compilation_flag(v)) {
                                    is_comp = true;
                                }
                            }
                        }
                        let cleaned_json = serde_json::to_string(&map)?;
                        upd.execute(params![
                            id,
                            if is_comp { 1i64 } else { 0i64 },
                            cleaned_json
                        ])?;
                    }
                }
                tx.commit()?;
            }
        }

        if version < CURRENT_SCHEMA_VERSION {
            self.conn
                .pragma_update(None, "user_version", CURRENT_SCHEMA_VERSION)?;
        }

        Ok(())
    }

    pub fn load_scan_index(&self) -> Result<HashMap<String, ScanIndexEntry>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, rel_path, file_size, mtime_secs, mtime_nanos, in_staging FROM tracks",
        )?;
        let rows = stmt.query_map([], |row| {
            let rel_path: String = row.get(1)?;
            let entry = ScanIndexEntry {
                id: row.get(0)?,
                file_size: row.get::<_, i64>(2)? as u64,
                mtime_secs: row.get(3)?,
                mtime_nanos: row.get::<_, i64>(4)? as u32,
                in_staging: row.get::<_, i64>(5)? != 0,
            };
            Ok((rel_path, entry))
        })?;

        let mut map = HashMap::new();
        for item in rows {
            let (k, v) = item?;
            map.insert(k, v);
        }
        Ok(map)
    }

    pub fn upsert_track(&mut self, input: &UpsertTrackInput) -> Result<i64> {
        let now = unix_now_secs();
        let extra_json = serde_json::to_string(&input.metadata.extra_tags)?;
        Self::execute_upsert(&self.conn, input, &extra_json, now)?;
        let id: i64 = self.conn.query_row(
            "SELECT id FROM tracks WHERE rel_path = ?1",
            params![&input.rel_path],
            |r| r.get(0),
        )?;
        Ok(id)
    }

    pub fn apply_scan_delta(
        &mut self,
        upserts: &[UpsertTrackInput],
        removed_rel_paths: &[String],
    ) -> Result<()> {
        let now = unix_now_secs();
        let tx = self.conn.transaction()?;
        {
            for input in upserts {
                let extra_json = serde_json::to_string(&input.metadata.extra_tags)?;
                Self::execute_upsert(&tx, input, &extra_json, now)?;
            }
            if !removed_rel_paths.is_empty() {
                let mut del_stmt = tx.prepare("DELETE FROM tracks WHERE rel_path = ?1")?;
                for rel in removed_rel_paths {
                    del_stmt.execute(params![rel])?;
                }
            }
        }
        tx.commit()?;
        Ok(())
    }

    fn execute_upsert(
        conn: &Connection,
        input: &UpsertTrackInput,
        extra_json: &str,
        now: i64,
    ) -> Result<()> {
        let m = &input.metadata;
        let p = &input.properties;
        conn.execute(
            r#"
            INSERT INTO tracks (
                rel_path, file_size, mtime_secs, mtime_nanos, in_staging,
                format, duration_ms, bitrate_kbps, sample_rate_hz, bit_depth, channels,
                title, artist, album_artist, album, genre, year, date,
                track_number, total_tracks, disc_number, total_discs,
                composer, conductor, performer, orchestra, work, movement,
                disc_subtitle, grouping, label, catalog_number, comment, compilation,
                has_artwork, artwork_count, extra_tags_json, date_added
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5,
                ?6, ?7, ?8, ?9, ?10, ?11,
                ?12, ?13, ?14, ?15, ?16, ?17, ?18,
                ?19, ?20, ?21, ?22,
                ?23, ?24, ?25, ?26, ?27, ?28,
                ?29, ?30, ?31, ?32, ?33, ?34,
                ?35, ?36, ?37, ?38
            )
            ON CONFLICT(rel_path) DO UPDATE SET
                file_size = excluded.file_size,
                mtime_secs = excluded.mtime_secs,
                mtime_nanos = excluded.mtime_nanos,
                in_staging = excluded.in_staging,
                format = excluded.format,
                duration_ms = excluded.duration_ms,
                bitrate_kbps = excluded.bitrate_kbps,
                sample_rate_hz = excluded.sample_rate_hz,
                bit_depth = excluded.bit_depth,
                channels = excluded.channels,
                title = excluded.title,
                artist = excluded.artist,
                album_artist = excluded.album_artist,
                album = excluded.album,
                genre = excluded.genre,
                year = excluded.year,
                date = excluded.date,
                track_number = excluded.track_number,
                total_tracks = excluded.total_tracks,
                disc_number = excluded.disc_number,
                total_discs = excluded.total_discs,
                composer = excluded.composer,
                conductor = excluded.conductor,
                performer = excluded.performer,
                orchestra = excluded.orchestra,
                work = excluded.work,
                movement = excluded.movement,
                disc_subtitle = excluded.disc_subtitle,
                grouping = excluded.grouping,
                label = excluded.label,
                catalog_number = excluded.catalog_number,
                comment = excluded.comment,
                compilation = excluded.compilation,
                has_artwork = excluded.has_artwork,
                artwork_count = excluded.artwork_count,
                extra_tags_json = excluded.extra_tags_json
            "#,
            params![
                input.rel_path,
                input.file_size as i64,
                input.mtime_secs,
                input.mtime_nanos as i64,
                if input.in_staging { 1i64 } else { 0i64 },
                p.format.as_str(),
                p.duration_ms as i64,
                p.bitrate_kbps.map(|v| v as i64),
                p.sample_rate_hz.map(|v| v as i64),
                p.bit_depth.map(|v| v as i64),
                p.channels.map(|v| v as i64),
                m.title,
                m.artist,
                m.album_artist,
                m.album,
                m.genre,
                m.year,
                m.date,
                m.track_number.map(|v| v as i64),
                m.total_tracks.map(|v| v as i64),
                m.disc_number.map(|v| v as i64),
                m.total_discs.map(|v| v as i64),
                m.composer,
                m.conductor,
                m.performer,
                m.orchestra,
                m.work,
                m.movement,
                m.disc_subtitle,
                m.grouping,
                m.label,
                m.catalog_number,
                m.comment,
                if m.compilation { 1i64 } else { 0i64 },
                if m.has_artwork { 1i64 } else { 0i64 },
                m.artwork_count as i64,
                extra_json,
                now,
            ],
        )?;
        Ok(())
    }

    pub fn get_track_by_id(&self, track_id: i64) -> Result<Option<TrackRecord>> {
        self.conn
            .query_row(
                &format!("{SELECT_TRACK_COLUMNS} FROM tracks t WHERE t.id = ?1"),
                params![track_id],
                row_to_track_record,
            )
            .optional()
            .map_err(Into::into)
    }

    pub fn get_track_by_rel_path(&self, rel_path: &str) -> Result<Option<TrackRecord>> {
        self.conn
            .query_row(
                &format!("{SELECT_TRACK_COLUMNS} FROM tracks t WHERE t.rel_path = ?1"),
                params![rel_path],
                row_to_track_record,
            )
            .optional()
            .map_err(Into::into)
    }

    pub fn update_track_metadata_and_stat(
        &self,
        track_id: i64,
        meta: &TrackMetadata,
        file_size: u64,
        mtime_secs: i64,
        mtime_nanos: u32,
    ) -> Result<()> {
        let extra_json = serde_json::to_string(&meta.extra_tags)?;
        let affected = self.conn.execute(
            r#"
            UPDATE tracks SET
                file_size = ?2,
                mtime_secs = ?3,
                mtime_nanos = ?4,
                title = ?5,
                artist = ?6,
                album_artist = ?7,
                album = ?8,
                genre = ?9,
                year = ?10,
                date = ?11,
                track_number = ?12,
                total_tracks = ?13,
                disc_number = ?14,
                total_discs = ?15,
                composer = ?16,
                conductor = ?17,
                performer = ?18,
                orchestra = ?19,
                work = ?20,
                movement = ?21,
                disc_subtitle = ?22,
                grouping = ?23,
                label = ?24,
                catalog_number = ?25,
                comment = ?26,
                compilation = ?27,
                has_artwork = ?28,
                artwork_count = ?29,
                extra_tags_json = ?30
            WHERE id = ?1
            "#,
            params![
                track_id,
                file_size as i64,
                mtime_secs,
                mtime_nanos as i64,
                meta.title,
                meta.artist,
                meta.album_artist,
                meta.album,
                meta.genre,
                meta.year,
                meta.date,
                meta.track_number.map(|v| v as i64),
                meta.total_tracks.map(|v| v as i64),
                meta.disc_number.map(|v| v as i64),
                meta.total_discs.map(|v| v as i64),
                meta.composer,
                meta.conductor,
                meta.performer,
                meta.orchestra,
                meta.work,
                meta.movement,
                meta.disc_subtitle,
                meta.grouping,
                meta.label,
                meta.catalog_number,
                meta.comment,
                if meta.compilation { 1i64 } else { 0i64 },
                if meta.has_artwork { 1i64 } else { 0i64 },
                meta.artwork_count as i64,
                extra_json,
            ],
        )?;
        if affected == 0 {
            return Err(TagDeckError::Journal(format!(
                "Track id {track_id} not found during metadata update"
            )));
        }
        Ok(())
    }

    pub fn update_track_rel_path(
        &self,
        track_id: i64,
        new_rel_path: &str,
        in_staging: bool,
    ) -> Result<()> {
        let affected = self.conn.execute(
            "UPDATE tracks SET rel_path = ?2, in_staging = ?3 WHERE id = ?1",
            params![track_id, new_rel_path, if in_staging { 1i64 } else { 0i64 }],
        )?;
        if affected == 0 {
            return Err(TagDeckError::Journal(format!(
                "Track id {track_id} not found during path update"
            )));
        }
        Ok(())
    }

    pub fn query_browser_pane(
        &self,
        target: BrowserDimension,
        upstream_filters: &[BrowserFilter],
        search_fts: Option<&str>,
        playlist_id: Option<i64>,
        include_staging: bool,
        hygiene_filter: Option<HygieneIssueKind>,
    ) -> Result<Vec<BrowserBucket>> {
        let ids: Vec<i64> = playlist_id.into_iter().collect();
        self.query_browser_pane_for_playlists(
            target,
            upstream_filters,
            search_fts,
            &ids,
            include_staging,
            hygiene_filter,
        )
    }

    pub fn query_browser_pane_for_playlists(
        &self,
        target: BrowserDimension,
        upstream_filters: &[BrowserFilter],
        search_fts: Option<&str>,
        playlist_ids: &[i64],
        include_staging: bool,
        hygiene_filter: Option<HygieneIssueKind>,
    ) -> Result<Vec<BrowserBucket>> {
        let expr = dimension_sql_expr(target);
        let mut where_clauses = Vec::new();
        let mut bind_values: Vec<Value> = Vec::new();

        if !include_staging {
            where_clauses.push("t.in_staging = 0".to_string());
        } else {
            where_clauses.push("t.rel_path NOT LIKE '.tagdeck_duplicates/%'".to_string());
        }
        append_playlist_filter_clause(playlist_ids, &mut where_clauses, &mut bind_values);
        if let Some(issue) = hygiene_filter {
            where_clauses.push(hygiene_where_clause(issue, include_staging).to_string());
        }

        append_filter_clauses(upstream_filters, &mut where_clauses, &mut bind_values);

        if let Some(raw_q) = search_fts {
            if let Some(fts_expr) = sanitize_fts_query(raw_q) {
                bind_values.push(Value::Text(fts_expr));
                where_clauses.push(format!(
                    "t.id IN (SELECT rowid FROM tracks_fts WHERE tracks_fts MATCH ?{})",
                    bind_values.len()
                ));
            }
        }

        let where_sql = if where_clauses.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", where_clauses.join(" AND "))
        };

        let sql = format!(
            "SELECT {expr} AS val, COUNT(*) AS cnt \
             FROM tracks t {where_sql} \
             GROUP BY val \
             ORDER BY CASE WHEN val = char(1) || 'COMPILATIONS' THEN 0 WHEN val = '' THEN 1 ELSE 2 END, ltrim(val) COLLATE NOCASE ASC, val ASC"
        );

        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(bind_values.iter()), |row| {
            Ok(BrowserBucket {
                value: row.get(0)?,
                track_count: row.get::<_, i64>(1)? as u64,
            })
        })?;

        let mut buckets = Vec::new();
        for item in rows {
            buckets.push(item?);
        }
        Ok(buckets)
    }

    pub fn query_hygiene_summary(&self, include_staging: bool) -> Result<HygieneSummary> {
        let scope_where = if include_staging {
            ""
        } else {
            "WHERE t.in_staging = 0"
        };
        let row_sql = format!(
            "SELECT \
                COALESCE(SUM(CASE WHEN {ws} THEN 1 ELSE 0 END), 0), \
                COALESCE(SUM(CASE WHEN {ds} THEN 1 ELSE 0 END), 0), \
                COALESCE(SUM(CASE WHEN {mt} THEN 1 ELSE 0 END), 0), \
                COALESCE(SUM(CASE WHEN {ma} THEN 1 ELSE 0 END), 0), \
                COALESCE(SUM(CASE WHEN {mg} THEN 1 ELSE 0 END), 0), \
                COALESCE(SUM(CASE WHEN {mtn} THEN 1 ELSE 0 END), 0), \
                COALESCE(SUM(CASE WHEN {my} THEN 1 ELSE 0 END), 0) \
             FROM tracks t {scope_where}",
            ws = hygiene_where_clause(HygieneIssueKind::LeadingTrailingWhitespace, include_staging),
            ds = hygiene_where_clause(HygieneIssueKind::DoubleSpaces, include_staging),
            mt = hygiene_where_clause(HygieneIssueKind::MissingTitle, include_staging),
            ma = hygiene_where_clause(HygieneIssueKind::MissingArtist, include_staging),
            mg = hygiene_where_clause(HygieneIssueKind::MissingGenre, include_staging),
            mtn = hygiene_where_clause(HygieneIssueKind::MissingTrackNumber, include_staging),
            my = hygiene_where_clause(HygieneIssueKind::MissingYear, include_staging),
        );

        let (
            leading_trailing_whitespace,
            double_spaces,
            missing_title,
            missing_artist,
            missing_genre,
            missing_track_number,
            missing_year,
        ) = self.conn.query_row(&row_sql, [], |row| {
            Ok((
                row.get::<_, i64>(0)? as u64,
                row.get::<_, i64>(1)? as u64,
                row.get::<_, i64>(2)? as u64,
                row.get::<_, i64>(3)? as u64,
                row.get::<_, i64>(4)? as u64,
                row.get::<_, i64>(5)? as u64,
                row.get::<_, i64>(6)? as u64,
            ))
        })?;

        let dup_clause =
            hygiene_where_clause(HygieneIssueKind::DuplicateArtistVariants, include_staging);
        let same_album_clause =
            hygiene_where_clause(HygieneIssueKind::SameAlbumDuplicates, include_staging);
        let cross_album_clause =
            hygiene_where_clause(HygieneIssueKind::CrossAlbumDuplicates, include_staging);
        let count_for = |clause: &str| -> Result<u64> {
            let sql = if include_staging {
                format!("SELECT COUNT(*) FROM tracks t WHERE {clause}")
            } else {
                format!("SELECT COUNT(*) FROM tracks t WHERE t.in_staging = 0 AND {clause}")
            };
            let n: i64 = self.conn.query_row(&sql, [], |r| r.get(0))?;
            Ok(n as u64)
        };
        let duplicate_artist_variants = count_for(dup_clause)?;
        let same_album_duplicates = count_for(same_album_clause)?;
        let cross_album_duplicates = count_for(cross_album_clause)?;

        Ok(HygieneSummary {
            leading_trailing_whitespace,
            double_spaces,
            duplicate_artist_variants,
            same_album_duplicates,
            cross_album_duplicates,
            missing_title,
            missing_artist,
            missing_genre,
            missing_track_number,
            missing_year,
        })
    }

    pub fn list_whitespace_dirty_track_ids(&self, include_staging: bool) -> Result<Vec<i64>> {
        self.list_track_ids_matching_hygiene(
            HygieneIssueKind::LeadingTrailingWhitespace,
            include_staging,
        )
    }

    pub fn list_double_space_track_ids(&self, include_staging: bool) -> Result<Vec<i64>> {
        self.list_track_ids_matching_hygiene(HygieneIssueKind::DoubleSpaces, include_staging)
    }

    fn list_track_ids_matching_hygiene(
        &self,
        issue: HygieneIssueKind,
        include_staging: bool,
    ) -> Result<Vec<i64>> {
        let clause = hygiene_where_clause(issue, include_staging);
        let sql = if include_staging {
            format!("SELECT t.id FROM tracks t WHERE {clause} ORDER BY t.id ASC")
        } else {
            format!("SELECT t.id FROM tracks t WHERE t.in_staging = 0 AND {clause} ORDER BY t.id ASC")
        };
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([], |row| row.get::<_, i64>(0))?;
        let mut ids = Vec::new();
        for id in rows {
            ids.push(id?);
        }
        Ok(ids)
    }

    pub fn query_tracks(&self, query: &TrackQuery) -> Result<Vec<TrackRecord>> {
        let (where_sql, mut bind_values) = build_track_query_where(query);
        let sort_col = sort_column(query.sort_by);
        let sort_dir = match query.sort_dir {
            SortDirection::Asc => "ASC",
            SortDirection::Desc => "DESC",
        };
        let collate = if matches!(
            query.sort_by,
            TrackSortField::Year
                | TrackSortField::TrackNumber
                | TrackSortField::DiscNumber
                | TrackSortField::DurationMs
                | TrackSortField::DateAdded
        ) {
            ""
        } else {
            " COLLATE NOCASE"
        };

        bind_values.push(Value::Integer(query.limit as i64));
        let limit_idx = bind_values.len();
        bind_values.push(Value::Integer(query.offset as i64));
        let offset_idx = bind_values.len();

        let sql = format!(
            "{SELECT_TRACK_COLUMNS} FROM tracks t {where_sql} \
             ORDER BY t.{sort_col}{collate} {sort_dir}, t.disc_number ASC, t.track_number ASC, t.id ASC \
             LIMIT ?{limit_idx} OFFSET ?{offset_idx}"
        );

        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(
            rusqlite::params_from_iter(bind_values.iter()),
            row_to_track_record,
        )?;
        let mut tracks = Vec::new();
        for item in rows {
            tracks.push(item?);
        }
        Ok(tracks)
    }

    pub fn delete_duplicates_quarantine_rows(&self) -> Result<u64> {
        let deleted = self.conn.execute(
            "DELETE FROM tracks WHERE rel_path LIKE '.tagdeck_duplicates/%'",
            [],
        )?;
        Ok(deleted as u64)
    }

    pub fn delete_tracks_by_ids(&mut self, track_ids: &[i64]) -> Result<u64> {
        if track_ids.is_empty() {
            return Ok(0);
        }
        let tx = self.conn.transaction()?;
        let mut deleted: u64 = 0;
        {
            let mut stmt = tx.prepare("DELETE FROM tracks WHERE id = ?1")?;
            for &id in track_ids {
                deleted += stmt.execute(params![id])? as u64;
            }
        }
        tx.commit()?;
        Ok(deleted)
    }

    pub fn prune_empty_staging_playlists(&mut self) -> Result<u64> {
        let deleted = self.conn.execute(
            "DELETE FROM playlists \
             WHERE is_staging = 1 \
               AND id NOT IN (SELECT DISTINCT playlist_id FROM playlist_tracks)",
            [],
        )?;
        Ok(deleted as u64)
    }

    pub fn list_active_library_match_entries(&self) -> Result<Vec<ActiveLibraryMatchEntry>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, rel_path, artist, album_artist, album, title, duration_ms, \
                    format, bit_depth, sample_rate_hz, bitrate_kbps \
             FROM tracks \
             WHERE in_staging = 0 AND rel_path NOT LIKE '.tagdeck_duplicates/%'",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(ActiveLibraryMatchEntry {
                id: row.get(0)?,
                rel_path: row.get(1)?,
                artist: row.get(2)?,
                album_artist: row.get(3)?,
                album: row.get(4)?,
                title: row.get(5)?,
                duration_ms: row.get::<_, i64>(6)?.max(0) as u64,
                format: row.get(7)?,
                bit_depth: row.get::<_, Option<i64>>(8)?.map(|v| v as u8),
                sample_rate_hz: row.get::<_, Option<i64>>(9)?.map(|v| v as u32),
                bitrate_kbps: row.get::<_, Option<i64>>(10)?.map(|v| v as u32),
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn count_tracks(&self, query: &TrackQuery) -> Result<u64> {
        let (where_sql, bind_values) = build_track_query_where(query);
        let sql = format!("SELECT COUNT(*) FROM tracks t {where_sql}");
        let count: i64 = self.conn.query_row(
            &sql,
            rusqlite::params_from_iter(bind_values.iter()),
            |r| r.get(0),
        )?;
        Ok(count as u64)
    }

    pub fn create_playlist(&self, name: &str, is_staging: bool) -> Result<i64> {
        let now = unix_now_secs();
        self.conn.execute(
            "INSERT INTO playlists (name, is_staging, created_at) VALUES (?1, ?2, ?3)",
            params![name, if is_staging { 1i64 } else { 0i64 }, now],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn add_tracks_to_playlist(&mut self, playlist_id: i64, track_ids: &[i64]) -> Result<()> {
        let tx = self.conn.transaction()?;
        {
            let max_pos: i64 = tx.query_row(
                "SELECT COALESCE(MAX(position), -1) FROM playlist_tracks WHERE playlist_id = ?1",
                params![playlist_id],
                |r| r.get(0),
            )?;
            let mut stmt = tx.prepare(
                "INSERT OR IGNORE INTO playlist_tracks (playlist_id, track_id, position) VALUES (?1, ?2, ?3)",
            )?;
            for (offset, tid) in track_ids.iter().enumerate() {
                stmt.execute(params![playlist_id, tid, max_pos + 1 + offset as i64])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn delete_playlist(&self, playlist_id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM playlists WHERE id = ?1", params![playlist_id])?;
        Ok(())
    }

    pub fn get_playlist_track_ids(&self, playlist_id: i64) -> Result<Vec<i64>> {
        let mut stmt = self.conn.prepare(
            "SELECT track_id FROM playlist_tracks WHERE playlist_id = ?1 ORDER BY position ASC",
        )?;
        let rows = stmt.query_map(params![playlist_id], |row| row.get::<_, i64>(0))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn is_watch_file_imported(
        &self,
        source_path: &str,
        file_size: u64,
        mtime_secs: i64,
    ) -> Result<bool> {
        let row: Option<(i64, i64)> = self
            .conn
            .query_row(
                "SELECT file_size, mtime_secs FROM watch_imported WHERE source_path = ?1",
                params![source_path],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        Ok(row.is_some_and(|(sz, mt)| sz == file_size as i64 && mt == mtime_secs))
    }

    pub fn mark_watch_files_imported(&mut self, items: &[(String, u64, i64)]) -> Result<()> {
        if items.is_empty() {
            return Ok(());
        }
        let now = unix_now_secs();
        let tx = self.conn.transaction()?;
        {
            let mut stmt = tx.prepare(
                "INSERT OR REPLACE INTO watch_imported (source_path, file_size, mtime_secs, imported_at) \
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            for (path, size, mtime_secs) in items {
                stmt.execute(params![path, *size as i64, mtime_secs, now])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn list_playlists(&self) -> Result<Vec<PlaylistRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT p.id, p.name, p.is_staging, COUNT(pt.track_id) AS cnt \
             FROM playlists p \
             LEFT JOIN playlist_tracks pt ON pt.playlist_id = p.id \
             GROUP BY p.id \
             ORDER BY p.is_staging DESC, p.created_at ASC, p.id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(PlaylistRecord {
                id: row.get(0)?,
                name: row.get(1)?,
                is_staging: row.get::<_, i64>(2)? != 0,
                track_count: row.get::<_, i64>(3)? as u64,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn get_tracks_by_ids(&self, track_ids: &[i64]) -> Result<Vec<TrackRecord>> {
        if track_ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut placeholders = Vec::with_capacity(track_ids.len());
        let mut bind_values = Vec::with_capacity(track_ids.len());
        for (idx, tid) in track_ids.iter().enumerate() {
            bind_values.push(Value::Integer(*tid));
            placeholders.push(format!("?{}", idx + 1));
        }
        let sql = format!(
            "{SELECT_TRACK_COLUMNS} FROM tracks t WHERE t.id IN ({}) ORDER BY t.id ASC",
            placeholders.join(", ")
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(
            rusqlite::params_from_iter(bind_values.iter()),
            row_to_track_record,
        )?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn list_tracks_in_playlist(&self, playlist_id: i64) -> Result<Vec<TrackRecord>> {
        let sql = format!(
            "{SELECT_TRACK_COLUMNS} FROM tracks t \
             INNER JOIN playlist_tracks pt ON pt.track_id = t.id \
             WHERE pt.playlist_id = ?1 \
             ORDER BY pt.position ASC, t.id ASC"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params![playlist_id], row_to_track_record)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn update_track_artwork_and_stat(
        &self,
        track_id: i64,
        has_artwork: bool,
        artwork_count: u32,
        file_size: u64,
        mtime_secs: i64,
        mtime_nanos: u32,
    ) -> Result<()> {
        let affected = self.conn.execute(
            "UPDATE tracks SET has_artwork = ?2, artwork_count = ?3, file_size = ?4, \
             mtime_secs = ?5, mtime_nanos = ?6 WHERE id = ?1",
            params![
                track_id,
                if has_artwork { 1i64 } else { 0i64 },
                artwork_count as i64,
                file_size as i64,
                mtime_secs,
                mtime_nanos as i64,
            ],
        )?;
        if affected == 0 {
            return Err(TagDeckError::Journal(format!(
                "Track id {track_id} not found during artwork update"
            )));
        }
        Ok(())
    }
}

const SELECT_TRACK_COLUMNS: &str = "\
SELECT t.id, t.rel_path, t.file_size, t.mtime_secs, t.mtime_nanos, t.in_staging, \
       t.format, t.duration_ms, t.bitrate_kbps, t.sample_rate_hz, t.bit_depth, t.channels, \
       t.title, t.artist, t.album_artist, t.album, t.genre, t.year, t.date, \
       t.track_number, t.total_tracks, t.disc_number, t.total_discs, \
       t.composer, t.conductor, t.performer, t.orchestra, t.work, t.movement, \
       t.disc_subtitle, t.grouping, t.label, t.catalog_number, t.comment, t.compilation, \
       t.has_artwork, t.artwork_count, t.extra_tags_json";

fn row_to_track_record(row: &rusqlite::Row<'_>) -> rusqlite::Result<TrackRecord> {
    let extra_raw: String = row.get(37)?;
    let extra_tags: BTreeMap<String, Vec<String>> =
        serde_json::from_str(&extra_raw).unwrap_or_default();

    Ok(TrackRecord {
        id: row.get(0)?,
        rel_path: row.get(1)?,
        file_size: row.get::<_, i64>(2)? as u64,
        mtime_secs: row.get(3)?,
        mtime_nanos: row.get::<_, i64>(4)? as u32,
        in_staging: row.get::<_, i64>(5)? != 0,
        properties: AudioProperties {
            format: AudioFormat::from_db_str(&row.get::<_, String>(6)?),
            duration_ms: row.get::<_, i64>(7)? as u64,
            bitrate_kbps: row.get::<_, Option<i64>>(8)?.map(|v| v as u32),
            sample_rate_hz: row.get::<_, Option<i64>>(9)?.map(|v| v as u32),
            bit_depth: row.get::<_, Option<i64>>(10)?.map(|v| v as u8),
            channels: row.get::<_, Option<i64>>(11)?.map(|v| v as u8),
        },
        metadata: TrackMetadata {
            title: row.get(12)?,
            artist: row.get(13)?,
            album_artist: row.get(14)?,
            album: row.get(15)?,
            genre: row.get(16)?,
            year: row.get(17)?,
            date: row.get(18)?,
            track_number: row.get::<_, Option<i64>>(19)?.map(|v| v as u32),
            total_tracks: row.get::<_, Option<i64>>(20)?.map(|v| v as u32),
            disc_number: row.get::<_, Option<i64>>(21)?.map(|v| v as u32),
            total_discs: row.get::<_, Option<i64>>(22)?.map(|v| v as u32),
            composer: row.get(23)?,
            conductor: row.get(24)?,
            performer: row.get(25)?,
            orchestra: row.get(26)?,
            work: row.get(27)?,
            movement: row.get(28)?,
            disc_subtitle: row.get(29)?,
            grouping: row.get(30)?,
            label: row.get(31)?,
            catalog_number: row.get(32)?,
            comment: row.get(33)?,
            compilation: row.get::<_, i64>(34)? != 0,
            has_artwork: row.get::<_, i64>(35)? != 0,
            artwork_count: row.get::<_, i64>(36)? as u32,
            extra_tags,
        },
    })
}

fn build_track_query_where(query: &TrackQuery) -> (String, Vec<Value>) {
    let mut where_clauses = Vec::new();
    let mut bind_values = Vec::new();

    if query.duplicates_only {
        where_clauses.push("t.rel_path LIKE '.tagdeck_duplicates/%'".to_string());
    } else if query.staging_only {
        where_clauses.push(
            "t.in_staging = 1 AND t.rel_path NOT LIKE '.tagdeck_duplicates/%'".to_string(),
        );
    } else if !query.include_staging {
        where_clauses.push("t.in_staging = 0".to_string());
    } else {
        where_clauses.push("t.rel_path NOT LIKE '.tagdeck_duplicates/%'".to_string());
    }

    let mut effective_playlist_ids = query.playlist_ids.clone();
    if let Some(pid) = query.playlist_id {
        if !effective_playlist_ids.contains(&pid) {
            effective_playlist_ids.push(pid);
        }
    }
    append_playlist_filter_clause(&effective_playlist_ids, &mut where_clauses, &mut bind_values);

    if let Some(issue) = query.hygiene_filter {
        let effective_include_staging = query.include_staging || query.staging_only;
        where_clauses.push(hygiene_where_clause(issue, effective_include_staging).to_string());
    }

    append_filter_clauses(&query.filters, &mut where_clauses, &mut bind_values);

    if let Some(ref raw_q) = query.search_fts {
        if let Some(fts_expr) = sanitize_fts_query(raw_q) {
            bind_values.push(Value::Text(fts_expr));
            where_clauses.push(format!(
                "t.id IN (SELECT rowid FROM tracks_fts WHERE tracks_fts MATCH ?{})",
                bind_values.len()
            ));
        }
    }

    let where_sql = if where_clauses.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", where_clauses.join(" AND "))
    };

    (where_sql, bind_values)
}

fn append_playlist_filter_clause(
    playlist_ids: &[i64],
    where_clauses: &mut Vec<String>,
    bind_values: &mut Vec<Value>,
) {
    if playlist_ids.is_empty() {
        return;
    }
    let mut placeholders = Vec::with_capacity(playlist_ids.len());
    for &pid in playlist_ids {
        bind_values.push(Value::Integer(pid));
        placeholders.push(format!("?{}", bind_values.len()));
    }
    where_clauses.push(format!(
        "EXISTS (SELECT 1 FROM playlist_tracks pt WHERE pt.playlist_id IN ({}) AND pt.track_id = t.id)",
        placeholders.join(", ")
    ));
}

fn append_filter_clauses(
    filters: &[BrowserFilter],
    where_clauses: &mut Vec<String>,
    bind_values: &mut Vec<Value>,
) {
    for f in filters {
        if f.values.is_empty() {
            continue;
        }
        let expr = dimension_sql_expr(f.dimension);
        let mut placeholders = Vec::with_capacity(f.values.len());
        for v in &f.values {
            bind_values.push(Value::Text(v.clone()));
            placeholders.push(format!("?{}", bind_values.len()));
        }
        where_clauses.push(format!("({expr}) IN ({})", placeholders.join(", ")));
    }
}

fn dimension_sql_expr(dim: BrowserDimension) -> &'static str {
    match dim {
        BrowserDimension::Genre => "COALESCE(t.genre, '')",
        BrowserDimension::Artist => {
            "CASE WHEN t.compilation = 1 THEN char(1) || 'COMPILATIONS' ELSE COALESCE(t.artist, '') END"
        }
        BrowserDimension::AlbumArtist => {
            "CASE WHEN t.compilation = 1 THEN char(1) || 'COMPILATIONS' ELSE COALESCE(t.album_artist, '') END"
        }
        BrowserDimension::Composer => "COALESCE(t.composer, '')",
        BrowserDimension::Conductor => "COALESCE(t.conductor, '')",
        BrowserDimension::Performer => "COALESCE(t.performer, '')",
        BrowserDimension::Orchestra => "COALESCE(t.orchestra, '')",
        BrowserDimension::Work => "COALESCE(t.work, '')",
        BrowserDimension::Album => "COALESCE(t.album, '')",
        BrowserDimension::DiscSubtitle => "COALESCE(t.disc_subtitle, '')",
        BrowserDimension::Grouping => "COALESCE(t.grouping, '')",
        BrowserDimension::Year => "COALESCE(CAST(t.year AS TEXT), '')",
        BrowserDimension::Format => "COALESCE(t.format, '')",
        BrowserDimension::AudioSpec => {
            "CASE \
                WHEN t.sample_rate_hz IS NOT NULL AND t.bit_depth IS NOT NULL THEN \
                    CAST(t.bit_depth AS TEXT) || '/' || \
                    CASE WHEN t.sample_rate_hz % 1000 = 0 THEN CAST(t.sample_rate_hz / 1000 AS TEXT) \
                         ELSE printf('%.1f', t.sample_rate_hz / 1000.0) END || 'kHz' \
                WHEN t.sample_rate_hz IS NOT NULL THEN \
                    CASE WHEN t.sample_rate_hz % 1000 = 0 THEN CAST(t.sample_rate_hz / 1000 AS TEXT) \
                         ELSE printf('%.1f', t.sample_rate_hz / 1000.0) END || 'kHz' \
                WHEN t.bitrate_kbps IS NOT NULL THEN CAST(t.bitrate_kbps AS TEXT) || 'kbps' \
                ELSE '' \
            END"
        }
        BrowserDimension::Label => "COALESCE(t.label, '')",
        BrowserDimension::CatalogNumber => "COALESCE(t.catalog_number, '')",
        BrowserDimension::TopFolder => {
            "CASE WHEN instr(t.rel_path, '/') > 0 \
                  THEN substr(t.rel_path, 1, instr(t.rel_path, '/') - 1) \
                  ELSE '(Root)' END"
        }
    }
}

fn hygiene_where_clause(issue: HygieneIssueKind, include_staging: bool) -> &'static str {
    match issue {
        HygieneIssueKind::LeadingTrailingWhitespace => {
            "((t.title IS NOT NULL AND t.title != trim(t.title)) OR \
              (t.artist IS NOT NULL AND t.artist != trim(t.artist)) OR \
              (t.album_artist IS NOT NULL AND t.album_artist != trim(t.album_artist)) OR \
              (t.album IS NOT NULL AND t.album != trim(t.album)) OR \
              (t.genre IS NOT NULL AND t.genre != trim(t.genre)) OR \
              (t.composer IS NOT NULL AND t.composer != trim(t.composer)) OR \
              (t.conductor IS NOT NULL AND t.conductor != trim(t.conductor)) OR \
              (t.performer IS NOT NULL AND t.performer != trim(t.performer)) OR \
              (t.orchestra IS NOT NULL AND t.orchestra != trim(t.orchestra)) OR \
              (t.work IS NOT NULL AND t.work != trim(t.work)) OR \
              (t.disc_subtitle IS NOT NULL AND t.disc_subtitle != trim(t.disc_subtitle)) OR \
              (t.grouping IS NOT NULL AND t.grouping != trim(t.grouping)) OR \
              (t.label IS NOT NULL AND t.label != trim(t.label)) OR \
              (t.catalog_number IS NOT NULL AND t.catalog_number != trim(t.catalog_number)))"
        }
        HygieneIssueKind::DoubleSpaces => {
            "(t.title LIKE '%  %' OR t.artist LIKE '%  %' OR t.album_artist LIKE '%  %' OR \
              t.album LIKE '%  %' OR t.composer LIKE '%  %')"
        }
        HygieneIssueKind::DuplicateArtistVariants => {
            if include_staging {
                "(t.artist IS NOT NULL AND trim(t.artist) != '' AND lower(trim(t.artist)) IN \
                  (SELECT lower(trim(artist)) FROM tracks \
                   WHERE artist IS NOT NULL AND trim(artist) != '' \
                   GROUP BY lower(trim(artist)) HAVING COUNT(DISTINCT artist) > 1))"
            } else {
                "(t.artist IS NOT NULL AND trim(t.artist) != '' AND lower(trim(t.artist)) IN \
                  (SELECT lower(trim(artist)) FROM tracks \
                   WHERE in_staging = 0 AND artist IS NOT NULL AND trim(artist) != '' \
                   GROUP BY lower(trim(artist)) HAVING COUNT(DISTINCT artist) > 1))"
            }
        }
        HygieneIssueKind::SameAlbumDuplicates => {
            if include_staging {
                "(t.artist IS NOT NULL AND trim(t.artist) != '' \
                  AND t.album IS NOT NULL AND trim(t.album) != '' \
                  AND t.title IS NOT NULL AND trim(t.title) != '' \
                  AND t.duration_ms > 0 \
                  AND (lower(trim(t.artist)), lower(trim(t.album)), lower(trim(t.title)), CAST(t.duration_ms / 2000 AS INTEGER)) IN \
                  (SELECT lower(trim(artist)), lower(trim(album)), lower(trim(title)), CAST(duration_ms / 2000 AS INTEGER) FROM tracks \
                   WHERE artist IS NOT NULL AND trim(artist) != '' \
                     AND album IS NOT NULL AND trim(album) != '' \
                     AND title IS NOT NULL AND trim(title) != '' \
                     AND duration_ms > 0 \
                   GROUP BY 1, 2, 3, 4 HAVING COUNT(*) > 1))"
            } else {
                "(t.artist IS NOT NULL AND trim(t.artist) != '' \
                  AND t.album IS NOT NULL AND trim(t.album) != '' \
                  AND t.title IS NOT NULL AND trim(t.title) != '' \
                  AND t.duration_ms > 0 \
                  AND (lower(trim(t.artist)), lower(trim(t.album)), lower(trim(t.title)), CAST(t.duration_ms / 2000 AS INTEGER)) IN \
                  (SELECT lower(trim(artist)), lower(trim(album)), lower(trim(title)), CAST(duration_ms / 2000 AS INTEGER) FROM tracks \
                   WHERE in_staging = 0 AND artist IS NOT NULL AND trim(artist) != '' \
                     AND album IS NOT NULL AND trim(album) != '' \
                     AND title IS NOT NULL AND trim(title) != '' \
                     AND duration_ms > 0 \
                   GROUP BY 1, 2, 3, 4 HAVING COUNT(*) > 1))"
            }
        }
        HygieneIssueKind::CrossAlbumDuplicates => {
            if include_staging {
                "(t.artist IS NOT NULL AND trim(t.artist) != '' \
                  AND t.title IS NOT NULL AND trim(t.title) != '' \
                  AND t.duration_ms > 0 \
                  AND (lower(trim(t.artist)), lower(trim(t.title)), CAST(t.duration_ms / 2000 AS INTEGER)) IN \
                  (SELECT lower(trim(artist)), lower(trim(title)), CAST(duration_ms / 2000 AS INTEGER) FROM tracks \
                   WHERE artist IS NOT NULL AND trim(artist) != '' \
                     AND title IS NOT NULL AND trim(title) != '' \
                     AND duration_ms > 0 \
                   GROUP BY 1, 2, 3 HAVING COUNT(*) > 1))"
            } else {
                "(t.artist IS NOT NULL AND trim(t.artist) != '' \
                  AND t.title IS NOT NULL AND trim(t.title) != '' \
                  AND t.duration_ms > 0 \
                  AND (lower(trim(t.artist)), lower(trim(t.title)), CAST(t.duration_ms / 2000 AS INTEGER)) IN \
                  (SELECT lower(trim(artist)), lower(trim(title)), CAST(duration_ms / 2000 AS INTEGER) FROM tracks \
                   WHERE in_staging = 0 AND artist IS NOT NULL AND trim(artist) != '' \
                     AND title IS NOT NULL AND trim(title) != '' \
                     AND duration_ms > 0 \
                   GROUP BY 1, 2, 3 HAVING COUNT(*) > 1))"
            }
        }
        HygieneIssueKind::MissingTitle => "(t.title IS NULL OR trim(t.title) = '')",
        HygieneIssueKind::MissingArtist => "(t.artist IS NULL OR trim(t.artist) = '')",
        HygieneIssueKind::MissingGenre => "(t.genre IS NULL OR trim(t.genre) = '')",
        HygieneIssueKind::MissingTrackNumber => "(t.track_number IS NULL)",
        HygieneIssueKind::MissingYear => "(t.year IS NULL)",
    }
}

fn sort_column(sort: TrackSortField) -> &'static str {
    match sort {
        TrackSortField::RelPath => "rel_path",
        TrackSortField::Title => "title",
        TrackSortField::Artist => "artist",
        TrackSortField::AlbumArtist => "album_artist",
        TrackSortField::Album => "album",
        TrackSortField::Composer => "composer",
        TrackSortField::Conductor => "conductor",
        TrackSortField::Genre => "genre",
        TrackSortField::Year => "year",
        TrackSortField::TrackNumber => "track_number",
        TrackSortField::DiscNumber => "disc_number",
        TrackSortField::DurationMs => "duration_ms",
        TrackSortField::Format => "format",
        TrackSortField::DateAdded => "date_added",
    }
}

/// Converts raw user input into a safe FTS5 prefix query (`"tok1"* AND "tok2"*`),
/// stripping FTS operators/punctuation so arbitrary classical titles like
/// `Vivaldi: Op. 8 - Spring` never cause SQLite FTS5 syntax errors.
pub(crate) fn sanitize_fts_query(raw: &str) -> Option<String> {
    let mut terms = Vec::new();
    for token in raw.split(|c: char| !c.is_alphanumeric() && c != '_') {
        let trimmed = token.trim();
        if !trimmed.is_empty() {
            let escaped = trimmed.replace('"', "\"\"");
            terms.push(format!("\"{escaped}\"*"));
        }
    }
    if terms.is_empty() {
        None
    } else {
        Some(terms.join(" AND "))
    }
}

pub(crate) fn unix_now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
