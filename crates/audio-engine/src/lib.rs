//! Real-time safe audio playback engine for Daytona Music Player.
//!
//! Architecture:
//! - Decoding (`symphonia 0.6` + pure-Rust `symphonia-opus`) & resampling (`rubato 5`)
//!   and DSP (`ReplayGainProcessor` / `DspChain`) run on a dedicated worker thread.
//! - Lock-free SPSC `ringbuf` + atomics bridge decoded PCM into the real-time `AudioOutput`
//!   callback (`CpalOutput` WASAPI Shared or `NullAudioOutput` for tests) with zero locks
//!   and zero heap allocations inside the audio callback.
//! - Rapid track switching uses atomic generation cancellation + short burst debouncing.
//! - Gapless next-track preloading is deferred until stable playback approaches EOF.

pub mod decoder;
pub mod dsp;
pub mod engine;
pub mod output;
pub mod resampler;

pub use core_types::{PlaybackSnapshot, PlaybackState, ReplayGainConfig, ReplayGainInfo, ReplayGainMode};
pub use decoder::{DecodedStream, codec_registry};
pub use dsp::{DspChain, DspProcessor, ReplayGainProcessor, compute_replay_gain_linear};
pub use engine::{
    AudioEngine, EngineConfig, PlaybackController, SavedPlaybackPoint, TrackRequest,
    should_arm_gapless_preload,
};
pub use output::{AudioOutput, CpalOutput, NullAudioOutput, RealTimeConsumer, SharedPlaybackAtomics};
pub use resampler::StereoResampler;
