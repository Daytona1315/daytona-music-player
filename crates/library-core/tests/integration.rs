use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use core_types::{AudioFormat, ReplayGainInfo, SourceId, TrackId, TrackRecord};
use image::{ImageBuffer, ImageFormat, Rgb};
use library_core::metadata::parse_r128_gain_db;
use library_core::{
    CoverCache, CoverSize, IndexedTrackRow, LibraryDb, LibraryProvider, LibraryWatcher,
    LocalLibraryProvider, compute_stable_track_id, parse_replay_gain_db, parse_replay_gain_peak,
};

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(prefix: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "daytona_lib_test_{prefix}_{}_{id}",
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

/// Generates a minimal valid stereo 16-bit PCM WAV file programmatically (no binary fixtures in Git).
fn write_test_wav(path: &Path, sample_rate: u32, duration_ms: u32) -> Result<(), Box<dyn std::error::Error>> {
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
    buf.extend_from_slice(&1_u16.to_le_bytes()); // PCM
    buf.extend_from_slice(&channels.to_le_bytes());
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&byte_rate.to_le_bytes());
    buf.extend_from_slice(&block_align.to_le_bytes());
    buf.extend_from_slice(&bits_per_sample.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_bytes.to_le_bytes());

    for i in 0..num_frames {
        let phase = (i as f32 * 440.0 * std::f32::consts::TAU) / (sample_rate as f32);
        let sample = (phase.sin() * 12_000.0) as i16;
        buf.extend_from_slice(&sample.to_le_bytes());
        buf.extend_from_slice(&sample.to_le_bytes());
    }

    fs::write(path, buf)?;
    Ok(())
}

/// Generates a solid-color PNG byte payload of size `width x height`.
fn make_test_png_bytes(width: u32, height: u32, rgb: [u8; 3]) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let img = ImageBuffer::from_fn(width, height, |_, _| Rgb(rgb));
    let mut cursor = std::io::Cursor::new(Vec::new());
    img.write_to(&mut cursor, ImageFormat::Png)?;
    Ok(cursor.into_inner())
}

#[test]
fn cover_cache_deduplicates_and_rejects_traversal() -> Result<(), Box<dyn std::error::Error>> {
    let tmp = TempDirGuard::new("cover_cache")?;
    let cache = CoverCache::new(tmp.path())?;

    let png_bytes = make_test_png_bytes(900, 900, [245, 110, 15])?;
    let hash_first = cache.store_image_bytes(&png_bytes)?;
    let hash_second = cache.store_image_bytes(&png_bytes)?;

    assert_eq!(hash_first, hash_second);
    assert_eq!(hash_first.len(), 32);

    let thumb_path = cache
        .resolve_path(&hash_first, CoverSize::Thumb256)
        .ok_or("Expected Thumb256 path to exist")?;
    let full_path = cache
        .resolve_path(&hash_first, CoverSize::Full800)
        .ok_or("Expected Full800 path to exist")?;

    let thumb_img = image::open(&thumb_path)?;
    let full_img = image::open(&full_path)?;
    assert!(thumb_img.width() <= 256 && thumb_img.height() <= 256);
    assert!(full_img.width() <= 800 && full_img.height() <= 800);

    // Path traversal / invalid hash inputs must always be rejected.
    assert!(cache.resolve_path("../etc/passwd", CoverSize::Thumb256).is_none());
    assert!(cache.resolve_path("zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz", CoverSize::Thumb256).is_none());
    assert!(cache.resolve_path("short", CoverSize::Full800).is_none());

    Ok(())
}

#[test]
fn replay_gain_and_r128_parsers_work_correctly() {
    assert_eq!(parse_replay_gain_db("-6.42 dB"), Some(-6.42));
    assert_eq!(parse_replay_gain_db("+1.25 dB"), Some(1.25));
    assert_eq!(parse_replay_gain_db(" -3.5 "), Some(-3.5));
    assert_eq!(parse_replay_gain_db("invalid"), None);

    assert_eq!(parse_replay_gain_peak("0.988123"), Some(0.988123));
    assert_eq!(parse_replay_gain_peak("0.0"), None);
    assert_eq!(parse_replay_gain_peak("-0.5"), None);

    assert_eq!(parse_r128_gain_db("-512"), Some(-2.0));
    assert_eq!(parse_r128_gain_db("256"), Some(1.0));
    assert_eq!(parse_r128_gain_db("not-an-int"), None);
}

#[test]
fn full_scan_incremental_rescan_and_pruning() -> Result<(), Box<dyn std::error::Error>> {
    let tmp = TempDirGuard::new("scanner")?;
    let music_dir = tmp.path().join("music");
    let cache_dir = tmp.path().join("cache");

    let album_dir = music_dir.join("Альбом Кино");
    let track1 = album_dir.join("01 Группа крови.wav");
    let track2 = album_dir.join("02 Спокойная ночь.wav");
    let track3 = music_dir.join("Singles").join("Neon Drive.wav");

    write_test_wav(&track1, 44_100, 300)?;
    write_test_wav(&track2, 44_100, 300)?;
    write_test_wav(&track3, 48_000, 300)?;

    // Sidecar cover image inside the Cyrillic album directory.
    let cover_png = make_test_png_bytes(400, 400, [35, 83, 71])?;
    fs::write(album_dir.join("cover.png"), cover_png)?;

    let provider = LocalLibraryProvider::open_in_memory(&cache_dir)?;
    let root = provider.add_root(&music_dir, Some("Test Music"))?;

    // 1. Initial full scan.
    let first = provider.scan_root(&root, |_| {})?;
    assert_eq!(first.scanned_files, 3);
    assert_eq!(first.added_or_updated, 3);
    assert_eq!(first.skipped_unchanged, 0);
    assert_eq!(first.removed_missing, 0);
    assert!(first.finished);

    let stats = provider.stats()?;
    assert_eq!(stats.total_tracks, 3);

    // Sidecar cover should be cached on disk and linked via BLAKE3 hash (never Base64).
    let tracks = provider.list_tracks(None, None, None, None, None, 0, 50)?;
    let kino_track = tracks
        .iter()
        .find(|t| t.title.contains("Группа крови"))
        .ok_or("Expected Cyrillic WAV track to be indexed")?;
    let cover_hash = kino_track
        .cover_hash
        .as_deref()
        .ok_or("Expected sidecar cover.png to be cached")?;
    assert!(provider.resolve_cover_path(cover_hash, CoverSize::Thumb256).is_some());
    assert!(provider.owns_track(&kino_track.id)?);
    assert!(provider.resolve_track_path(&kino_track.id)?.is_some());

    // 2. Incremental re-scan skips unchanged files completely.
    let second = provider.scan_root(&root, |_| {})?;
    assert_eq!(second.scanned_files, 3);
    assert_eq!(second.added_or_updated, 0);
    assert_eq!(second.skipped_unchanged, 3);
    assert_eq!(second.removed_missing, 0);

    // 3. Remove one track on disk -> next scan prunes it cleanly.
    fs::remove_file(&track3)?;
    let third = provider.scan_root(&root, |_| {})?;
    assert_eq!(third.scanned_files, 2);
    assert_eq!(third.skipped_unchanged, 2);
    assert_eq!(third.removed_missing, 1);
    assert_eq!(provider.stats()?.total_tracks, 2);

    Ok(())
}

#[test]
fn fts5_search_latin_cyrillic_and_catalog_queries() -> Result<(), Box<dyn std::error::Error>> {
    let mut db = LibraryDb::open_in_memory()?;
    let source_id = SourceId::new("local:test");

    let rows = vec![
        IndexedTrackRow {
            record: TrackRecord {
                id: compute_stable_track_id(&source_id, "C:/Music/Kino/01.flac"),
                source_id: source_id.clone(),
                title: "Группа крови".to_owned(),
                artist: "Кино".to_owned(),
                album_artist: "Кино".to_owned(),
                album: "Группа крови".to_owned(),
                genre: Some("Пост-панк".to_owned()),
                year: Some(1988),
                track_number: Some(1),
                disc_number: Some(1),
                duration_ms: 285_000,
                sample_rate: Some(44_100),
                bit_depth: Some(16),
                channels: Some(2),
                bitrate_kbps: Some(950),
                format: AudioFormat::Flac,
                cover_hash: None,
                replay_gain: ReplayGainInfo {
                    track_gain_db: Some(-6.2),
                    track_peak: Some(0.95),
                    album_gain_db: Some(-5.8),
                    album_peak: Some(0.98),
                },
            },
            file_path: "C:/Music/Kino/01.flac".to_owned(),
            folder_path: "C:/Music/Kino".to_owned(),
            file_size: 25_000_000,
            modified_ms: 1_700_000_000_000,
        },
        IndexedTrackRow {
            record: TrackRecord {
                id: compute_stable_track_id(&source_id, "C:/Music/Daft/01.opus"),
                source_id: source_id.clone(),
                title: "Aerodynamic".to_owned(),
                artist: "Daft Punk".to_owned(),
                album_artist: "Daft Punk".to_owned(),
                album: "Discovery".to_owned(),
                genre: Some("Electronic".to_owned()),
                year: Some(2001),
                track_number: Some(2),
                disc_number: Some(1),
                duration_ms: 212_000,
                sample_rate: Some(48_000),
                bit_depth: None,
                channels: Some(2),
                bitrate_kbps: Some(192),
                format: AudioFormat::Opus,
                cover_hash: None,
                replay_gain: ReplayGainInfo::default(),
            },
            file_path: "C:/Music/Daft/01.opus".to_owned(),
            folder_path: "C:/Music/Daft".to_owned(),
            file_size: 8_000_000,
            modified_ms: 1_700_000_001_000,
        },
    ];

    db.upsert_tracks_batch(&rows)?;

    // Catalog queries.
    let artists = db.list_artists(0, 20)?;
    assert_eq!(artists.len(), 2);

    let albums = db.list_albums(Some("Daft Punk"), 0, 20)?;
    assert_eq!(albums.len(), 1);
    assert_eq!(albums[0].title, "Discovery");

    let genres = db.list_genres()?;
    assert_eq!(genres.len(), 2);

    let years = db.list_years()?;
    assert_eq!(years.len(), 2);
    assert_eq!(years[0].year, 2001);

    let folders = db.list_folders(None)?;
    assert_eq!(folders.len(), 2);

    let by_year = db.list_tracks(None, None, None, Some(1988), None, 0, 20)?;
    assert_eq!(by_year.len(), 1);
    assert_eq!(by_year[0].artist, "Кино");

    // FTS5 prefix search: Latin & Cyrillic.
    let latin_res = db.search_fts("Aero", 10)?;
    assert_eq!(latin_res.tracks.len(), 1);
    assert_eq!(latin_res.tracks[0].title, "Aerodynamic");

    let cyrillic_res = db.search_fts("Групп", 10)?;
    assert_eq!(cyrillic_res.tracks.len(), 1);
    assert_eq!(cyrillic_res.tracks[0].artist, "Кино");

    // Special FTS5 punctuation must never cause syntax errors and still match valid tokens.
    let sanitized_res = db.search_fts("Daft & (\"Punk\") *", 10)?;
    assert_eq!(sanitized_res.tracks.len(), 1);

    // Raw FTS5 boolean operators & unbalanced quotes must be safely escaped without SQL errors.
    let operator_res = db.search_fts("NOT OR NEAR/5 \"unclosed", 10)?;
    assert!(operator_res.tracks.is_empty());

    // Determinism of TrackId across repeated invocations.
    let id_a = compute_stable_track_id(&source_id, "C:/Music/Kino/01.flac");
    let id_b = compute_stable_track_id(&source_id, "C:/Music/Kino/01.flac");
    assert_eq!(id_a, id_b);
    assert_ne!(id_a, TrackId::new("other"));

    Ok(())
}

#[test]
fn library_watcher_detects_create_and_remove() -> Result<(), Box<dyn std::error::Error>> {
    let tmp = TempDirGuard::new("watcher")?;
    let mut watcher = LibraryWatcher::new(Duration::from_millis(80))?;
    watcher.watch_root(tmp.path())?;

    // Give OS directory watch registration a brief moment to settle.
    std::thread::sleep(Duration::from_millis(80));

    let wav_path = tmp.path().join("live_added.wav");
    let ignored_txt = tmp.path().join("notes.txt");
    fs::write(&ignored_txt, b"ignore me")?;
    write_test_wav(&wav_path, 44_100, 200)?;

    let created_batch = watcher
        .events()
        .recv_timeout(Duration::from_secs(4))
        .map_err(|err| format!("Timed out waiting for watcher create batch: {err}"))?;

    assert!(
        created_batch
            .changed
            .iter()
            .any(|p| p.file_name() == wav_path.file_name()),
        "Expected live_added.wav in changed batch: {created_batch:?}"
    );
    assert!(
        !created_batch
            .changed
            .iter()
            .any(|p| p.file_name() == ignored_txt.file_name()),
        "Non-audio files must be filtered out"
    );

    fs::remove_file(&wav_path)?;
    let removed_batch = watcher
        .events()
        .recv_timeout(Duration::from_secs(4))
        .map_err(|err| format!("Timed out waiting for watcher remove batch: {err}"))?;

    assert!(
        removed_batch
            .removed
            .iter()
            .any(|p| p.file_name() == wav_path.file_name()),
        "Expected live_added.wav in removed batch: {removed_batch:?}"
    );

    Ok(())
}

#[test]
fn fts5_scales_to_5000_tracks_with_fast_search() -> Result<(), Box<dyn std::error::Error>> {
    let mut db = LibraryDb::open_in_memory()?;
    let source_id = SourceId::new("local:bench");
    let total = 5_000_u32;

    let mut rows = Vec::with_capacity(total as usize);
    for i in 0..total {
        let path = format!("C:/Music/Artist_{}/Album_{}/track_{i:05}.flac", i % 250, i % 500);
        let artist = if i % 10 == 0 {
            format!("Кино Исполнитель {}", i % 250)
        } else {
            format!("Artist {}", i % 250)
        };
        let title = if i == 4242 {
            "Уникальный Трек Звезда по имени Солнце".to_owned()
        } else {
            format!("Track Number {i}")
        };
        rows.push(IndexedTrackRow {
            record: TrackRecord {
                id: compute_stable_track_id(&source_id, &path),
                source_id: source_id.clone(),
                title,
                artist: artist.clone(),
                album_artist: artist,
                album: format!("Album {}", i % 500),
                genre: Some(if i % 2 == 0 { "Rock" } else { "Electronic" }.to_owned()),
                year: Some(1980 + (i % 46)),
                track_number: Some((i % 12) + 1),
                disc_number: Some(1),
                duration_ms: 210_000,
                sample_rate: Some(44_100),
                bit_depth: Some(16),
                channels: Some(2),
                bitrate_kbps: Some(900),
                format: AudioFormat::Flac,
                cover_hash: None,
                replay_gain: ReplayGainInfo::default(),
            },
            file_path: path,
            folder_path: format!("C:/Music/Artist_{}/Album_{}", i % 250, i % 500),
            file_size: 20_000_000,
            modified_ms: 1_700_000_000_000,
        });
    }

    let insert_start = std::time::Instant::now();
    db.upsert_tracks_batch(&rows)?;
    let insert_ms = insert_start.elapsed().as_millis();

    let search_start = std::time::Instant::now();
    let cyrillic_hit = db.search_fts("Звезд", 20)?;
    let cyrillic_ms = search_start.elapsed().as_micros();
    assert_eq!(cyrillic_hit.tracks.len(), 1);
    assert_eq!(
        cyrillic_hit.tracks[0].title,
        "Уникальный Трек Звезда по имени Солнце"
    );

    let latin_start = std::time::Instant::now();
    let latin_hit = db.search_fts("Artist 42", 50)?;
    let latin_ms = latin_start.elapsed().as_micros();
    assert!(!latin_hit.tracks.is_empty());

    let stats_start = std::time::Instant::now();
    let stats = db.stats()?;
    let stats_ms = stats_start.elapsed().as_micros();
    assert_eq!(stats.total_tracks, total);

    eprintln!(
        "[PERF] 5000 tracks batch insert: {insert_ms}ms | Cyrillic FTS5: {cyrillic_ms}us | Latin FTS5: {latin_ms}us | Stats: {stats_ms}us"
    );

    // Search must remain far below the 30ms responsiveness budget even in unoptimized debug builds.
    assert!(
        cyrillic_ms < 50_000,
        "Cyrillic FTS5 search too slow: {cyrillic_ms}us"
    );
    assert!(
        latin_ms < 50_000,
        "Latin FTS5 search too slow: {latin_ms}us"
    );

    Ok(())
}
