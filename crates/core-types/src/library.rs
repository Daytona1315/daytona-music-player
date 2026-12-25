use serde::{Deserialize, Serialize};
use specta::Type;

use crate::ids::{SourceId, TrackId};

/// Supported audio container/codec family for display and indexing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum AudioFormat {
    Flac,
    Mp3,
    Opus,
    Aac,
    Alac,
    Wav,
    Vorbis,
    #[default]
    Unknown,
}

impl AudioFormat {
    /// Parses a lowercase canonical string stored in SQLite.
    #[must_use]
    pub fn from_db_str(raw: &str) -> Self {
        match raw {
            "flac" => Self::Flac,
            "mp3" => Self::Mp3,
            "opus" => Self::Opus,
            "aac" => Self::Aac,
            "alac" => Self::Alac,
            "wav" => Self::Wav,
            "vorbis" => Self::Vorbis,
            _ => Self::Unknown,
        }
    }

    /// Returns the canonical lowercase string for SQLite storage.
    #[must_use]
    pub const fn as_db_str(self) -> &'static str {
        match self {
            Self::Flac => "flac",
            Self::Mp3 => "mp3",
            Self::Opus => "opus",
            Self::Aac => "aac",
            Self::Alac => "alac",
            Self::Wav => "wav",
            Self::Vorbis => "vorbis",
            Self::Unknown => "unknown",
        }
    }
}

/// ReplayGain metadata extracted from audio file tags.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, Type)]
pub struct ReplayGainInfo {
    pub track_gain_db: Option<f32>,
    pub track_peak: Option<f32>,
    pub album_gain_db: Option<f32>,
    pub album_peak: Option<f32>,
}

/// Canonical indexed track record stored in SQLite and exposed to the UI.
///
/// Tracks are always addressed by stable `TrackId`, never raw OS file paths.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct TrackRecord {
    pub id: TrackId,
    pub source_id: SourceId,
    pub title: String,
    pub artist: String,
    pub album_artist: String,
    pub album: String,
    pub genre: Option<String>,
    pub year: Option<u32>,
    pub track_number: Option<u32>,
    pub disc_number: Option<u32>,
    pub duration_ms: u64,
    pub sample_rate: Option<u32>,
    pub bit_depth: Option<u32>,
    pub channels: Option<u32>,
    pub bitrate_kbps: Option<u32>,
    pub format: AudioFormat,
    /// BLAKE3 hash key referencing the disk-cached cover thumbnail (`cover://<hash>`).
    pub cover_hash: Option<String>,
    pub replay_gain: ReplayGainInfo,
}

/// Aggregated artist card for the Artists-first library view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ArtistSummary {
    pub name: String,
    pub album_count: u32,
    pub track_count: u32,
    pub cover_hash: Option<String>,
}

/// Aggregated album summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct AlbumSummary {
    pub title: String,
    pub album_artist: String,
    pub year: Option<u32>,
    pub track_count: u32,
    pub total_duration_ms: u64,
    pub cover_hash: Option<String>,
}

/// Aggregated genre summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct GenreSummary {
    pub name: String,
    pub track_count: u32,
}

/// Aggregated release-year summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct YearSummary {
    pub year: u32,
    pub track_count: u32,
}

/// Entry inside the local Folders view (either a subfolder or a direct track count).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct FolderEntry {
    pub path: String,
    pub name: String,
    pub track_count: u32,
    pub subfolder_count: u32,
}

/// Registered local library root directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct LibraryRoot {
    pub source_id: SourceId,
    pub path: String,
    pub display_name: String,
}

/// High-level library statistics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
pub struct LibraryStats {
    pub total_tracks: u32,
    pub total_albums: u32,
    pub total_artists: u32,
    pub total_duration_ms: u64,
}

/// Incremental scan progress update emitted while scanning music folders.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
pub struct ScanProgress {
    pub scanned_files: u32,
    pub added_or_updated: u32,
    pub skipped_unchanged: u32,
    pub removed_missing: u32,
    pub failed_files: u32,
    pub finished: bool,
}

/// Instant FTS5 search results grouped for UI presentation.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, Type)]
pub struct SearchResult {
    pub tracks: Vec<TrackRecord>,
    pub total_matches: u32,
}
