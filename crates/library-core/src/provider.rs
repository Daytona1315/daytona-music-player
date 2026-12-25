use std::path::{Path, PathBuf};
use std::sync::Mutex;

use core_types::{
    AlbumSummary, AppError, AppResult, ArtistSummary, FolderEntry, GenreSummary, LibraryRoot,
    LibraryStats, ScanProgress, SearchResult, SourceId, TrackId, TrackRecord, YearSummary,
};

use crate::cover_cache::{CoverCache, CoverSize};
use crate::db::LibraryDb;
use crate::scanner::{scan_root, sync_single_file};

/// Descriptor for a registered music source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibrarySourceDescriptor {
    pub id: SourceId,
    pub display_name: String,
    pub is_local: bool,
}

/// Abstraction over local and future self-hosted (Navidrome / Subsonic / Jellyfin) providers.
pub trait LibraryProvider: Send + Sync {
    /// Returns metadata describing this provider instance.
    fn descriptor(&self) -> &LibrarySourceDescriptor;

    /// Checks whether a given track identifier belongs to this provider.
    fn owns_track(&self, track_id: &TrackId) -> AppResult<bool>;

    /// Fetches a single track by stable `TrackId`.
    fn get_track(&self, track_id: &TrackId) -> AppResult<Option<TrackRecord>>;

    /// Full-text search across this provider's indexed catalog.
    fn search(&self, query: &str, limit: u32) -> AppResult<SearchResult>;
}

/// Local filesystem library provider backed by SQLite WAL + FTS5 and a BLAKE3 disk cover cache.
pub struct LocalLibraryProvider {
    descriptor: LibrarySourceDescriptor,
    db: Mutex<LibraryDb>,
    cover_cache: CoverCache,
}

impl LocalLibraryProvider {
    /// Opens a persistent local library at `db_path` with thumbnails cached in `cache_root`.
    pub fn open(db_path: impl AsRef<Path>, cache_root: impl AsRef<Path>) -> AppResult<Self> {
        let db = LibraryDb::open(db_path)?;
        let cover_cache = CoverCache::new(cache_root)?;
        Ok(Self {
            descriptor: LibrarySourceDescriptor {
                id: SourceId::new("local"),
                display_name: "Local Library".to_owned(),
                is_local: true,
            },
            db: Mutex::new(db),
            cover_cache,
        })
    }

    /// Creates an in-memory SQLite library with a disk cover cache (for headless tests).
    pub fn open_in_memory(cache_root: impl AsRef<Path>) -> AppResult<Self> {
        let db = LibraryDb::open_in_memory()?;
        let cover_cache = CoverCache::new(cache_root)?;
        Ok(Self {
            descriptor: LibrarySourceDescriptor {
                id: SourceId::new("local"),
                display_name: "Local Library".to_owned(),
                is_local: true,
            },
            db: Mutex::new(db),
            cover_cache,
        })
    }

    fn lock_db(&self) -> AppResult<std::sync::MutexGuard<'_, LibraryDb>> {
        self.db.lock().map_err(|_| AppError::Internal {
            message: "Library database lock poisoned".to_owned(),
        })
    }

    /// Registers a local music root folder.
    pub fn add_root(&self, path: &Path, display_name: Option<&str>) -> AppResult<LibraryRoot> {
        self.lock_db()?.add_root(path, display_name)
    }

    /// Lists all registered local music root folders.
    pub fn list_roots(&self) -> AppResult<Vec<LibraryRoot>> {
        self.lock_db()?.list_roots()
    }

    /// Removes a root folder and its indexed tracks.
    pub fn remove_root(&self, source_id: &SourceId) -> AppResult<usize> {
        self.lock_db()?.remove_root(source_id)
    }

    /// Performs an incremental scan across a specific root folder.
    pub fn scan_root<F>(&self, root: &LibraryRoot, on_progress: F) -> AppResult<ScanProgress>
    where
        F: FnMut(&ScanProgress),
    {
        let mut db = self.lock_db()?;
        scan_root(&mut db, &self.cover_cache, root, on_progress)
    }

    /// Synchronizes a single file path (added/modified/removed) in SQLite.
    pub fn sync_file(&self, root: &LibraryRoot, path: &Path) -> AppResult<bool> {
        let mut db = self.lock_db()?;
        sync_single_file(&mut db, &self.cover_cache, root, path)
    }

    /// Resolves a stable `TrackId` to its local file path for the audio engine.
    pub fn resolve_track_path(&self, track_id: &TrackId) -> AppResult<Option<PathBuf>> {
        self.lock_db()?.resolve_track_path(track_id)
    }

    /// Resolves a cover hash to a cached JPEG file path for the `cover://` protocol.
    #[must_use]
    pub fn resolve_cover_path(&self, hash: &str, size: CoverSize) -> Option<PathBuf> {
        self.cover_cache.resolve_path(hash, size)
    }

    pub fn stats(&self) -> AppResult<LibraryStats> {
        self.lock_db()?.stats()
    }

    pub fn list_artists(&self, offset: u32, limit: u32) -> AppResult<Vec<ArtistSummary>> {
        self.lock_db()?.list_artists(offset, limit)
    }

    pub fn list_albums(
        &self,
        artist_filter: Option<&str>,
        offset: u32,
        limit: u32,
    ) -> AppResult<Vec<AlbumSummary>> {
        self.lock_db()?.list_albums(artist_filter, offset, limit)
    }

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
        self.lock_db()?
            .list_tracks(artist, album, genre, year, folder, offset, limit)
    }

    pub fn list_genres(&self) -> AppResult<Vec<GenreSummary>> {
        self.lock_db()?.list_genres()
    }

    pub fn list_years(&self) -> AppResult<Vec<YearSummary>> {
        self.lock_db()?.list_years()
    }

    pub fn list_folders(&self, parent_prefix: Option<&str>) -> AppResult<Vec<FolderEntry>> {
        self.lock_db()?.list_folders(parent_prefix)
    }
}

impl LibraryProvider for LocalLibraryProvider {
    fn descriptor(&self) -> &LibrarySourceDescriptor {
        &self.descriptor
    }

    fn owns_track(&self, track_id: &TrackId) -> AppResult<bool> {
        Ok(self.lock_db()?.get_track(track_id)?.is_some())
    }

    fn get_track(&self, track_id: &TrackId) -> AppResult<Option<TrackRecord>> {
        self.lock_db()?.get_track(track_id)
    }

    fn search(&self, query: &str, limit: u32) -> AppResult<SearchResult> {
        self.lock_db()?.search_fts(query, limit)
    }
}
