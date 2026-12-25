//! Music library engine for Daytona Music Player.
//!
//! Provides local folder scanning (`walkdir`), metadata + ReplayGain parsing (`lofty`),
//! SQLite WAL + FTS5 indexing (`rusqlite`), BLAKE3 disk-cached cover thumbnails (`image`),
//! live filesystem watching (`notify`), and the extensible `LibraryProvider` trait.

pub mod cover_cache;
pub mod db;
pub mod metadata;
pub mod provider;
pub mod scanner;
pub mod watcher;

pub use cover_cache::{CoverCache, CoverSize};
pub use db::{IndexedTrackRow, LibraryDb, build_fts5_query};
pub use metadata::{
    ParsedTrackFile, SUPPORTED_AUDIO_EXTENSIONS, compute_stable_track_id, extract_replay_gain,
    is_supported_audio_path, normalize_path_string, parse_audio_file, parse_replay_gain_db,
    parse_replay_gain_peak,
};
pub use provider::{LibraryProvider, LibrarySourceDescriptor, LocalLibraryProvider};
pub use scanner::{scan_root, sync_single_file};
pub use watcher::{LibraryWatcher, WatchBatch};
