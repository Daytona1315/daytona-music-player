use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use core_types::{AppResult, LibraryRoot, ScanProgress};
use walkdir::WalkDir;

use crate::cover_cache::CoverCache;
use crate::db::{IndexedTrackRow, LibraryDb};
use crate::metadata::{is_supported_audio_path, normalize_path_string, parse_audio_file};

const BATCH_COMMIT_SIZE: usize = 250;

/// Incrementally scans a local library root directory:
/// - Skips unchanged files using `(file_size, modified_ms)` fingerprints.
/// - Parses new/modified files via `lofty`, caches deduplicated cover thumbnails via BLAKE3.
/// - Upserts in SQLite transactions and removes tracks whose files disappeared on disk.
pub fn scan_root<F>(
    db: &mut LibraryDb,
    cover_cache: &CoverCache,
    root: &LibraryRoot,
    mut on_progress: F,
) -> AppResult<ScanProgress>
where
    F: FnMut(&ScanProgress),
{
    let existing = db.file_fingerprints(&root.source_id)?;
    let mut seen_paths: HashSet<String> = HashSet::with_capacity(existing.len());
    let mut progress = ScanProgress::default();
    let mut pending_batch: Vec<IndexedTrackRow> = Vec::with_capacity(BATCH_COMMIT_SIZE);

    for entry in WalkDir::new(&root.path).follow_links(false) {
        let Ok(entry) = entry else {
            progress.failed_files += 1;
            continue;
        };
        if !entry.file_type().is_file() || !is_supported_audio_path(entry.path()) {
            continue;
        }

        progress.scanned_files += 1;

        let canonical = fs::canonicalize(entry.path()).unwrap_or_else(|_| entry.path().to_path_buf());
        let normalized_path = normalize_path_string(&canonical);
        seen_paths.insert(normalized_path.clone());

        if let Some((prev_size, prev_mod)) = existing.get(&normalized_path)
            && let Some((cur_size, cur_mod)) = quick_fingerprint(&canonical)
            && *prev_size == cur_size
            && *prev_mod == cur_mod
        {
            progress.skipped_unchanged += 1;
            continue;
        }

        match parse_audio_file(&root.source_id, &canonical) {
            Ok(mut parsed) => {
                if let Some(cover_bytes) = parsed.cover_bytes.as_deref()
                    && let Ok(hash) = cover_cache.store_image_bytes(cover_bytes)
                {
                    parsed.record.cover_hash = Some(hash);
                }

                pending_batch.push(IndexedTrackRow {
                    record: parsed.record,
                    file_path: parsed.file_path,
                    folder_path: parsed.folder_path,
                    file_size: parsed.file_size,
                    modified_ms: parsed.modified_ms,
                });

                if pending_batch.len() >= BATCH_COMMIT_SIZE {
                    let count = db.upsert_tracks_batch(&pending_batch)?;
                    progress.added_or_updated += u32::try_from(count).unwrap_or(0);
                    pending_batch.clear();
                    on_progress(&progress);
                }
            }
            Err(_) => {
                progress.failed_files += 1;
            }
        }
    }

    if !pending_batch.is_empty() {
        let count = db.upsert_tracks_batch(&pending_batch)?;
        progress.added_or_updated += u32::try_from(count).unwrap_or(0);
        pending_batch.clear();
    }

    // Prune tracks that are no longer present under this root.
    let missing_paths: Vec<String> = existing
        .keys()
        .filter(|path| !seen_paths.contains(*path))
        .cloned()
        .collect();

    if !missing_paths.is_empty() {
        let removed = db.remove_tracks_by_paths(&missing_paths)?;
        progress.removed_missing = u32::try_from(removed).unwrap_or(0);
    }

    progress.finished = true;
    on_progress(&progress);
    Ok(progress)
}

/// Upserts or removes a single file path (used by the live file watcher).
pub fn sync_single_file(
    db: &mut LibraryDb,
    cover_cache: &CoverCache,
    root: &LibraryRoot,
    path: &Path,
) -> AppResult<bool> {
    if !is_supported_audio_path(path) {
        return Ok(false);
    }

    if !path.exists() {
        let normalized = normalize_path_string(path);
        let removed = db.remove_tracks_by_paths(&[normalized])?;
        return Ok(removed > 0);
    }

    let mut parsed = parse_audio_file(&root.source_id, path)?;
    if let Some(cover_bytes) = parsed.cover_bytes.as_deref()
        && let Ok(hash) = cover_cache.store_image_bytes(cover_bytes)
    {
        parsed.record.cover_hash = Some(hash);
    }

    let row = IndexedTrackRow {
        record: parsed.record,
        file_path: parsed.file_path,
        folder_path: parsed.folder_path,
        file_size: parsed.file_size,
        modified_ms: parsed.modified_ms,
    };
    db.upsert_tracks_batch(&[row])?;
    Ok(true)
}

fn quick_fingerprint(path: &Path) -> Option<(u64, i64)> {
    let meta = fs::metadata(path).ok()?;
    let modified_ms = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
    Some((meta.len(), modified_ms))
}
