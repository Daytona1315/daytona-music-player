//! Music library domain contracts for Daytona Music Player.
//!
//! Stage 0 establishes the `LibraryProvider` abstraction so local folders (v1.0)
//! and self-hosted servers (Navidrome / Subsonic / Jellyfin in v1.1+) share a
//! unified source model addressed by stable `TrackId`s.

use core_types::{AppResult, SourceId, TrackId};

/// Descriptor for a registered music source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibrarySourceDescriptor {
    pub id: SourceId,
    pub display_name: String,
    pub is_local: bool,
}

/// Abstraction over local and remote music library providers.
pub trait LibraryProvider: Send + Sync {
    /// Returns metadata describing this provider instance.
    fn descriptor(&self) -> &LibrarySourceDescriptor;

    /// Checks whether a given track identifier belongs to this provider.
    fn owns_track(&self, track_id: &TrackId) -> AppResult<bool>;
}
