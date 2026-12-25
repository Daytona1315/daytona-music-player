use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use core_types::{
    AppError, AppResult, PlaybackSnapshot, PlaybackState, ReplayGainConfig, ReplayGainInfo,
    TrackId,
};
use crossbeam_channel::{Receiver, Sender, bounded};
use ringbuf::traits::{Observer, Producer, Split};
use ringbuf::{HeapProd, HeapRb};

use crate::decoder::DecodedStream;
use crate::dsp::{DspProcessor, ReplayGainProcessor};
use crate::output::{AudioOutput, CpalOutput, NullAudioOutput, RealTimeConsumer, SharedPlaybackAtomics};

/// Track playback request supplied by the application/library layer.
#[derive(Debug, Clone)]
pub struct TrackRequest {
    pub track_id: TrackId,
    pub path: PathBuf,
    pub replay_gain: ReplayGainInfo,
}

/// Saved playback point returned when releasing a Windows file handle for tag editing.
#[derive(Debug, Clone)]
pub struct SavedPlaybackPoint {
    pub track: TrackRequest,
    pub position_ms: u64,
    pub was_playing: bool,
}

/// Configurable engine behavior parameters.
#[derive(Debug, Clone, Copy)]
pub struct EngineConfig {
    /// Debounce delay when consecutive track-load commands arrive rapidly.
    pub switch_debounce: Duration,
    /// Deferred gapless preload triggers only when remaining duration drops below this threshold.
    pub gapless_preload_remaining_ms: u64,
    /// Ring buffer capacity in seconds of stereo `f32` audio.
    pub ring_buffer_seconds: f32,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            switch_debounce: Duration::from_millis(55),
            gapless_preload_remaining_ms: 12_000,
            ring_buffer_seconds: 2.0,
        }
    }
}

/// Control-plane contract exposed to the application shell.
pub trait PlaybackController: Send + Sync {
    fn state(&self) -> PlaybackState;
    fn snapshot(&self) -> PlaybackSnapshot;
}

enum DecoderCommand {
    Load {
        generation: u64,
        request: TrackRequest,
        start_position_ms: u64,
        autoplay: bool,
    },
    SetNext(Option<TrackRequest>),
    Seek(u64),
    Pause,
    Resume,
    Stop,
    SetReplayGain(ReplayGainConfig),
    SuspendForTagEdit(Sender<Option<SavedPlaybackPoint>>),
    Shutdown,
}

#[derive(Debug, Clone)]
struct SharedMetadata {
    state: PlaybackState,
    current_track: Option<TrackRequest>,
    preloaded_track_id: Option<TrackId>,
    duration_ms: u64,
    base_position_ms: u64,
    replay_gain: ReplayGainConfig,
    /// Counts how many seamless gapless track transitions occurred (useful for telemetry & tests).
    gapless_transitions: u64,
}

impl Default for SharedMetadata {
    fn default() -> Self {
        Self {
            state: PlaybackState::Stopped,
            current_track: None,
            preloaded_track_id: None,
            duration_ms: 0,
            base_position_ms: 0,
            replay_gain: ReplayGainConfig::default(),
            gapless_transitions: 0,
        }
    }
}

/// Thread-safe audio playback engine enforcing real-time safety, cancellable debounced
/// rapid track switching, ReplayGain, and deferred gapless transitions.
pub struct AudioEngine {
    cmd_tx: Sender<DecoderCommand>,
    load_generation: Arc<AtomicU64>,
    atomics: Arc<SharedPlaybackAtomics>,
    meta: Arc<Mutex<SharedMetadata>>,
    sample_rate: u32,
    device_name: Option<String>,
    /// Held inside a Mutex solely so `AudioEngine` is `Send + Sync` even when `CpalOutput` is `!Sync`.
    _output: Mutex<Option<Box<dyn AudioOutput>>>,
    decoder_thread: Option<JoinHandle<()>>,
}

impl AudioEngine {
    /// Starts the engine wired to the host OS default audio device (WASAPI Shared on Windows).
    pub fn start_default(config: EngineConfig) -> AppResult<Self> {
        let atomics = Arc::new(SharedPlaybackAtomics::new());
        let default_rate = probe_default_sample_rate().unwrap_or(48_000);
        let rb_samples = ((default_rate as f32 * config.ring_buffer_seconds) as usize).max(8192) * 2;
        let rb = HeapRb::<f32>::new(rb_samples);
        let (prod, cons) = rb.split();

        let consumer = RealTimeConsumer::new(cons, Arc::clone(&atomics));
        let output = CpalOutput::open_default(consumer)?;
        let sample_rate = output.sample_rate();
        let device_name = output.active_device_name();

        Self::spawn_with_producer(
            config,
            prod,
            atomics,
            sample_rate,
            device_name,
            Some(Box::new(output)),
        )
    }

    /// Starts the engine with a deterministic headless `NullAudioOutput` for automated testing.
    pub fn start_headless(
        sample_rate: u32,
        config: EngineConfig,
    ) -> AppResult<(Self, NullAudioOutput)> {
        let atomics = Arc::new(SharedPlaybackAtomics::new());
        let rb_samples = ((sample_rate as f32 * config.ring_buffer_seconds) as usize).max(8192) * 2;
        let rb = HeapRb::<f32>::new(rb_samples);
        let (prod, cons) = rb.split();

        let consumer = RealTimeConsumer::new(cons, Arc::clone(&atomics));
        let null_out = NullAudioOutput::new(consumer, sample_rate);
        let device_name = null_out.active_device_name();

        let engine =
            Self::spawn_with_producer(config, prod, atomics, sample_rate, device_name, None)?;
        Ok((engine, null_out))
    }

    fn spawn_with_producer(
        config: EngineConfig,
        prod: HeapProd<f32>,
        atomics: Arc<SharedPlaybackAtomics>,
        sample_rate: u32,
        device_name: Option<String>,
        output: Option<Box<dyn AudioOutput>>,
    ) -> AppResult<Self> {
        let (cmd_tx, cmd_rx) = bounded::<DecoderCommand>(64);
        let load_generation = Arc::new(AtomicU64::new(0));
        let meta = Arc::new(Mutex::new(SharedMetadata::default()));

        let mut worker = DecoderWorker::new(
            config,
            sample_rate,
            prod,
            cmd_rx,
            Arc::clone(&load_generation),
            Arc::clone(&atomics),
            Arc::clone(&meta),
        );

        let handle = thread::Builder::new()
            .name("daytona-audio-decoder".to_owned())
            .spawn(move || worker.run())
            .map_err(|err| AppError::Audio {
                message: format!("Failed to spawn audio decoder thread: {err}"),
            })?;

        Ok(Self {
            cmd_tx,
            load_generation,
            atomics,
            meta,
            sample_rate,
            device_name,
            _output: Mutex::new(output),
            decoder_thread: Some(handle),
        })
    }

    /// Requests immediate loading and playback of `request`.
    /// Cancels any previous in-flight load via generation counter and debounces rapid skips.
    pub fn load_and_play(&self, request: TrackRequest) -> AppResult<()> {
        self.load_at(request, 0, true)
    }

    /// Loads `request` starting at `start_position_ms`, optionally autoplaying.
    pub fn load_at(
        &self,
        request: TrackRequest,
        start_position_ms: u64,
        autoplay: bool,
    ) -> AppResult<()> {
        let generation = self.load_generation.fetch_add(1, Ordering::SeqCst) + 1;

        if let Ok(mut guard) = self.meta.lock() {
            guard.state = PlaybackState::Loading;
            guard.current_track = Some(request.clone());
            guard.preloaded_track_id = None;
            guard.base_position_ms = start_position_ms;
        }
        self.atomics.set_paused(true);
        self.atomics.reset_played_frames(0);

        self.send_cmd(DecoderCommand::Load {
            generation,
            request,
            start_position_ms,
            autoplay,
        })
    }

    /// Registers the next track in queue for **deferred** gapless preloading.
    /// Does NOT open the file immediately; preload arms only near the end of stable playback.
    pub fn set_next_track(&self, next: Option<TrackRequest>) -> AppResult<()> {
        self.send_cmd(DecoderCommand::SetNext(next))
    }

    pub fn pause(&self) -> AppResult<()> {
        self.atomics.set_paused(true);
        if let Ok(mut guard) = self.meta.lock()
            && guard.state == PlaybackState::Playing
        {
            guard.state = PlaybackState::Paused;
        }
        self.send_cmd(DecoderCommand::Pause)
    }

    pub fn resume(&self) -> AppResult<()> {
        self.send_cmd(DecoderCommand::Resume)
    }

    pub fn stop(&self) -> AppResult<()> {
        self.load_generation.fetch_add(1, Ordering::SeqCst);
        self.atomics.set_paused(true);
        self.send_cmd(DecoderCommand::Stop)
    }

    pub fn seek_ms(&self, position_ms: u64) -> AppResult<()> {
        self.send_cmd(DecoderCommand::Seek(position_ms))
    }

    pub fn set_volume(&self, volume: f32) {
        self.atomics.set_volume(volume);
    }

    pub fn set_muted(&self, muted: bool) {
        self.atomics.set_muted(muted);
    }

    pub fn set_replay_gain(&self, config: ReplayGainConfig) -> AppResult<()> {
        self.send_cmd(DecoderCommand::SetReplayGain(config))
    }

    /// Releases the currently open OS file handle (required on Windows before atomic tag editing)
    /// and returns the exact saved playback position & state for seamless restoration.
    pub fn suspend_for_tag_edit(&self) -> AppResult<Option<SavedPlaybackPoint>> {
        let (reply_tx, reply_rx) = bounded(1);
        self.send_cmd(DecoderCommand::SuspendForTagEdit(reply_tx))?;
        reply_rx
            .recv_timeout(Duration::from_secs(2))
            .map_err(|_| AppError::Audio {
                message: "Timed out waiting for decoder thread to release file handle".to_owned(),
            })
    }

    /// Restores playback right where `suspend_for_tag_edit` left off.
    pub fn resume_after_tag_edit(&self, saved: SavedPlaybackPoint) -> AppResult<()> {
        self.load_at(saved.track, saved.position_ms, saved.was_playing)
    }

    /// Returns the currently preloaded gapless track ID, if preload has armed.
    #[must_use]
    pub fn preloaded_track_id(&self) -> Option<TrackId> {
        self.meta
            .lock()
            .ok()
            .and_then(|g| g.preloaded_track_id.clone())
    }

    /// Returns how many seamless gapless transitions have occurred since engine startup.
    #[must_use]
    pub fn gapless_transition_count(&self) -> u64 {
        self.meta.lock().ok().map_or(0, |g| g.gapless_transitions)
    }

    fn send_cmd(&self, cmd: DecoderCommand) -> AppResult<()> {
        self.cmd_tx.send(cmd).map_err(|_| AppError::Audio {
            message: "Audio decoder worker thread is no longer running".to_owned(),
        })
    }
}

impl PlaybackController for AudioEngine {
    fn state(&self) -> PlaybackState {
        self.meta
            .lock()
            .ok()
            .map_or(PlaybackState::Stopped, |g| g.state)
    }

    fn snapshot(&self) -> PlaybackSnapshot {
        let played_frames = self.atomics.played_frames();
        let played_ms = if self.sample_rate > 0 {
            played_frames.saturating_mul(1000) / u64::from(self.sample_rate)
        } else {
            0
        };

        let guard = self.meta.lock().ok();
        let (state, current_track_id, duration_ms, base_position_ms, replay_gain) = match guard {
            Some(g) => (
                g.state,
                g.current_track.as_ref().map(|t| t.track_id.clone()),
                g.duration_ms,
                g.base_position_ms,
                g.replay_gain,
            ),
            None => (
                PlaybackState::Stopped,
                None,
                0,
                0,
                ReplayGainConfig::default(),
            ),
        };

        let position_ms = base_position_ms
            .saturating_add(played_ms)
            .min(duration_ms.max(base_position_ms));

        PlaybackSnapshot {
            state,
            current_track_id,
            position_ms,
            duration_ms,
            volume: self.atomics.volume(),
            muted: self.atomics.is_muted(),
            replay_gain,
            device_name: self.device_name.clone(),
            sample_rate: self.sample_rate,
        }
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(DecoderCommand::Shutdown);
        if let Some(handle) = self.decoder_thread.take() {
            let _ = handle.join();
        }
    }
}

fn probe_default_sample_rate() -> Option<u32> {
    use cpal::traits::{DeviceTrait, HostTrait};
    let host = cpal::default_host();
    let device = host.default_output_device()?;
    let config = device.default_output_config().ok()?;
    Some(config.sample_rate())
}

struct ActiveTrack {
    request: TrackRequest,
    stream: DecodedStream,
    decoded_frames_for_track: u64,
}

struct PreloadedTrack {
    request: TrackRequest,
    stream: DecodedStream,
}

struct PendingLoad {
    generation: u64,
    request: TrackRequest,
    start_position_ms: u64,
    autoplay: bool,
    ready_at: Instant,
}

struct DecoderWorker {
    config: EngineConfig,
    sample_rate: u32,
    prod: HeapProd<f32>,
    cmd_rx: Receiver<DecoderCommand>,
    load_generation: Arc<AtomicU64>,
    atomics: Arc<SharedPlaybackAtomics>,
    meta: Arc<Mutex<SharedMetadata>>,

    active: Option<ActiveTrack>,
    next_candidate: Option<TrackRequest>,
    preloaded_next: Option<PreloadedTrack>,
    pending_load: Option<PendingLoad>,

    rg_processor: ReplayGainProcessor,
    pcm_scratch: Vec<f32>,
    scratch_offset: usize,
    written_total_samples: u64,
    last_load_time: Option<Instant>,
}

impl DecoderWorker {
    fn new(
        config: EngineConfig,
        sample_rate: u32,
        prod: HeapProd<f32>,
        cmd_rx: Receiver<DecoderCommand>,
        load_generation: Arc<AtomicU64>,
        atomics: Arc<SharedPlaybackAtomics>,
        meta: Arc<Mutex<SharedMetadata>>,
    ) -> Self {
        Self {
            config,
            sample_rate,
            prod,
            cmd_rx,
            load_generation,
            atomics,
            meta,
            active: None,
            next_candidate: None,
            preloaded_next: None,
            pending_load: None,
            rg_processor: ReplayGainProcessor::new(
                ReplayGainInfo::default(),
                ReplayGainConfig::default(),
            ),
            pcm_scratch: Vec::with_capacity(16_384),
            scratch_offset: 0,
            written_total_samples: 0,
            last_load_time: None,
        }
    }

    fn run(&mut self) {
        loop {
            // 1. Drain all immediately available control commands.
            while let Ok(cmd) = self.cmd_rx.try_recv() {
                if !self.handle_command(cmd) {
                    return;
                }
            }

            // 2. Execute pending debounced track load if its window elapsed and it wasn't superseded.
            self.process_pending_load();

            // 3. Flush any pending decoded PCM into the lock-free ring buffer.
            let mut did_work = self.flush_scratch();

            // 4. Decode next chunk if ring buffer has headroom and we have an active track.
            if self.scratch_offset >= self.pcm_scratch.len() && self.prod.vacant_len() >= 2048 {
                did_work |= self.decode_step();
            }

            // 5. Sleep briefly when idle or ring buffer is full so CPU stays near 0%.
            if !did_work {
                let sleep_for = if let Some(pending) = &self.pending_load {
                    pending
                        .ready_at
                        .saturating_duration_since(Instant::now())
                        .min(Duration::from_millis(5))
                } else if self.active.is_some() {
                    Duration::from_millis(4)
                } else {
                    Duration::from_millis(25)
                };

                if let Ok(cmd) = self.cmd_rx.recv_timeout(sleep_for)
                    && !self.handle_command(cmd)
                {
                    return;
                }
            }
        }
    }

    /// Handles a single control command. Returns `false` when `Shutdown` is received.
    fn handle_command(&mut self, cmd: DecoderCommand) -> bool {
        match cmd {
            DecoderCommand::Shutdown => return false,
            DecoderCommand::Load {
                generation,
                request,
                start_position_ms,
                autoplay,
            } => {
                if generation < self.load_generation.load(Ordering::SeqCst) {
                    return true;
                }
                let now = Instant::now();
                let rapid_burst = self
                    .last_load_time
                    .is_some_and(|prev| now.duration_since(prev) < Duration::from_millis(250));
                self.last_load_time = Some(now);

                let ready_at = if rapid_burst {
                    now + self.config.switch_debounce
                } else {
                    now
                };

                // Release active file handle and discard stale buffered samples immediately.
                self.active = None;
                self.preloaded_next = None;
                self.clear_local_and_ring_buffers();

                self.pending_load = Some(PendingLoad {
                    generation,
                    request,
                    start_position_ms,
                    autoplay,
                    ready_at,
                });
            }
            DecoderCommand::SetNext(next) => {
                let changed = self.next_candidate.as_ref().map(|n| &n.track_id)
                    != next.as_ref().map(|n| &n.track_id);
                if changed {
                    self.preloaded_next = None;
                    if let Ok(mut g) = self.meta.lock() {
                        g.preloaded_track_id = None;
                    }
                }
                self.next_candidate = next;
            }
            DecoderCommand::Pause => {
                self.atomics.set_paused(true);
                if let Ok(mut g) = self.meta.lock()
                    && g.state == PlaybackState::Playing
                {
                    g.state = PlaybackState::Paused;
                }
            }
            DecoderCommand::Resume => {
                if self.active.is_some() {
                    self.atomics.set_paused(false);
                    if let Ok(mut g) = self.meta.lock() {
                        g.state = PlaybackState::Playing;
                    }
                }
            }
            DecoderCommand::Stop => {
                self.active = None;
                self.preloaded_next = None;
                self.pending_load = None;
                self.clear_local_and_ring_buffers();
                self.atomics.set_paused(true);
                self.atomics.reset_played_frames(0);
                if let Ok(mut g) = self.meta.lock() {
                    g.state = PlaybackState::Stopped;
                    g.current_track = None;
                    g.preloaded_track_id = None;
                    g.duration_ms = 0;
                    g.base_position_ms = 0;
                }
            }
            DecoderCommand::Seek(pos_ms) => {
                if let Some(track) = &mut self.active
                    && let Ok(actual_ms) = track.stream.seek_ms(pos_ms)
                {
                    track.decoded_frames_for_track =
                        actual_ms.saturating_mul(u64::from(self.sample_rate)) / 1000;
                    self.clear_local_and_ring_buffers();
                    self.atomics.reset_played_frames(0);
                    if let Ok(mut g) = self.meta.lock() {
                        g.base_position_ms = actual_ms;
                    }
                }
            }
            DecoderCommand::SetReplayGain(new_cfg) => {
                self.rg_processor.set_config(new_cfg);
                if let Ok(mut g) = self.meta.lock() {
                    g.replay_gain = new_cfg;
                }
            }
            DecoderCommand::SuspendForTagEdit(reply_tx) => {
                let saved = self.active.take().map(|track| {
                    let played_ms = if self.sample_rate > 0 {
                        self.atomics.played_frames().saturating_mul(1000)
                            / u64::from(self.sample_rate)
                    } else {
                        0
                    };
                    let (base_ms, was_playing) = self.meta.lock().ok().map_or((0, false), |g| {
                        (g.base_position_ms, g.state == PlaybackState::Playing)
                    });
                    SavedPlaybackPoint {
                        track: track.request,
                        position_ms: base_ms.saturating_add(played_ms),
                        was_playing,
                    }
                });

                // Dropping `active` and `preloaded_next` releases all open OS file handles.
                self.preloaded_next = None;
                self.pending_load = None;
                self.clear_local_and_ring_buffers();
                self.atomics.set_paused(true);
                if let Ok(mut g) = self.meta.lock() {
                    g.state = PlaybackState::Paused;
                    g.preloaded_track_id = None;
                }
                let _ = reply_tx.send(saved);
            }
        }
        true
    }

    fn process_pending_load(&mut self) {
        let Some(pending) = &self.pending_load else {
            return;
        };

        let latest_gen = self.load_generation.load(Ordering::SeqCst);
        if pending.generation < latest_gen {
            self.pending_load = None;
            return;
        }
        if Instant::now() < pending.ready_at {
            return;
        }
        let Some(pending) = self.pending_load.take() else {
            return;
        };

        match DecodedStream::open(&pending.request.path, self.sample_rate) {
            Ok(mut stream) => {
                // Abort stale load immediately if user switched tracks while file was opening.
                if pending.generation < self.load_generation.load(Ordering::SeqCst) {
                    return;
                }

                let mut actual_start_ms = 0;
                if pending.start_position_ms > 0
                    && let Ok(seeked_ms) = stream.seek_ms(pending.start_position_ms)
                {
                    actual_start_ms = seeked_ms;
                }

                let duration_ms = stream.duration_ms();
                self.rg_processor.set_track_info(pending.request.replay_gain);
                self.clear_local_and_ring_buffers();

                let initial_frames =
                    actual_start_ms.saturating_mul(u64::from(self.sample_rate)) / 1000;
                self.active = Some(ActiveTrack {
                    request: pending.request.clone(),
                    stream,
                    decoded_frames_for_track: initial_frames,
                });

                self.atomics.reset_played_frames(0);
                self.atomics.set_paused(!pending.autoplay);

                if let Ok(mut g) = self.meta.lock() {
                    g.state = if pending.autoplay {
                        PlaybackState::Playing
                    } else {
                        PlaybackState::Paused
                    };
                    g.current_track = Some(pending.request);
                    g.duration_ms = duration_ms;
                    g.base_position_ms = actual_start_ms;
                }
            }
            Err(_) => {
                self.atomics.set_paused(true);
                if let Ok(mut g) = self.meta.lock() {
                    g.state = PlaybackState::Stopped;
                }
            }
        }
    }

    fn flush_scratch(&mut self) -> bool {
        if self.scratch_offset >= self.pcm_scratch.len() {
            return false;
        }
        let pushed = self.push_scratch_from(self.scratch_offset);
        self.scratch_offset += pushed;
        if self.scratch_offset >= self.pcm_scratch.len() {
            self.pcm_scratch.clear();
            self.scratch_offset = 0;
        }
        pushed > 0
    }

    fn decode_step(&mut self) -> bool {
        let Some(track) = &mut self.active else {
            return false;
        };

        // Check whether deferred gapless preload should arm now.
        if self.preloaded_next.is_none()
            && let Some(candidate) = &self.next_candidate
            && should_arm_gapless_preload(
                track.decoded_frames_for_track,
                self.sample_rate,
                track.stream.duration_ms(),
                self.config.gapless_preload_remaining_ms,
            )
            && let Ok(next_stream) = DecodedStream::open(&candidate.path, self.sample_rate)
        {
            if let Ok(mut g) = self.meta.lock() {
                g.preloaded_track_id = Some(candidate.track_id.clone());
            }
            self.preloaded_next = Some(PreloadedTrack {
                request: candidate.clone(),
                stream: next_stream,
            });
        }

        self.pcm_scratch.clear();
        self.scratch_offset = 0;

        match track.stream.decode_next_chunk(&mut self.pcm_scratch) {
            Ok(more_packets) => {
                let mut did_work = false;
                if !self.pcm_scratch.is_empty() {
                    self.rg_processor.process_in_place(&mut self.pcm_scratch);
                    track.decoded_frames_for_track += (self.pcm_scratch.len() / 2) as u64;
                    let pushed = self.prod.push_slice(&self.pcm_scratch);
                    self.written_total_samples =
                        self.written_total_samples.saturating_add(pushed as u64);
                    self.scratch_offset = pushed;
                    if self.scratch_offset >= self.pcm_scratch.len() {
                        self.pcm_scratch.clear();
                        self.scratch_offset = 0;
                    }
                    did_work = true;
                }

                if !more_packets {
                    if let Some(next_ready) = self.preloaded_next.take() {
                        // Seamless gapless swap into preloaded next track.
                        let next_dur = next_ready.stream.duration_ms();
                        self.rg_processor.set_track_info(next_ready.request.replay_gain);
                        self.active = Some(ActiveTrack {
                            request: next_ready.request.clone(),
                            stream: next_ready.stream,
                            decoded_frames_for_track: 0,
                        });
                        self.next_candidate = None;
                        self.atomics.reset_played_frames(0);
                        if let Ok(mut g) = self.meta.lock() {
                            g.current_track = Some(next_ready.request);
                            g.preloaded_track_id = None;
                            g.duration_ms = next_dur;
                            g.base_position_ms = 0;
                            g.gapless_transitions += 1;
                        }
                        did_work = true;
                    } else {
                        self.active = None;
                        if let Ok(mut g) = self.meta.lock() {
                            g.state = PlaybackState::Stopped;
                        }
                    }
                }
                did_work
            }
            Err(_) => {
                self.active = None;
                self.atomics.set_paused(true);
                if let Ok(mut g) = self.meta.lock() {
                    g.state = PlaybackState::Stopped;
                }
                false
            }
        }
    }

    fn push_scratch_from(&mut self, offset: usize) -> usize {
        let pushed = self.prod.push_slice(&self.pcm_scratch[offset..]);
        self.written_total_samples = self.written_total_samples.saturating_add(pushed as u64);
        pushed
    }

    fn clear_local_and_ring_buffers(&mut self) {
        self.pcm_scratch.clear();
        self.scratch_offset = 0;
        self.atomics.set_discard_until(self.written_total_samples);
    }
}

/// Decides whether deferred gapless preloading should arm based on decoded progress.
/// Never triggers at the start of a normal-length track so rapid track skipping stays lightweight.
#[must_use]
pub fn should_arm_gapless_preload(
    decoded_frames: u64,
    sample_rate: u32,
    duration_ms: u64,
    threshold_remaining_ms: u64,
) -> bool {
    if sample_rate == 0 || duration_ms == 0 {
        return false;
    }
    let decoded_ms = decoded_frames.saturating_mul(1000) / u64::from(sample_rate);
    let remaining_ms = duration_ms.saturating_sub(decoded_ms);
    remaining_ms <= threshold_remaining_ms
}
