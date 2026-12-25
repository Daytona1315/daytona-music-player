use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use audio_engine::{
    AudioEngine, DecodedStream, DspChain, DspProcessor, EngineConfig, PlaybackController,
    PlaybackState, ReplayGainConfig, ReplayGainInfo, ReplayGainMode, ReplayGainProcessor,
    StereoResampler, TrackRequest, codec_registry, compute_replay_gain_linear,
    should_arm_gapless_preload,
};
use core_types::TrackId;
use symphonia::core::audio::{Channels, Position};
use symphonia::core::codecs::audio::well_known::CODEC_ID_OPUS;
use symphonia::core::codecs::audio::{AudioCodecParameters, AudioDecoderOptions};

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(prefix: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "daytona_audio_test_{prefix}_{}_{id}",
            std::process::id()
        ));
        if dir.exists() {
            fs::remove_dir_all(&dir)?;
        }
        fs::create_dir_all(&dir)?;
        Ok(Self { path: dir })
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Generates a valid stereo 16-bit PCM WAV file with a constant DC level or sine wave.
fn write_wav(
    path: &Path,
    sample_rate: u32,
    duration_ms: u32,
    amplitude: f32,
    freq_hz: Option<f32>,
) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let channels: u16 = 2;
    let bits_per_sample: u16 = 16;
    let num_frames = (u64::from(sample_rate) * u64::from(duration_ms) / 1000) as usize;
    let data_bytes = (num_frames * usize::from(channels) * 2) as u32;
    let riff_size = 36 + data_bytes;
    let byte_rate = sample_rate * u32::from(channels) * u32::from(bits_per_sample / 8);
    let block_align = channels * (bits_per_sample / 8);

    let mut buf = Vec::with_capacity((44 + data_bytes) as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&riff_size.to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16_u32.to_le_bytes());
    buf.extend_from_slice(&1_u16.to_le_bytes());
    buf.extend_from_slice(&channels.to_le_bytes());
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&byte_rate.to_le_bytes());
    buf.extend_from_slice(&block_align.to_le_bytes());
    buf.extend_from_slice(&bits_per_sample.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_bytes.to_le_bytes());

    for i in 0..num_frames {
        let val = match freq_hz {
            Some(f) => {
                let phase = (i as f32 * f * std::f32::consts::TAU) / (sample_rate as f32);
                phase.sin() * amplitude
            }
            None => amplitude,
        };
        let sample = (val.clamp(-1.0, 1.0) * 32_767.0) as i16;
        buf.extend_from_slice(&sample.to_le_bytes());
        buf.extend_from_slice(&sample.to_le_bytes());
    }

    fs::write(path, buf)?;
    Ok(())
}

fn wait_until<F>(timeout: Duration, mut pred: F) -> bool
where
    F: FnMut() -> bool,
{
    let start = Instant::now();
    while start.elapsed() < timeout {
        if pred() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    pred()
}

fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f32 = samples.iter().map(|s| s * s).sum();
    (sum_sq / samples.len() as f32).sqrt()
}

#[test]
fn codec_registry_registers_pure_rust_opus_decoder() -> Result<(), Box<dyn std::error::Error>> {
    let mut params = AudioCodecParameters::new();
    params
        .for_codec(CODEC_ID_OPUS)
        .with_sample_rate(48_000)
        .with_channels(Channels::Positioned(Position::FRONT_LEFT | Position::FRONT_RIGHT));

    let decoder = codec_registry().make_audio_decoder(&params, &AudioDecoderOptions::default())?;
    assert_eq!(decoder.codec_params().codec, CODEC_ID_OPUS);
    Ok(())
}

#[test]
fn replay_gain_math_anti_clipping_and_dsp_chain() {
    let info = ReplayGainInfo {
        track_gain_db: Some(-6.0),
        track_peak: Some(0.95),
        album_gain_db: Some(6.0),
        album_peak: Some(0.9),
    };

    // Mode Off => unity gain.
    assert!((compute_replay_gain_linear(info, ReplayGainConfig::default()) - 1.0).abs() < 1e-6);

    // Track mode (-6 dB ≈ 0.5012).
    let track_cfg = ReplayGainConfig {
        mode: ReplayGainMode::Track,
        preamp_db: 0.0,
        prevent_clipping: true,
    };
    let track_lin = compute_replay_gain_linear(info, track_cfg);
    assert!((track_lin - 0.501_187).abs() < 0.01);

    // Album mode (+6 dB ≈ 2.0), clamped by peak 0.9 => max safe gain = 1 / 0.9 ≈ 1.111.
    let album_cfg = ReplayGainConfig {
        mode: ReplayGainMode::Album,
        preamp_db: 0.0,
        prevent_clipping: true,
    };
    let clamped_lin = compute_replay_gain_linear(info, album_cfg);
    assert!((clamped_lin - (1.0 / 0.9)).abs() < 1e-4);

    // DspChain applies processor in-place without allocating.
    let mut chain = DspChain::new();
    chain.push(Box::new(ReplayGainProcessor::new(info, track_cfg)));
    let mut buf = [0.8_f32, -0.8, 0.4, -0.4];
    chain.process_in_place(&mut buf);
    assert!((buf[0] - 0.8 * track_lin).abs() < 1e-4);
    assert!((buf[1] + 0.8 * track_lin).abs() < 1e-4);

    // Also test direct trait method.
    let mut proc = ReplayGainProcessor::new(info, track_cfg);
    let mut buf2 = [1.0_f32, -1.0];
    proc.process_in_place(&mut buf2);
    assert!((buf2[0] - track_lin).abs() < 1e-4);
}

#[test]
fn resampler_converts_44100_to_48000_accurately() -> Result<(), Box<dyn std::error::Error>> {
    let mut resampler = StereoResampler::new(44_100, 48_000)?;
    let input_frames = 44_100_usize;
    let mut input = Vec::with_capacity(input_frames * 2);
    for i in 0..input_frames {
        let phase = (i as f32 * 440.0 * std::f32::consts::TAU) / 44_100.0;
        let s = phase.sin() * 0.5;
        input.push(s);
        input.push(s);
    }

    let mut output = Vec::new();
    resampler.process(&input, &mut output)?;
    resampler.flush(&mut output)?;

    let out_frames = output.len() / 2;
    assert!(
        (47_000..=49_000).contains(&out_frames),
        "Expected ~48,000 resampled frames, got {out_frames}"
    );
    assert!(rms(&output) > 0.25, "Expected strong non-zero resampled sine wave");
    Ok(())
}

#[test]
fn decoded_stream_decodes_resamples_and_seeks() -> Result<(), Box<dyn std::error::Error>> {
    let tmp = TempDirGuard::new("decoder")?;
    let wav = tmp.path().join("tone_44k.wav");
    write_wav(&wav, 44_100, 2_000, 0.5, Some(440.0))?;

    let mut stream = DecodedStream::open(&wav, 48_000)?;
    assert_eq!(stream.source_sample_rate(), 44_100);
    assert_eq!(stream.output_sample_rate(), 48_000);
    assert!((1950..=2050).contains(&stream.duration_ms()));

    let mut pcm = Vec::new();
    let has_more = stream.decode_next_chunk(&mut pcm)?;
    assert!(has_more);
    assert!(!pcm.is_empty());
    assert!(rms(&pcm) > 0.1);

    let seeked = stream.seek_ms(1_000)?;
    assert!(
        (950..=1050).contains(&seeked),
        "Expected seek near 1000ms, got {seeked}ms"
    );

    Ok(())
}

#[test]
fn headless_engine_play_pause_resume_seek_volume_mute() -> Result<(), Box<dyn std::error::Error>> {
    let tmp = TempDirGuard::new("playback")?;
    let wav = tmp.path().join("track.wav");
    write_wav(&wav, 48_000, 2_500, 0.6, Some(440.0))?;

    let (engine, mut null_out) = AudioEngine::start_headless(48_000, EngineConfig::default())?;
    engine.load_and_play(TrackRequest {
        track_id: TrackId::new("track-1"),
        path: wav,
        replay_gain: ReplayGainInfo::default(),
    })?;

    assert!(wait_until(Duration::from_secs(2), || {
        engine.state() == PlaybackState::Playing
    }));
    // Let decoder fill ring buffer.
    std::thread::sleep(Duration::from_millis(40));

    // Playing yields non-zero audio.
    let playing_buf = null_out.pull_stereo_frames(2048);
    let playing_rms = rms(&playing_buf);
    assert!(playing_rms > 0.25, "Expected active audio, rms={playing_rms}");

    // Pause yields exact silence immediately.
    engine.pause()?;
    let paused_buf = null_out.pull_stereo_frames(512);
    assert!(paused_buf.iter().all(|&s| s == 0.0));

    // Resume restores audio.
    engine.resume()?;
    assert!(wait_until(Duration::from_secs(1), || {
        engine.state() == PlaybackState::Playing
    }));
    let resumed_buf = null_out.pull_stereo_frames(2048);
    assert!(rms(&resumed_buf) > 0.25);

    // Mute ramps gain down to silence.
    engine.set_muted(true);
    let _ramp = null_out.pull_stereo_frames(2048);
    let muted_buf = null_out.pull_stereo_frames(1024);
    assert!(rms(&muted_buf) < 0.01, "Expected muted silence");

    // Unmute at 0.25 volume.
    engine.set_muted(false);
    engine.set_volume(0.25);
    let _ramp_up = null_out.pull_stereo_frames(2048);
    let quiet_buf = null_out.pull_stereo_frames(2048);
    let quiet_rms = rms(&quiet_buf);
    assert!(
        quiet_rms > 0.05 && quiet_rms < playing_rms * 0.5,
        "Expected attenuated audio at 0.25 volume, quiet_rms={quiet_rms}, full_rms={playing_rms}"
    );

    // Seek moves snapshot position cleanly.
    engine.seek_ms(1_200)?;
    assert!(wait_until(Duration::from_secs(1), || {
        let pos = engine.snapshot().position_ms;
        (1_150..=1_300).contains(&pos)
    }));

    Ok(())
}

#[test]
fn rapid_track_switching_cancels_intermediate_loads() -> Result<(), Box<dyn std::error::Error>> {
    let tmp = TempDirGuard::new("rapid_switch")?;
    let mut requests = Vec::new();
    for i in 1..=6 {
        let path = tmp.path().join(format!("track_{i}.wav"));
        write_wav(&path, 48_000, 1_500, 0.4, Some(220.0 * i as f32))?;
        requests.push(TrackRequest {
            track_id: TrackId::new(format!("track-{i}")),
            path,
            replay_gain: ReplayGainInfo::default(),
        });
    }

    let cfg = EngineConfig {
        switch_debounce: Duration::from_millis(40),
        ..Default::default()
    };
    let (engine, mut null_out) = AudioEngine::start_headless(48_000, cfg)?;

    // Fire 6 rapid track switches back-to-back.
    for req in requests {
        engine.load_and_play(req)?;
    }

    assert!(wait_until(Duration::from_secs(2), || {
        let snap = engine.snapshot();
        snap.state == PlaybackState::Playing
            && snap.current_track_id.as_ref().map(TrackId::as_str) == Some("track-6")
    }));

    std::thread::sleep(Duration::from_millis(40));
    let samples = null_out.pull_stereo_frames(2048);
    assert!(rms(&samples) > 0.15, "Final track after rapid switch must play cleanly");

    Ok(())
}

#[test]
fn deferred_gapless_preload_arms_near_eof_and_transitions_seamlessly()
-> Result<(), Box<dyn std::error::Error>> {
    // Unit-check the helper invariant directly first.
    assert!(!should_arm_gapless_preload(48_000, 48_000, 180_000, 12_000));
    assert!(should_arm_gapless_preload(48_000 * 170, 48_000, 180_000, 12_000));

    let tmp = TempDirGuard::new("gapless")?;
    let track_a_path = tmp.path().join("a.wav");
    let track_b_path = tmp.path().join("b.wav");
    // Use constant non-zero amplitudes (0.3 for A, 0.7 for B) so any silence gap at the
    // boundary is immediately detectable.
    write_wav(&track_a_path, 48_000, 2_000, 0.3, None)?;
    write_wav(&track_b_path, 48_000, 1_500, 0.7, None)?;

    let cfg = EngineConfig {
        switch_debounce: Duration::from_millis(20),
        // Only preload when <= 400ms remain of the 2000ms track A,
        // and keep ring buffer small (0.4s) so the decoder cannot read ahead to EOF on start.
        gapless_preload_remaining_ms: 400,
        ring_buffer_seconds: 0.4,
    };
    let (engine, mut null_out) = AudioEngine::start_headless(48_000, cfg)?;

    engine.load_and_play(TrackRequest {
        track_id: TrackId::new("track-a"),
        path: track_a_path,
        replay_gain: ReplayGainInfo::default(),
    })?;

    assert!(wait_until(Duration::from_secs(2), || {
        engine.state() == PlaybackState::Playing
    }));

    engine.set_next_track(Some(TrackRequest {
        track_id: TrackId::new("track-b"),
        path: track_b_path,
        replay_gain: ReplayGainInfo::default(),
    }))?;

    // Give decoder a moment to fill the initial 0.4s ring buffer.
    std::thread::sleep(Duration::from_millis(60));
    // Deferred invariant: Track B MUST NOT be preloaded while > 1.5s remain in Track A!
    assert_eq!(
        engine.preloaded_track_id(),
        None,
        "Gapless preload must remain deferred near the start of Track A"
    );

    // Pull audio steadily across the 2.0s Track A boundary into Track B.
    let mut saw_track_a_level = false;
    let mut saw_track_b_level = false;
    let mut had_zero_frame_during_transition = false;

    // Total 2.6 seconds at 48 kHz = ~125 blocks of 1024 frames.
    for block_idx in 0..130 {
        let block = null_out.pull_stereo_frames(1024);
        let block_rms = rms(&block);
        if (0.20..=0.40).contains(&block_rms) {
            saw_track_a_level = true;
        }
        if block_rms >= 0.55 {
            saw_track_b_level = true;
        }
        // After startup ramp (block 2..115 covers A -> B transition), audio must stay continuous.
        if (2..=115).contains(&block_idx) && block.iter().any(|&s| s.abs() < 0.05) {
            had_zero_frame_during_transition = true;
        }
        std::thread::sleep(Duration::from_millis(4));
    }

    assert!(saw_track_a_level, "Expected Track A samples (~0.3)");
    assert!(saw_track_b_level, "Expected Track B samples (~0.7) after gapless swap");
    assert!(
        !had_zero_frame_during_transition,
        "Detected silence gap during gapless A->B transition"
    );
    assert_eq!(engine.gapless_transition_count(), 1);
    assert_eq!(
        engine
            .snapshot()
            .current_track_id
            .as_ref()
            .map(TrackId::as_str),
        Some("track-b")
    );

    Ok(())
}

#[test]
fn windows_safe_tag_edit_releases_file_handle_and_resumes() -> Result<(), Box<dyn std::error::Error>> {
    let tmp = TempDirGuard::new("tag_edit")?;
    let wav = tmp.path().join("editable.wav");
    write_wav(&wav, 48_000, 2_000, 0.45, Some(440.0))?;

    let (engine, mut null_out) = AudioEngine::start_headless(48_000, EngineConfig::default())?;
    engine.load_and_play(TrackRequest {
        track_id: TrackId::new("editable-1"),
        path: wav.clone(),
        replay_gain: ReplayGainInfo::default(),
    })?;

    assert!(wait_until(Duration::from_secs(2), || {
        engine.state() == PlaybackState::Playing
    }));
    std::thread::sleep(Duration::from_millis(40));
    let _played = null_out.pull_stereo_frames(4800); // ~100ms played

    // Suspend releases the open file handle on Windows while preserving playback point.
    let saved = engine
        .suspend_for_tag_edit()?
        .ok_or("Expected SavedPlaybackPoint when suspending active track")?;
    assert!(saved.was_playing);
    assert!(saved.position_ms >= 80);

    // Perform an atomic file replacement on Windows (would fail with sharing violation if handle leaked).
    let temp_wav = tmp.path().join("editable.wav.new");
    write_wav(&temp_wav, 48_000, 2_000, 0.55, Some(880.0))?;
    fs::remove_file(&wav)?;
    fs::rename(&temp_wav, &wav)?;

    // Resume playback seamlessly from saved point.
    engine.resume_after_tag_edit(saved)?;
    assert!(wait_until(Duration::from_secs(2), || {
        engine.state() == PlaybackState::Playing
    }));
    std::thread::sleep(Duration::from_millis(40));
    let resumed = null_out.pull_stereo_frames(2048);
    assert!(rms(&resumed) > 0.25, "Expected playback to resume cleanly after tag edit");

    Ok(())
}

#[test]
fn wasapi_default_output_device_smoke() {
    match AudioEngine::start_default(EngineConfig::default()) {
        Ok(engine) => {
            let snap = engine.snapshot();
            eprintln!(
                "[WASAPI] Opened default output device: {:?} @ {} Hz",
                snap.device_name, snap.sample_rate
            );
            assert!(snap.sample_rate >= 8_000);
            assert_eq!(snap.state, PlaybackState::Stopped);
        }
        Err(err) => {
            // Headless CI environments may have no audio endpoint; error must still be graceful.
            eprintln!("[WASAPI] No default audio endpoint available (graceful error): {err}");
        }
    }
}
