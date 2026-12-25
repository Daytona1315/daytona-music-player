//! Synchronized and plain lyrics contracts for Daytona Music Player.
//!
//! Stage 3 will implement embedded tag extraction, sidecar `.lrc` parsing, and
//! optional LRCLIB fetching behind these types and traits.

use core_types::{AppResult, TrackId};

/// A single line of lyrics, optionally timestamped in milliseconds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LyricsLine {
    pub timestamp_ms: Option<u64>,
    pub text: String,
}

/// Resolved lyrics payload for a track.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LyricsDocument {
    pub track_id: TrackId,
    pub is_synced: bool,
    pub lines: Vec<LyricsLine>,
}

/// Source-agnostic lyrics resolver (embedded tags, local `.lrc`, or optional LRCLIB).
pub trait LyricsProvider: Send + Sync {
    /// Attempts to fetch lyrics for the requested track.
    fn fetch_lyrics(&self, track_id: &TrackId) -> AppResult<Option<LyricsDocument>>;
}
