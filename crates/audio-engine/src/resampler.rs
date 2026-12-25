use core_types::{AppError, AppResult};
use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Resampler};

const CHANNELS: usize = 2;
const INPUT_CHUNK_FRAMES: usize = 1024;

/// High-quality stereo `f32` sample-rate converter backed by `rubato::Fft`.
/// Runs zero-overhead pass-through whenever `input_rate == output_rate`.
pub struct StereoResampler {
    inner: Option<FftResamplerState>,
}

struct FftResamplerState {
    fft: Fft<f32>,
    pending_in: Vec<f32>,
    chunk_out: Vec<f32>,
}

impl StereoResampler {
    /// Creates a stereo resampler from `input_rate` Hz to `output_rate` Hz.
    pub fn new(input_rate: u32, output_rate: u32) -> AppResult<Self> {
        if input_rate == 0 || output_rate == 0 {
            return Err(AppError::Audio {
                message: format!("Invalid sample rates: in={input_rate}, out={output_rate}"),
            });
        }

        if input_rate == output_rate {
            return Ok(Self { inner: None });
        }

        let fft = Fft::<f32>::new(
            input_rate as usize,
            output_rate as usize,
            INPUT_CHUNK_FRAMES,
            CHANNELS,
            FixedSync::Input,
        )
        .map_err(|err| AppError::Audio {
            message: format!("Failed to construct FFT resampler ({input_rate}->{output_rate}): {err}"),
        })?;

        let max_out_frames = fft.output_frames_max();
        Ok(Self {
            inner: Some(FftResamplerState {
                fft,
                pending_in: Vec::with_capacity(INPUT_CHUNK_FRAMES * CHANNELS * 2),
                chunk_out: vec![0.0; max_out_frames * CHANNELS],
            }),
        })
    }

    /// Processes interleaved stereo `input` samples and appends resampled stereo frames to `output`.
    pub fn process(&mut self, input: &[f32], output: &mut Vec<f32>) -> AppResult<()> {
        let Some(state) = &mut self.inner else {
            output.extend_from_slice(input);
            return Ok(());
        };

        state.pending_in.extend_from_slice(input);

        let needed_frames = state.fft.input_frames_next();
        let needed_samples = needed_frames * CHANNELS;

        while state.pending_in.len() >= needed_samples {
            let out_frames_max = state.chunk_out.len() / CHANNELS;
            let in_adapter = InterleavedSlice::new(
                &state.pending_in[..needed_samples],
                CHANNELS,
                needed_frames,
            )
            .map_err(|err| AppError::Audio {
                message: format!("Resampler input adapter error: {err}"),
            })?;

            let mut out_adapter =
                InterleavedSlice::new_mut(&mut state.chunk_out, CHANNELS, out_frames_max).map_err(
                    |err| AppError::Audio {
                        message: format!("Resampler output adapter error: {err}"),
                    },
                )?;

            let (consumed_frames, produced_frames) = state
                .fft
                .process_into_buffer(&in_adapter, &mut out_adapter, None)
                .map_err(|err| AppError::Audio {
                    message: format!("Resampling failed: {err}"),
                })?;

            output.extend_from_slice(&state.chunk_out[..produced_frames * CHANNELS]);
            state.pending_in.drain(..consumed_frames * CHANNELS);
        }

        Ok(())
    }

    /// Flushes any trailing buffered samples at track EOF into `output`.
    pub fn flush(&mut self, output: &mut Vec<f32>) -> AppResult<()> {
        let Some(state) = &mut self.inner else {
            return Ok(());
        };
        if state.pending_in.is_empty() {
            return Ok(());
        }

        let needed_frames = state.fft.input_frames_next();
        let actual_frames = state.pending_in.len() / CHANNELS;
        let needed_samples = needed_frames * CHANNELS;
        state.pending_in.resize(needed_samples, 0.0);

        let out_frames_max = state.chunk_out.len() / CHANNELS;
        let in_adapter =
            InterleavedSlice::new(&state.pending_in[..needed_samples], CHANNELS, needed_frames)
                .map_err(|err| AppError::Audio {
                    message: format!("Resampler flush input adapter error: {err}"),
                })?;

        let mut out_adapter =
            InterleavedSlice::new_mut(&mut state.chunk_out, CHANNELS, out_frames_max).map_err(
                |err| AppError::Audio {
                    message: format!("Resampler flush output adapter error: {err}"),
                },
            )?;

        let (_, produced_frames) = state
            .fft
            .process_into_buffer(&in_adapter, &mut out_adapter, None)
            .map_err(|err| AppError::Audio {
                message: format!("Resampler flush failed: {err}"),
            })?;

        // Trim padded silence proportionally to actual input frames.
        let keep_frames = if needed_frames > 0 {
            ((produced_frames as f64) * (actual_frames as f64 / needed_frames as f64))
                .round()
                .min(produced_frames as f64) as usize
        } else {
            0
        };

        output.extend_from_slice(&state.chunk_out[..keep_frames * CHANNELS]);
        state.pending_in.clear();
        Ok(())
    }

    /// Clears internal filter delay buffers (call after seeking).
    pub fn reset(&mut self) {
        if let Some(state) = &mut self.inner {
            state.fft.reset();
            state.pending_in.clear();
        }
    }
}
