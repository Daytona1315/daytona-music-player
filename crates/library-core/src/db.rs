use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use core_types::{
    AlbumSummary, AppError, AppResult, ArtistSummary, AudioFormat, FolderEntry, GenreSummary,
    LibraryRoot, LibraryStats, ReplayGainInfo, SearchResult, SourceId, TrackId, TrackRecord,
    YearSummary,
};
use rusqlite::{Connection, OptionalExtension, params};

use crate::metadata::normalize_path_string;

/// Row payload persisted into SQLite for a scanned track.
#[derive(Debug, Clone)]
pub struct IndexedTrackRow {
    pub record: TrackRecord,
    pub file_path: String,
    pub folder_path: String,
    pub file_size: u64,
    pub modified_ms: i64,
}

/// SQLite (WAL + FTS5) backing store for Daytona's music library.
pub struct LibraryDb {
    conn: Connection,
}

impl LibraryDb {
    /// Opens (or creates) a persistent SQLite library database at `db_path`.
    pub fn open(db_path: impl AsRef<Path>) -> AppResult<Self> {
        if let Some(parent) = db_path.as_ref().parent() {
            std::fs::create_dir_all(parent).map_err(|err| AppError::Library {
                message: format!("Failed to create database directory: {err}"),
            })?;
        }
        let conn = Connection::open(db_path).map_err(sqlite_err)?;
        Self::initialize(conn)
    }

    /// Creates an isolated in-memory SQLite library database (ideal for fast unit tests).
    pub fn open_in_memory() -> AppResult<Self> {
        let conn = Connection::open_in_memory().map_err(sqlite_err)?;
        Self::initialize(conn)
    }

    fn initialize(conn: Connection) -> AppResult<Self> {
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA foreign_keys = ON;
            PRAGMA temp_store = MEMORY;
            PRAGMA cache_size = -16000;

            CREATE TABLE IF NOT EXISTS library_roots (
                source_id TEXT PRIMARY KEY,
                path TEXT NOT NULL UNIQUE,
                display_name TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS tracks (
                id TEXT PRIMARY KEY,
                source_id TEXT NOT NULL,
                file_path TEXT NOT NULL UNIQUE,
                folder_path TEXT NOT NULL,
                file_size INTEGER NOT NULL,
                modified_ms INTEGER NOT NULL,
                title TEXT NOT NULL,
                artist TEXT NOT NULL,
                album_artist TEXT NOT NULL,
                album TEXT NOT NULL,
                genre TEXT,
                year INTEGER,
                track_number INTEGER,
                disc_number INTEGER,
                duration_ms INTEGER NOT NULL,
                sample_rate INTEGER,
                bit_depth INTEGER,
                channels INTEGER,
                bitrate_kbps INTEGER,
                format TEXT NOT NULL,
                cover_hash TEXT,
                rg_track_gain REAL,
                rg_track_peak REAL,
                rg_album_gain REAL,
                rg_album_peak REAL
            );

            CREATE INDEX IF NOT EXISTS idx_tracks_source ON tracks(source_id);
            CREATE INDEX IF NOT EXISTS idx_tracks_artist ON tracks(artist COLLATE NOCASE);
            CREATE INDEX IF NOT EXISTS idx_tracks_album ON tracks(album_artist COLLATE NOCASE, album COLLATE NOCASE);
            CREATE INDEX IF NOT EXISTS idx_tracks_genre ON tracks(genre COLLATE NOCASE);
            CREATE INDEX IF NOT EXISTS idx_tracks_year ON tracks(year);
            CREATE INDEX IF NOT EXISTS idx_tracks_folder ON tracks(folder_path COLLATE NOCASE);

            CREATE VIRTUAL TABLE IF NOT EXISTS tracks_fts USING fts5(
                track_id UNINDEXED,
                title,
                artist,
                album_artist,
                album,
                genre,
                tokenize = 'unicode61 remove_diacritics 2'
            );
            ",
        )
        .map_err(sqlite_err)?;

        Ok(Self { conn })
    }

    /// Registers a local music root folder (idempotent by normalized path).
    pub fn add_root(&mut self, path: &Path, display_name: Option<&str>) -> AppResult<LibraryRoot> {
        let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let normalized = normalize_path_string(&canonical);
        let label = display_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .or_else(|| {
                canonical
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(ToOwned::to_owned)
            })
            .unwrap_or_else(|| normalized.clone());

        let hash = blake3::hash(normalized.to_ascii_lowercase().as_bytes()).to_hex();
        let source_id = SourceId::new(format!("local_{}", &hash.as_str()[..16]));

        self.conn
            .execute(
                "INSERT INTO library_roots (source_id, path, display_name)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(path) DO UPDATE SET display_name = excluded.display_name",
                params![source_id.as_str(), &normalized, &label],
            )
            .map_err(sqlite_err)?;

        Ok(LibraryRoot {
            source_id,
            path: normalized,
            display_name: label,
        })
    }

    /// Lists all registered local library roots.
    pub fn list_roots(&self) -> AppResult<Vec<LibraryRoot>> {
        let mut stmt = self
            .conn
            .prepare("SELECT source_id, path, display_name FROM library_roots ORDER BY display_name COLLATE NOCASE")
            .map_err(sqlite_err)?;
        let rows = stmt
            .query_map([], |row| {
                Ok(LibraryRoot {
                    source_id: SourceId::new(row.get::<_, String>(0)?),
                    path: row.get(1)?,
                    display_name: row.get(2)?,
                })
            })
            .map_err(sqlite_err)?;

        rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)
    }

    /// Removes a root folder and all tracks belonging to it.
    pub fn remove_root(&mut self, source_id: &SourceId) -> AppResult<usize> {
        let tx = self.conn.transaction().map_err(sqlite_err)?;
        tx.execute(
            "DELETE FROM tracks_fts WHERE rowid IN (SELECT rowid FROM tracks WHERE source_id = ?1)",
            params![source_id.as_str()],
        )
        .map_err(sqlite_err)?;
        let removed = tx
            .execute(
                "DELETE FROM tracks WHERE source_id = ?1",
                params![source_id.as_str()],
            )
            .map_err(sqlite_err)?;
        tx.execute(
            "DELETE FROM library_roots WHERE source_id = ?1",
            params![source_id.as_str()],
        )
        .map_err(sqlite_err)?;
        tx.commit().map_err(sqlite_err)?;
        Ok(removed)
    }

    /// Loads `(file_path -> (file_size, modified_ms))` for incremental scanning.
    pub fn file_fingerprints(&self, source_id: &SourceId) -> AppResult<HashMap<String, (u64, i64)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT file_path, file_size, modified_ms FROM tracks WHERE source_id = ?1")
            .map_err(sqlite_err)?;
        let rows = stmt
            .query_map(params![source_id.as_str()], |row| {
                let path: String = row.get(0)?;
                let size_i64: i64 = row.get(1)?;
                let modified_ms: i64 = row.get(2)?;
                Ok((path, (u64::try_from(size_i64).unwrap_or(0), modified_ms)))
            })
            .map_err(sqlite_err)?;

        let mut map = HashMap::new();
        for entry in rows {
            let (path, fp) = entry.map_err(sqlite_err)?;
            map.insert(path, fp);
        }
        Ok(map)
    }

    /// Upserts a batch of tracks and keeps the FTS5 index synchronized inside one transaction.
    pub fn upsert_tracks_batch(&mut self, rows: &[IndexedTrackRow]) -> AppResult<usize> {
        if rows.is_empty() {
            return Ok(0);
        }

        let tx = self.conn.transaction().map_err(sqlite_err)?;
        {
            let mut upsert_track = tx
                .prepare(
                    "INSERT INTO tracks (
                        id, source_id, file_path, folder_path, file_size, modified_ms,
                        title, artist, album_artist, album, genre, year,
                        track_number, disc_number, duration_ms, sample_rate, bit_depth,
                        channels, bitrate_kbps, format, cover_hash,
                        rg_track_gain, rg_track_peak, rg_album_gain, rg_album_peak
                    ) VALUES (
                        ?1, ?2, ?3, ?4, ?5, ?6,
                        ?7, ?8, ?9, ?10, ?11, ?12,
                        ?13, ?14, ?15, ?16, ?17,
                        ?18, ?19, ?20, ?21,
                        ?22, ?23, ?24, ?25
                    )
                    ON CONFLICT(id) DO UPDATE SET
                        file_path = excluded.file_path,
                        folder_path = excluded.folder_path,
                        file_size = excluded.file_size,
                        modified_ms = excluded.modified_ms,
                        title = excluded.title,
                        artist = excluded.artist,
                        album_artist = excluded.album_artist,
                        album = excluded.album,
                        genre = excluded.genre,
                        year = excluded.year,
                        track_number = excluded.track_number,
                        disc_number = excluded.disc_number,
                        duration_ms = excluded.duration_ms,
                        sample_rate = excluded.sample_rate,
                        bit_depth = excluded.bit_depth,
                        channels = excluded.channels,
                        bitrate_kbps = excluded.bitrate_kbps,
                        format = excluded.format,
                        cover_hash = excluded.cover_hash,
                        rg_track_gain = excluded.rg_track_gain,
                        rg_track_peak = excluded.rg_track_peak,
                        rg_album_gain = excluded.rg_album_gain,
                        rg_album_peak = excluded.rg_album_peak
                    RETURNING rowid",
                )
                .map_err(sqlite_err)?;

            let mut delete_fts = tx
                .prepare("DELETE FROM tracks_fts WHERE rowid = ?1")
                .map_err(sqlite_err)?;
            let mut insert_fts = tx
                .prepare(
                    "INSERT INTO tracks_fts (rowid, track_id, title, artist, album_artist, album, genre)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                )
                .map_err(sqlite_err)?;

            for item in rows {
                let r = &item.record;
                let file_size_i64 = i64::try_from(item.file_size).unwrap_or(i64::MAX);
                let duration_i64 = i64::try_from(r.duration_ms).unwrap_or(i64::MAX);

                let track_rowid: i64 = upsert_track
                    .query_row(
                        params![
                            r.id.as_str(),
                            r.source_id.as_str(),
                            &item.file_path,
                            &item.folder_path,
                            file_size_i64,
                            item.modified_ms,
                            &r.title,
                            &r.artist,
                            &r.album_artist,
                            &r.album,
                            r.genre.as_deref(),
                            r.year,
                            r.track_number,
                            r.disc_number,
                            duration_i64,
                            r.sample_rate,
                            r.bit_depth,
                            r.channels,
                            r.bitrate_kbps,
                            r.format.as_db_str(),
                            r.cover_hash.as_deref(),
                            r.replay_gain.track_gain_db,
                            r.replay_gain.track_peak,
                            r.replay_gain.album_gain_db,
                            r.replay_gain.album_peak,
                        ],
                        |row| row.get(0),
                    )
                    .map_err(sqlite_err)?;

                delete_fts
                    .execute(params![track_rowid])
                    .map_err(sqlite_err)?;
                insert_fts
                    .execute(params![
                        track_rowid,
                        r.id.as_str(),
                        &r.title,
                        &r.artist,
                        &r.album_artist,
                        &r.album,
                        r.genre.as_deref().unwrap_or(""),
                    ])
                    .map_err(sqlite_err)?;
            }
        }
        tx.commit().map_err(sqlite_err)?;
        Ok(rows.len())
    }

    /// Removes tracks matching deleted file paths from both `tracks` and `tracks_fts`.
    pub fn remove_tracks_by_paths(&mut self, paths: &[String]) -> AppResult<usize> {
        if paths.is_empty() {
            return Ok(0);
        }

        let tx = self.conn.transaction().map_err(sqlite_err)?;
        let mut total_removed = 0;
        {
            let mut del_fts = tx
                .prepare("DELETE FROM tracks_fts WHERE rowid IN (SELECT rowid FROM tracks WHERE file_path = ?1)")
                .map_err(sqlite_err)?;
            let mut del_track = tx
                .prepare("DELETE FROM tracks WHERE file_path = ?1")
                .map_err(sqlite_err)?;

            for path in paths {
                del_fts.execute(params![path]).map_err(sqlite_err)?;
                total_removed += del_track.execute(params![path]).map_err(sqlite_err)?;
            }
        }
        tx.commit().map_err(sqlite_err)?;
        Ok(total_removed)
    }

    /// Fetches aggregate counts across the indexed library.
    pub fn stats(&self) -> AppResult<LibraryStats> {
        self.conn
            .query_row(
                "SELECT
                    COUNT(*),
                    COUNT(DISTINCT album_artist || '\x1F' || album),
                    COUNT(DISTINCT artist),
                    COALESCE(SUM(duration_ms), 0)
                 FROM tracks",
                [],
                |row| {
                    Ok(LibraryStats {
                        total_tracks: row.get::<_, u32>(0)?,
                        total_albums: row.get::<_, u32>(1)?,
                        total_artists: row.get::<_, u32>(2)?,
                        total_duration_ms: u64::try_from(row.get::<_, i64>(3)?).unwrap_or(0),
                    })
                },
            )
            .map_err(sqlite_err)
    }

    /// Paginated Artists-first summary query.
    pub fn list_artists(&self, offset: u32, limit: u32) -> AppResult<Vec<ArtistSummary>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT
                    artist,
                    COUNT(DISTINCT album) AS album_count,
                    COUNT(*) AS track_count,
                    MAX(cover_hash) AS cover_hash
                 FROM tracks
                 GROUP BY artist COLLATE NOCASE
                 ORDER BY artist COLLATE NOCASE
                 LIMIT ?1 OFFSET ?2",
            )
            .map_err(sqlite_err)?;
        let rows = stmt
            .query_map(params![limit, offset], |row| {
                Ok(ArtistSummary {
                    name: row.get(0)?,
                    album_count: row.get(1)?,
                    track_count: row.get(2)?,
                    cover_hash: row.get(3)?,
                })
            })
            .map_err(sqlite_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)
    }

    /// Paginated Albums query, optionally scoped to an artist.
    pub fn list_albums(
        &self,
        artist_filter: Option<&str>,
        offset: u32,
        limit: u32,
    ) -> AppResult<Vec<AlbumSummary>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT
                    album,
                    album_artist,
                    MAX(year) AS year,
                    COUNT(*) AS track_count,
                    COALESCE(SUM(duration_ms), 0) AS total_duration_ms,
                    MAX(cover_hash) AS cover_hash
                 FROM tracks
                 WHERE (?1 IS NULL OR artist = ?1 COLLATE NOCASE OR album_artist = ?1 COLLATE NOCASE)
                 GROUP BY album_artist COLLATE NOCASE, album COLLATE NOCASE
                 ORDER BY album COLLATE NOCASE
                 LIMIT ?2 OFFSET ?3",
            )
            .map_err(sqlite_err)?;
        let rows = stmt
            .query_map(params![artist_filter, limit, offset], |row| {
                Ok(AlbumSummary {
                    title: row.get(0)?,
                    album_artist: row.get(1)?,
                    year: row.get(2)?,
                    track_count: row.get(3)?,
                    total_duration_ms: u64::try_from(row.get::<_, i64>(4)?).unwrap_or(0),
                    cover_hash: row.get(5)?,
                })
            })
            .map_err(sqlite_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)
    }

    /// Paginated Tracks query with optional metadata/folder filters.
    #[allow(clippy::too_many_arguments)]
    pub fn list_tracks(
        &self,
        artist: Option<&str>,
        album: Option<&str>,
        genre: Option<&str>,
        year: Option<u32>,
        folder: Option<&str>,
        offset: u32,
        limit: u32,
    ) -> AppResult<Vec<TrackRecord>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT
                    id, source_id, title, artist, album_artist, album, genre, year,
                    track_number, disc_number, duration_ms, sample_rate, bit_depth,
                    channels, bitrate_kbps, format, cover_hash,
                    rg_track_gain, rg_track_peak, rg_album_gain, rg_album_peak
                 FROM tracks
                 WHERE (?1 IS NULL OR artist = ?1 COLLATE NOCASE OR album_artist = ?1 COLLATE NOCASE)
                   AND (?2 IS NULL OR album = ?2 COLLATE NOCASE)
                   AND (?3 IS NULL OR genre = ?3 COLLATE NOCASE)
                   AND (?4 IS NULL OR year = ?4)
                   AND (?5 IS NULL OR folder_path = ?5 COLLATE NOCASE)
                 ORDER BY album_artist COLLATE NOCASE, album COLLATE NOCASE,
                          COALESCE(disc_number, 1), COALESCE(track_number, 0), title COLLATE NOCASE
                 LIMIT ?6 OFFSET ?7",
            )
            .map_err(sqlite_err)?;

        let rows = stmt
            .query_map(
                params![artist, album, genre, year, folder, limit, offset],
                map_track_row,
            )
            .map_err(sqlite_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)
    }

    /// Lists all genres sorted alphabetically.
    pub fn list_genres(&self) -> AppResult<Vec<GenreSummary>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT genre, COUNT(*)
                 FROM tracks
                 WHERE genre IS NOT NULL AND genre != ''
                 GROUP BY genre COLLATE NOCASE
                 ORDER BY genre COLLATE NOCASE",
            )
            .map_err(sqlite_err)?;
        let rows = stmt
            .query_map([], |row| {
                Ok(GenreSummary {
                    name: row.get(0)?,
                    track_count: row.get(1)?,
                })
            })
            .map_err(sqlite_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)
    }

    /// Lists all release years sorted newest-first.
    pub fn list_years(&self) -> AppResult<Vec<YearSummary>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT year, COUNT(*)
                 FROM tracks
                 WHERE year IS NOT NULL
                 GROUP BY year
                 ORDER BY year DESC",
            )
            .map_err(sqlite_err)?;
        let rows = stmt
            .query_map([], |row| {
                Ok(YearSummary {
                    year: row.get(0)?,
                    track_count: row.get(1)?,
                })
            })
            .map_err(sqlite_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)
    }

    /// Lists folders that contain indexed tracks (optionally under a parent prefix).
    pub fn list_folders(&self, parent_prefix: Option<&str>) -> AppResult<Vec<FolderEntry>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT folder_path, COUNT(*)
                 FROM tracks
                 GROUP BY folder_path
                 ORDER BY folder_path COLLATE NOCASE",
            )
            .map_err(sqlite_err)?;
        let rows = stmt
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, u32>(1)?))
            })
            .map_err(sqlite_err)?;

        let mut all_folders: Vec<(String, u32)> = Vec::new();
        for item in rows {
            all_folders.push(item.map_err(sqlite_err)?);
        }

        let normalized_prefix = parent_prefix
            .map(|p| p.trim_end_matches('/').to_owned())
            .filter(|p| !p.is_empty());

        let mut aggregated: BTreeMap<String, (u32, u32)> = BTreeMap::new();
        for (folder, count) in &all_folders {
            if let Some(prefix) = &normalized_prefix {
                let prefix_slash = format!("{prefix}/");
                let Some(rest) = folder.strip_prefix(&prefix_slash) else {
                    continue;
                };
                if let Some((child_seg, _)) = rest.split_once('/') {
                    let child_path = format!("{prefix}/{child_seg}");
                    let entry = aggregated.entry(child_path).or_insert((0, 0));
                    entry.0 += *count;
                    entry.1 += 1;
                } else {
                    let entry = aggregated.entry(folder.clone()).or_insert((0, 0));
                    entry.0 += *count;
                }
            } else {
                let entry = aggregated.entry(folder.clone()).or_insert((0, 0));
                entry.0 += *count;
            }
        }

        Ok(aggregated
            .into_iter()
            .map(|(path, (track_count, subfolder_count))| {
                let name = path
                    .rsplit('/')
                    .next()
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&path)
                    .to_owned();
                FolderEntry {
                    path,
                    name,
                    track_count,
                    subfolder_count,
                }
            })
            .collect())
    }

    /// Full-text prefix search powered by SQLite FTS5 (`unicode61 remove_diacritics 2`).
    pub fn search_fts(&self, raw_query: &str, limit: u32) -> AppResult<SearchResult> {
        let Some(fts_expr) = build_fts5_query(raw_query) else {
            return Ok(SearchResult::default());
        };

        let total_matches: u32 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM tracks_fts WHERE tracks_fts MATCH ?1",
                params![&fts_expr],
                |row| row.get(0),
            )
            .map_err(sqlite_err)?;

        let mut stmt = self
            .conn
            .prepare(
                "SELECT
                    t.id, t.source_id, t.title, t.artist, t.album_artist, t.album, t.genre, t.year,
                    t.track_number, t.disc_number, t.duration_ms, t.sample_rate, t.bit_depth,
                    t.channels, t.bitrate_kbps, t.format, t.cover_hash,
                    t.rg_track_gain, t.rg_track_peak, t.rg_album_gain, t.rg_album_peak
                 FROM tracks_fts f
                 JOIN tracks t ON t.rowid = f.rowid
                 WHERE tracks_fts MATCH ?1
                 ORDER BY bm25(tracks_fts)
                 LIMIT ?2",
            )
            .map_err(sqlite_err)?;

        let rows = stmt
            .query_map(params![&fts_expr, limit], map_track_row)
            .map_err(sqlite_err)?;

        let tracks = rows.collect::<Result<Vec<_>, _>>().map_err(sqlite_err)?;
        Ok(SearchResult {
            tracks,
            total_matches,
        })
    }

    /// Fetches a single track record by its stable `TrackId`.
    pub fn get_track(&self, track_id: &TrackId) -> AppResult<Option<TrackRecord>> {
        self.conn
            .query_row(
                "SELECT
                    id, source_id, title, artist, album_artist, album, genre, year,
                    track_number, disc_number, duration_ms, sample_rate, bit_depth,
                    channels, bitrate_kbps, format, cover_hash,
                    rg_track_gain, rg_track_peak, rg_album_gain, rg_album_peak
                 FROM tracks WHERE id = ?1",
                params![track_id.as_str()],
                map_track_row,
            )
            .optional()
            .map_err(sqlite_err)
    }

    /// Resolves a stable `TrackId` to its underlying local filesystem path.
    pub fn resolve_track_path(&self, track_id: &TrackId) -> AppResult<Option<PathBuf>> {
        let raw: Option<String> = self
            .conn
            .query_row(
                "SELECT file_path FROM tracks WHERE id = ?1",
                params![track_id.as_str()],
                |row| row.get(0),
            )
            .optional()
            .map_err(sqlite_err)?;
        Ok(raw.map(PathBuf::from))
    }
}

/// Sanitizes arbitrary user text into a safe FTS5 prefix-matching expression
/// (supporting Latin, Cyrillic, numbers, and multi-word queries without syntax errors).
#[must_use]
pub fn build_fts5_query(raw: &str) -> Option<String> {
    let tokens: Vec<String> = raw
        .split(|c: char| !c.is_alphanumeric())
        .filter(|tok| !tok.is_empty())
        .map(|tok| format!("\"{tok}\"*"))
        .collect();

    if tokens.is_empty() {
        None
    } else {
        Some(tokens.join(" "))
    }
}

fn map_track_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<TrackRecord> {
    let format_str: String = row.get(15)?;
    let duration_i64: i64 = row.get(10)?;

    Ok(TrackRecord {
        id: TrackId::new(row.get::<_, String>(0)?),
        source_id: SourceId::new(row.get::<_, String>(1)?),
        title: row.get(2)?,
        artist: row.get(3)?,
        album_artist: row.get(4)?,
        album: row.get(5)?,
        genre: row.get(6)?,
        year: row.get(7)?,
        track_number: row.get(8)?,
        disc_number: row.get(9)?,
        duration_ms: u64::try_from(duration_i64).unwrap_or(0),
        sample_rate: row.get(11)?,
        bit_depth: row.get(12)?,
        channels: row.get(13)?,
        bitrate_kbps: row.get(14)?,
        format: AudioFormat::from_db_str(&format_str),
        cover_hash: row.get(16)?,
        replay_gain: ReplayGainInfo {
            track_gain_db: row.get(17)?,
            track_peak: row.get(18)?,
            album_gain_db: row.get(19)?,
            album_peak: row.get(20)?,
        },
    })
}

fn sqlite_err(err: rusqlite::Error) -> AppError {
    AppError::Library {
        message: format!("SQLite error: {err}"),
    }
}
