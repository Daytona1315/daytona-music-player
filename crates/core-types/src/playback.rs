use serde::{Deserialize, Serialize};
use specta::Type;

use crate::ids::TrackId;

/// High-level playback transport state owned by the audio engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum PlaybackState {
    #[default]
    Stopped,
    Loading,
    Playing,
    Paused,
}

/// ReplayGain loudness normalization mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum ReplayGainMode {
    #[default]
    Off,
    Track,
    Album,
}

/// User-configurable ReplayGain loudness settings.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
pub struct ReplayGainConfig {
    pub mode: ReplayGainMode,
    /// Additional preamp gain in dB (typically in `-12.0..=+12.0`).
    pub preamp_db: f32,
    /// When enabled, clamps linear gain using track/album peak so output never clips above 0 dBFS.
    pub prevent_clipping: bool,
}

impl Default for ReplayGainConfig {
    fn default() -> Self {
        Self {
            mode: ReplayGainMode::Off,
            preamp_db: 0.0,
            prevent_clipping: true,
        }
    }
}

/// Snapshot of audio-engine state suitable for UI projection and IPC events.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, Type)]
pub struct PlaybackSnapshot {
    pub state: PlaybackState,
    pub current_track_id: Option<TrackId>,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub volume: f32,
    pub muted: bool,
    pub replay_gain: ReplayGainConfig,
    pub device_name: Option<String>,
    pub sample_rate: u32,
}
