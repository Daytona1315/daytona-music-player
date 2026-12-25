use core_types::{ReplayGainConfig, ReplayGainInfo, ReplayGainMode};

/// DSP processing stage inserted into the audio pipeline (ReplayGain, future EQ/Crossfeed).
///
/// Implementations must avoid heap allocations inside `process_in_place`.
pub trait DspProcessor: Send {
    /// Processes interleaved stereo `f32` samples in-place without allocating.
    fn process_in_place(&mut self, samples: &mut [f32]);

    /// Resets internal filter state on seek or track transition.
    fn reset(&mut self);
}

/// Computes the linear amplitude multiplier for ReplayGain normalization with
/// preamp and optional peak-based anti-clipping protection.
#[must_use]
pub fn compute_replay_gain_linear(info: ReplayGainInfo, config: ReplayGainConfig) -> f32 {
    let (gain_db, peak) = match config.mode {
        ReplayGainMode::Off => return 1.0,
        ReplayGainMode::Track => (
            info.track_gain_db.or(info.album_gain_db).unwrap_or(0.0),
            info.track_peak.or(info.album_peak),
        ),
        ReplayGainMode::Album => (
            info.album_gain_db.or(info.track_gain_db).unwrap_or(0.0),
            info.album_peak.or(info.track_peak),
        ),
    };

    let clamped_preamp = config.preamp_db.clamp(-24.0, 24.0);
    let total_db = gain_db + clamped_preamp;
    let mut linear = 10.0_f32.powf(total_db / 20.0);

    if config.prevent_clipping
        && let Some(pk) = peak
        && pk.is_finite()
        && pk > 0.0
    {
        let max_safe_gain = 1.0 / pk;
        if linear > max_safe_gain {
            linear = max_safe_gain;
        }
    }

    linear.clamp(0.0, 8.0)
}

/// Zero-allocation ReplayGain processor implementing `DspProcessor`.
#[derive(Debug, Clone)]
pub struct ReplayGainProcessor {
    info: ReplayGainInfo,
    config: ReplayGainConfig,
    linear_gain: f32,
}

impl ReplayGainProcessor {
    #[must_use]
    pub fn new(info: ReplayGainInfo, config: ReplayGainConfig) -> Self {
        let linear_gain = compute_replay_gain_linear(info, config);
        Self {
            info,
            config,
            linear_gain,
        }
    }

    pub fn set_track_info(&mut self, info: ReplayGainInfo) {
        self.info = info;
        self.linear_gain = compute_replay_gain_linear(self.info, self.config);
    }

    pub fn set_config(&mut self, config: ReplayGainConfig) {
        self.config = config;
        self.linear_gain = compute_replay_gain_linear(self.info, self.config);
    }

    #[must_use]
    pub const fn linear_gain(&self) -> f32 {
        self.linear_gain
    }
}

impl DspProcessor for ReplayGainProcessor {
    fn process_in_place(&mut self, samples: &mut [f32]) {
        if (self.linear_gain - 1.0).abs() <= f32::EPSILON {
            return;
        }
        let g = self.linear_gain;
        for sample in samples {
            *sample = (*sample * g).clamp(-1.0, 1.0);
        }
    }

    fn reset(&mut self) {}
}

/// Composable ordered chain of DSP processors (extensible for v1.1+ EQ/DSP).
#[derive(Default)]
pub struct DspChain {
    processors: Vec<Box<dyn DspProcessor>>,
}

impl DspChain {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, processor: Box<dyn DspProcessor>) {
        self.processors.push(processor);
    }

    pub fn process_in_place(&mut self, samples: &mut [f32]) {
        for proc in &mut self.processors {
            proc.process_in_place(samples);
        }
    }

    pub fn reset(&mut self) {
        for proc in &mut self.processors {
            proc.reset();
        }
    }
}
