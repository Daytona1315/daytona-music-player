//! Shared domain identifiers, settings, library records, playback models,
//! platform capabilities, and typed errors for Daytona Music Player.

pub mod error;
pub mod ids;
pub mod library;
pub mod playback;
pub mod settings;
pub mod window;

pub use error::{AppError, AppResult};
pub use ids::{AlbumId, ArtistId, PlaylistId, SourceId, TrackId};
pub use library::{
    AlbumSummary, ArtistSummary, AudioFormat, FolderEntry, GenreSummary, LibraryRoot, LibraryStats,
    ReplayGainInfo, ScanProgress, SearchResult, TrackRecord, YearSummary,
};
pub use playback::{PlaybackSnapshot, PlaybackState, ReplayGainConfig, ReplayGainMode};
pub use settings::{
    AppSettings, AppSettingsPatch, CornerStyle, FontPreset, Language, PalettePreset,
    PaletteSetting, hex_is_dark, normalize_hex_color,
};
pub use window::{AppBootstrap, PlatformCapabilities, ResolvedTheme};
