use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use core_types::{AppError, AppResult};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};
use ringbuf::HeapCons;
use ringbuf::traits::Consumer;

/// Lock-free atomic state shared between the real-time audio callback and control threads.
///
/// Upholds strict real-time safety: ZERO allocations, ZERO mutexes, ZERO I/O.
pub struct SharedPlaybackAtomics {
    volume_bits: AtomicU32,
    muted: AtomicBool,
    paused: AtomicBool,
    played_frames: AtomicU64,
    underrun_callbacks: AtomicU64,
    /// Exact total-sample watermark up to which the consumer must discard stale buffered PCM.
    discard_until_sample: AtomicU64,
}

impl SharedPlaybackAtomics {
    #[must_use]
    pub fn new() -> Self {
        Self {
            volume_bits: AtomicU32::new(1.0_f32.to_bits()),
            muted: AtomicBool::new(false),
            paused: AtomicBool::new(true),
            played_frames: AtomicU64::new(0),
            underrun_callbacks: AtomicU64::new(0),
            discard_until_sample: AtomicU64::new(0),
        }
    }

    pub fn set_volume(&self, volume: f32) {
        self.volume_bits
            .store(volume.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    #[must_use]
    pub fn volume(&self) -> f32 {
        f32::from_bits(self.volume_bits.load(Ordering::Relaxed))
    }

    pub fn set_muted(&self, muted: bool) {
        self.muted.store(muted, Ordering::Relaxed);
    }

    #[must_use]
    pub fn is_muted(&self) -> bool {
        self.muted.load(Ordering::Relaxed)
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Release);
    }

    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Acquire)
    }

    #[must_use]
    pub fn played_frames(&self) -> u64 {
        self.played_frames.load(Ordering::Acquire)
    }

    pub fn reset_played_frames(&self, frames: u64) {
        self.played_frames.store(frames, Ordering::Release);
    }

    #[must_use]
    pub fn underrun_callbacks(&self) -> u64 {
        self.underrun_callbacks.load(Ordering::Relaxed)
    }

    /// Marks all samples written before `sample_watermark` as stale so the real-time consumer
    /// skips them in O(1) without locks or allocations.
    pub fn set_discard_until(&self, sample_watermark: u64) {
        self.discard_until_sample
            .store(sample_watermark, Ordering::Release);
    }

    #[must_use]
    pub fn discard_until(&self) -> u64 {
        self.discard_until_sample.load(Ordering::Acquire)
    }
}

impl Default for SharedPlaybackAtomics {
    fn default() -> Self {
        Self::new()
    }
}

/// Real-time consumer executed exclusively inside the audio output callback.
///
/// GUARANTEES: No heap allocations, no mutex locks, no disk I/O, no UI calls.
pub struct RealTimeConsumer {
    cons: HeapCons<f32>,
    atomics: Arc<SharedPlaybackAtomics>,
    smoothed_gain: f32,
    read_total_samples: u64,
}

impl RealTimeConsumer {
    #[must_use]
    pub fn new(cons: HeapCons<f32>, atomics: Arc<SharedPlaybackAtomics>) -> Self {
        Self {
            cons,
            atomics,
            smoothed_gain: 1.0,
            read_total_samples: 0,
        }
    }

    /// Fills an interleaved stereo `f32` buffer in real time with click-free volume smoothing.
    pub fn render_interleaved_stereo(&mut self, output: &mut [f32]) {
        // Lock-free O(1) discard of stale PCM left over from a previous track or seek position.
        let discard_until = self.atomics.discard_until();
        if self.read_total_samples < discard_until {
            let remaining = (discard_until - self.read_total_samples) as usize;
            let skipped = self.cons.skip(remaining);
            self.read_total_samples = self.read_total_samples.saturating_add(skipped as u64);
            if self.read_total_samples < discard_until {
                output.fill(0.0);
                return;
            }
        }

        if self.atomics.is_paused() {
            output.fill(0.0);
            return;
        }

        let target_gain = if self.atomics.is_muted() {
            0.0
        } else {
            self.atomics.volume()
        };

        let popped = self.cons.pop_slice(output);
        self.read_total_samples = self.read_total_samples.saturating_add(popped as u64);
        if popped < output.len() {
            output[popped..].fill(0.0);
            if popped == 0 {
                self.atomics
                    .underrun_callbacks
                    .fetch_add(1, Ordering::Relaxed);
            }
        }

        // Smooth per-frame gain ramp (~2ms time constant) prevents zipper clicks.
        const SMOOTH_COEFF: f32 = 0.015;
        let frames_rendered = popped / 2;
        for frame in output[..frames_rendered * 2].as_chunks_mut::<2>().0 {
            self.smoothed_gain += (target_gain - self.smoothed_gain) * SMOOTH_COEFF;
            let g = self.smoothed_gain;
            frame[0] *= g;
            frame[1] *= g;
        }

        if frames_rendered > 0 {
            self.atomics
                .played_frames
                .fetch_add(frames_rendered as u64, Ordering::Release);
        }
    }
}

/// Audio output backend abstraction (WASAPI Shared / CPAL / headless test driver).
pub trait AudioOutput: Send {
    /// Returns the active output device display name.
    fn active_device_name(&self) -> Option<String>;

    /// Returns the active output sample rate in Hz.
    fn sample_rate(&self) -> u32;
}

/// Cross-platform audio output backed by CPAL (WASAPI Shared on Windows).
pub struct CpalOutput {
    _stream: Stream,
    device_name: Option<String>,
    sample_rate: u32,
}

impl CpalOutput {
    /// Opens the system default output device in shared mode and wires `RealTimeConsumer`.
    pub fn open_default(mut consumer: RealTimeConsumer) -> AppResult<Self> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| AppError::Audio {
                message: "No default audio output device available".to_owned(),
            })?;

        let device_name = device.description().ok().map(|d| d.name().to_owned());
        let supported = device
            .default_output_config()
            .map_err(|err| AppError::Audio {
                message: format!("Failed to query default output config: {err}"),
            })?;

        let sample_rate = supported.sample_rate();
        let channels = supported.channels();
        let config: StreamConfig = supported.into();

        let err_fn = |err| {
            eprintln!("Daytona audio output stream error: {err}");
        };

        let stream = match supported.sample_format() {
            SampleFormat::F32 => device
                .build_output_stream(
                    config,
                    move |data: &mut [f32], _| {
                        render_to_device_channels_f32(&mut consumer, data, channels as usize);
                    },
                    err_fn,
                    None,
                )
                .map_err(|err| AppError::Audio {
                    message: format!("Failed to build f32 output stream: {err}"),
                })?,
            SampleFormat::I16 => device
                .build_output_stream(
                    config,
                    move |data: &mut [i16], _| {
                        let mut scratch = [0.0_f32; 512];
                        render_converted_i16(&mut consumer, data, channels as usize, &mut scratch);
                    },
                    err_fn,
                    None,
                )
                .map_err(|err| AppError::Audio {
                    message: format!("Failed to build i16 output stream: {err}"),
                })?,
            other => {
                return Err(AppError::Audio {
                    message: format!("Unsupported output device sample format: {other:?}"),
                });
            }
        };

        stream.play().map_err(|err| AppError::Audio {
            message: format!("Failed to start audio output stream: {err}"),
        })?;

        Ok(Self {
            _stream: stream,
            device_name,
            sample_rate,
        })
    }
}

impl AudioOutput for CpalOutput {
    fn active_device_name(&self) -> Option<String> {
        self.device_name.clone()
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }
}

/// Real-time channel adapter for `f32` output devices (zero heap allocation).
fn render_to_device_channels_f32(
    consumer: &mut RealTimeConsumer,
    output: &mut [f32],
    channels: usize,
) {
    if channels == 2 {
        consumer.render_interleaved_stereo(output);
        return;
    }
    if channels == 0 {
        return;
    }

    let mut stereo_buf = [0.0_f32; 512];
    let total_frames = output.len() / channels;
    let mut frame_offset = 0;

    while frame_offset < total_frames {
        let batch_frames = (total_frames - frame_offset).min(stereo_buf.len() / 2);
        let stereo_slice = &mut stereo_buf[..batch_frames * 2];
        consumer.render_interleaved_stereo(stereo_slice);

        for i in 0..batch_frames {
            let l = stereo_slice[i * 2];
            let r = stereo_slice[i * 2 + 1];
            let base = (frame_offset + i) * channels;
            if channels == 1 {
                output[base] = (l + r) * 0.5;
            } else {
                output[base] = l;
                output[base + 1] = r;
                for ch in 2..channels {
                    output[base + ch] = 0.0;
                }
            }
        }
        frame_offset += batch_frames;
    }
}

/// Real-time channel adapter for `i16` output devices (zero heap allocation).
fn render_converted_i16(
    consumer: &mut RealTimeConsumer,
    output: &mut [i16],
    channels: usize,
    stereo_buf: &mut [f32; 512],
) {
    if channels == 0 {
        return;
    }

    let total_frames = output.len() / channels;
    let mut frame_offset = 0;

    while frame_offset < total_frames {
        let batch_frames = (total_frames - frame_offset).min(stereo_buf.len() / 2);
        let stereo_slice = &mut stereo_buf[..batch_frames * 2];
        consumer.render_interleaved_stereo(stereo_slice);

        for i in 0..batch_frames {
            let l = (stereo_slice[i * 2].clamp(-1.0, 1.0) * 32767.0) as i16;
            let r = (stereo_slice[i * 2 + 1].clamp(-1.0, 1.0) * 32767.0) as i16;
            let base = (frame_offset + i) * channels;
            if channels == 1 {
                output[base] = ((i32::from(l) + i32::from(r)) / 2) as i16;
            } else {
                output[base] = l;
                output[base + 1] = r;
                for ch in 2..channels {
                    output[base + ch] = 0;
                }
            }
        }
        frame_offset += batch_frames;
    }
}

/// Deterministic headless audio output for automated unit/integration tests.
pub struct NullAudioOutput {
    consumer: RealTimeConsumer,
    sample_rate: u32,
}

impl NullAudioOutput {
    #[must_use]
    pub fn new(consumer: RealTimeConsumer, sample_rate: u32) -> Self {
        Self {
            consumer,
            sample_rate,
        }
    }

    /// Pulls `frame_count` interleaved stereo `f32` frames through the real-time consumer.
    pub fn pull_stereo_frames(&mut self, frame_count: usize) -> Vec<f32> {
        let mut buf = vec![0.0_f32; frame_count * 2];
        self.consumer.render_interleaved_stereo(&mut buf);
        buf
    }
}

impl AudioOutput for NullAudioOutput {
    fn active_device_name(&self) -> Option<String> {
        Some("Null Headless Output".to_owned())
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }
}
