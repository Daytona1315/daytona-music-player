use std::fs::File;
use std::path::Path;
use std::sync::OnceLock;

use core_types::{AppError, AppResult};
use symphonia::core::audio::{Audio, GenericAudioBufferRef};
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::common::Tier;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::{Time, Timestamp};
use symphonia_opus::OpusDecoder;

use crate::resampler::StereoResampler;

static CODEC_REGISTRY: OnceLock<CodecRegistry> = OnceLock::new();

/// Returns the shared Symphonia `CodecRegistry` with all built-in codecs + pure-Rust `OpusDecoder`.
pub fn codec_registry() -> &'static CodecRegistry {
    CODEC_REGISTRY.get_or_init(|| {
        let mut registry = CodecRegistry::new();
        symphonia::default::register_enabled_codecs(&mut registry);
        registry.register_audio_decoder_at_tier::<OpusDecoder>(Tier::Fallback);
        registry
    })
}

/// Active decoded audio stream reading from a local file and producing resampled stereo `f32` PCM.
pub struct DecodedStream {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    source_sample_rate: u32,
    output_sample_rate: u32,
    duration_ms: u64,
    resampler: StereoResampler,
    raw_stereo_scratch: Vec<f32>,
    eof_reached: bool,
}

impl DecodedStream {
    /// Opens an audio file via Symphonia (gapless-enabled) and prepares resampling to `output_sample_rate`.
    pub fn open(path: &Path, output_sample_rate: u32) -> AppResult<Self> {
        let file = File::open(path).map_err(|err| AppError::Audio {
            message: format!("Failed to open audio file '{}': {err}", path.display()),
        })?;
        let mss = MediaSourceStream::new(Box::new(file), Default::default());

        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }

        let format_opts = FormatOptions::default();

        let format = symphonia::default::get_probe()
            .probe(&hint, mss, format_opts, MetadataOptions::default())
            .map_err(|err| AppError::Audio {
                message: format!("Unsupported or corrupted audio file '{}': {err}", path.display()),
            })?;

        let track = format
            .default_track(TrackType::Audio)
            .ok_or_else(|| AppError::Audio {
                message: format!("No audio stream found in '{}'", path.display()),
            })?;

        let track_id = track.id;
        let audio_params = track
            .codec_params
            .as_ref()
            .and_then(|cp| cp.audio())
            .ok_or_else(|| AppError::Audio {
                message: format!("Missing audio codec parameters in '{}'", path.display()),
            })?;

        let source_sample_rate = audio_params.sample_rate.unwrap_or(output_sample_rate);
        let duration_ms = track
            .num_frames
            .zip(track.time_base)
            .and_then(|(frames, tb)| {
                let ts = Timestamp::new(frames.min(i64::MAX as u64) as i64);
                tb.calc_time(ts)
            })
            .map(|t| t.as_millis().max(0) as u64)
            .unwrap_or(0);

        let decoder = codec_registry()
            .make_audio_decoder(audio_params, &AudioDecoderOptions::default())
            .map_err(|err| AppError::Audio {
                message: format!("Failed to initialize decoder for '{}': {err}", path.display()),
            })?;

        let resampler = StereoResampler::new(source_sample_rate, output_sample_rate)?;

        Ok(Self {
            format,
            decoder,
            track_id,
            source_sample_rate,
            output_sample_rate,
            duration_ms,
            resampler,
            raw_stereo_scratch: Vec::with_capacity(8192),
            eof_reached: false,
        })
    }

    #[must_use]
    pub const fn source_sample_rate(&self) -> u32 {
        self.source_sample_rate
    }

    #[must_use]
    pub const fn output_sample_rate(&self) -> u32 {
        self.output_sample_rate
    }

    #[must_use]
    pub const fn duration_ms(&self) -> u64 {
        self.duration_ms
    }

    #[must_use]
    pub const fn is_eof(&self) -> bool {
        self.eof_reached
    }

    /// Seeks cleanly to `position_ms`, resetting decoder and resampler filter state.
    pub fn seek_ms(&mut self, position_ms: u64) -> AppResult<u64> {
        let seeked = self
            .format
            .seek(
                SeekMode::Accurate,
                SeekTo::Time {
                    time: Time::from_millis_u64(position_ms),
                    track_id: Some(self.track_id),
                },
            )
            .map_err(|err| AppError::Audio {
                message: format!("Seek to {position_ms}ms failed: {err}"),
            })?;

        self.decoder.reset();
        self.resampler.reset();
        self.eof_reached = false;

        let actual_ms = self
            .format
            .tracks()
            .iter()
            .find(|t| t.id == self.track_id)
            .and_then(|t| t.time_base)
            .and_then(|tb| tb.calc_time(seeked.actual_ts))
            .map(|t| t.as_millis().max(0) as u64)
            .unwrap_or(position_ms);

        Ok(actual_ms)
    }

    /// Decodes the next packet into interleaved stereo `f32` samples at `output_sample_rate`.
    /// Returns `Ok(true)` if samples were produced or more packets remain, `Ok(false)` on clean EOF.
    pub fn decode_next_chunk(&mut self, out: &mut Vec<f32>) -> AppResult<bool> {
        if self.eof_reached {
            return Ok(false);
        }

        loop {
            let packet = match self.format.next_packet() {
                Ok(Some(packet)) => packet,
                Ok(None) => {
                    self.eof_reached = true;
                    self.resampler.flush(out)?;
                    return Ok(false);
                }
                Err(SymphoniaError::IoError(err))
                    if err.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    self.eof_reached = true;
                    self.resampler.flush(out)?;
                    return Ok(false);
                }
                Err(SymphoniaError::ResetRequired) => {
                    self.decoder.reset();
                    continue;
                }
                Err(err) => {
                    return Err(AppError::Audio {
                        message: format!("Packet read error: {err}"),
                    });
                }
            };

            if packet.track_id != self.track_id {
                continue;
            }

            let decoded = match self.decoder.decode(&packet) {
                Ok(buf) => buf,
                Err(SymphoniaError::DecodeError(_)) => continue,
                Err(SymphoniaError::ResetRequired) => {
                    self.decoder.reset();
                    continue;
                }
                Err(err) => {
                    return Err(AppError::Audio {
                        message: format!("Audio decode error: {err}"),
                    });
                }
            };

            self.raw_stereo_scratch.clear();
            convert_to_interleaved_stereo_f32(&decoded, &mut self.raw_stereo_scratch);

            if !self.raw_stereo_scratch.is_empty() {
                self.resampler.process(&self.raw_stereo_scratch, out)?;
                return Ok(true);
            }
        }
    }
}

/// Converts any Symphonia `GenericAudioBufferRef` (u8/i16/i24/i32/f32/f64, mono/stereo/multi)
/// into interleaved stereo `f32` samples in `[-1.0, 1.0]`.
fn convert_to_interleaved_stereo_f32(buf: &GenericAudioBufferRef<'_>, out: &mut Vec<f32>) {
    match buf {
        GenericAudioBufferRef::F32(b) => write_stereo_audio(*b, out, |s| *s),
        GenericAudioBufferRef::F64(b) => write_stereo_audio(*b, out, |s| *s as f32),
        GenericAudioBufferRef::S16(b) => write_stereo_audio(*b, out, |s| f32::from(*s) / 32768.0),
        GenericAudioBufferRef::S24(b) => {
            write_stereo_audio(*b, out, |s| s.inner() as f32 / 8_388_608.0)
        }
        GenericAudioBufferRef::S32(b) => {
            write_stereo_audio(*b, out, |s| (*s as f64 / 2_147_483_648.0) as f32)
        }
        GenericAudioBufferRef::U8(b) => {
            write_stereo_audio(*b, out, |s| (f32::from(*s) - 128.0) / 128.0)
        }
        GenericAudioBufferRef::U16(b) => {
            write_stereo_audio(*b, out, |s| (f32::from(*s) - 32768.0) / 32768.0)
        }
        GenericAudioBufferRef::U24(b) => {
            write_stereo_audio(*b, out, |s| (s.inner() as f32 - 8_388_608.0) / 8_388_608.0)
        }
        GenericAudioBufferRef::U32(b) => {
            write_stereo_audio(*b, out, |s| ((*s as f64 - 2_147_483_648.0) / 2_147_483_648.0) as f32)
        }
        GenericAudioBufferRef::S8(b) => write_stereo_audio(*b, out, |s| f32::from(*s) / 128.0),
    }
}

fn write_stereo_audio<S, A, F>(buf: &A, out: &mut Vec<f32>, to_f32: F)
where
    S: symphonia::core::audio::sample::Sample,
    A: Audio<S>,
    F: Fn(&S) -> f32,
{
    let frames = buf.frames();
    if frames == 0 {
        return;
    }

    let Some(left) = buf.plane(0) else {
        return;
    };

    out.reserve(frames * 2);

    if let Some(right) = buf.plane(1) {
        for (l, r) in left.iter().zip(right.iter()).take(frames) {
            out.push(to_f32(l));
            out.push(to_f32(r));
        }
    } else {
        for sample in left.iter().take(frames) {
            let v = to_f32(sample);
            out.push(v);
            out.push(v);
        }
    }
}
