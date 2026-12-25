//! Real-time audio engine traits and contracts for Daytona Music Player.
//!
//! Stage 0 defines the decoupled output/DSP/controller abstractions so Stage 1 can
//! plug in `symphonia`, `rubato`, `ringbuf`, and WASAPI Shared behind clean traits.

use core_types::{AppResult, TrackId};

/// High-level playback transport state owned by the audio engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlaybackState {
    #[default]
    Stopped,
    Loading,
    Playing,
    Paused,
}

/// Audio output backend abstraction (WASAPI / CPAL / miniaudio).
///
/// Implementations must uphold strict real-time safety inside audio callbacks:
/// no allocations, blocking locks, disk I/O, or UI calls.
pub trait AudioOutput: Send {
    /// Returns the human-readable active device name, if available.
    fn active_device_name(&self) -> Option<String>;

    /// Returns the active output sample rate in Hz.
    fn sample_rate(&self) -> u32;
}

/// Future DSP / ReplayGain / EQ processing stage inserted into the audio pipeline.
pub trait DspProcessor: Send {
    /// Processes interleaved stereo `f32` samples in-place without allocating.
    fn process_in_place(&mut self, samples: &mut [f32]);

    /// Resets internal filter state on seek or track transition.
    fn reset(&mut self);
}

/// Control-plane contract exposed to the application shell.
pub trait PlaybackController: Send + Sync {
    /// Returns the current transport state.
    fn state(&self) -> PlaybackState;

    /// Requests playback of the specified track (cancellable on rapid skipping).
    fn play_track(&self, track_id: &TrackId) -> AppResult<()>;
}
