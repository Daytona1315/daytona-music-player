use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use core_types::{AppError, AppResult};
use crossbeam_channel::{Receiver, Sender, unbounded};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

use crate::metadata::is_supported_audio_path;

/// Debounced batch of filesystem audio changes detected under watched roots.
#[derive(Debug, Clone, Default)]
pub struct WatchBatch {
    pub changed: Vec<PathBuf>,
    pub removed: Vec<PathBuf>,
}

/// Cross-platform recursive file watcher with debounced event coalescing.
pub struct LibraryWatcher {
    watcher: RecommendedWatcher,
    batch_rx: Receiver<WatchBatch>,
}

impl LibraryWatcher {
    /// Creates a new file watcher coalescing bursts over `debounce_window`.
    pub fn new(debounce_window: Duration) -> AppResult<Self> {
        let (raw_tx, raw_rx) = unbounded::<Event>();
        let (batch_tx, batch_rx) = unbounded::<WatchBatch>();

        let watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
            if let Ok(event) = res {
                let _ = raw_tx.send(event);
            }
        })
        .map_err(|err| AppError::Library {
            message: format!("Failed to initialize filesystem watcher: {err}"),
        })?;

        thread::Builder::new()
            .name("daytona-library-watcher".to_owned())
            .spawn(move || run_debounce_loop(raw_rx, batch_tx, debounce_window))
            .map_err(|err| AppError::Library {
                message: format!("Failed to spawn watcher debounce thread: {err}"),
            })?;

        Ok(Self { watcher, batch_rx })
    }

    /// Starts recursively watching a local library root directory.
    pub fn watch_root(&mut self, root: &Path) -> AppResult<()> {
        self.watcher
            .watch(root, RecursiveMode::Recursive)
            .map_err(|err| AppError::Library {
                message: format!("Failed to watch directory '{}': {err}", root.display()),
            })
    }

    /// Stops watching a local library root directory.
    pub fn unwatch_root(&mut self, root: &Path) -> AppResult<()> {
        self.watcher.unwatch(root).map_err(|err| AppError::Library {
            message: format!("Failed to unwatch directory '{}': {err}", root.display()),
        })
    }

    /// Receiver yielding debounced batches of added/modified/removed audio paths.
    #[must_use]
    pub fn events(&self) -> &Receiver<WatchBatch> {
        &self.batch_rx
    }
}

fn run_debounce_loop(
    raw_rx: Receiver<Event>,
    batch_tx: Sender<WatchBatch>,
    debounce_window: Duration,
) {
    let mut changed: HashSet<PathBuf> = HashSet::new();
    let mut removed: HashSet<PathBuf> = HashSet::new();
    let mut deadline: Option<Instant> = None;

    loop {
        let maybe_event = match deadline {
            Some(ts) => {
                let remaining = ts.saturating_duration_since(Instant::now());
                match raw_rx.recv_timeout(remaining) {
                    Ok(ev) => Some(ev),
                    Err(crossbeam_channel::RecvTimeoutError::Timeout) => {
                        if !changed.is_empty() || !removed.is_empty() {
                            let batch = WatchBatch {
                                changed: changed.drain().collect(),
                                removed: removed.drain().collect(),
                            };
                            if batch_tx.send(batch).is_err() {
                                break;
                            }
                        }
                        deadline = None;
                        continue;
                    }
                    Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
                }
            }
            None => match raw_rx.recv() {
                Ok(ev) => Some(ev),
                Err(_) => break,
            },
        };

        if let Some(event) = maybe_event {
            let mut touched = false;
            for path in event.paths {
                if !is_supported_audio_path(&path) {
                    continue;
                }
                match event.kind {
                    EventKind::Remove(_) => {
                        changed.remove(&path);
                        removed.insert(path);
                        touched = true;
                    }
                    EventKind::Create(_) | EventKind::Modify(_) => {
                        if path.exists() {
                            removed.remove(&path);
                            changed.insert(path);
                        } else {
                            changed.remove(&path);
                            removed.insert(path);
                        }
                        touched = true;
                    }
                    _ => {}
                }
            }
            if touched {
                deadline = Some(Instant::now() + debounce_window);
            }
        }
    }
}
