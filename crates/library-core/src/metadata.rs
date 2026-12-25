use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use core_types::{
    AppError, AppResult, AudioFormat, ReplayGainInfo, SourceId, TrackId, TrackRecord,
};
use lofty::config::ParseOptions;
use lofty::file::{AudioFile, FileType, TaggedFileExt};
use lofty::picture::PictureType;
use lofty::probe::Probe;
use lofty::tag::{Accessor, ItemKey, Tag};

/// Audio file extensions indexed by `LocalLibraryProvider`.
pub const SUPPORTED_AUDIO_EXTENSIONS: &[&str] = &[
    "flac", "mp3", "opus", "m4a", "aac", "wav", "ogg", "oga",
];

const SIDECAR_COVER_NAMES: &[&str] = &[
    "cover.jpg",
    "cover.jpeg",
    "cover.png",
    "cover.webp",
    "folder.jpg",
    "folder.jpeg",
    "folder.png",
    "front.jpg",
    "front.png",
];

/// Parsed metadata and filesystem fingerprint for a single audio file.
#[derive(Debug, Clone)]
pub struct ParsedTrackFile {
    pub record: TrackRecord,
    pub file_path: String,
    pub folder_path: String,
    pub file_size: u64,
    pub modified_ms: i64,
    pub cover_bytes: Option<Vec<u8>>,
}

/// Checks whether a filesystem path has a supported audio extension.
#[must_use]
pub fn is_supported_audio_path(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            let lower = ext.to_ascii_lowercase();
            SUPPORTED_AUDIO_EXTENSIONS.contains(&lower.as_str())
        })
}

/// Computes a stable, deterministic `TrackId` decoupled from raw OS paths in IPC.
#[must_use]
pub fn compute_stable_track_id(source_id: &SourceId, normalized_path: &str) -> TrackId {
    let mut hasher = blake3::Hasher::new();
    hasher.update(source_id.as_str().as_bytes());
    hasher.update(b"::");
    hasher.update(normalized_path.to_ascii_lowercase().as_bytes());
    let hex = hasher.finalize().to_hex();
    TrackId::new(format!("trk_{}", &hex.as_str()[..24]))
}

/// Normalizes a filesystem path into a canonical forward-slash string for consistent indexing.
#[must_use]
pub fn normalize_path_string(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let stripped = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
    stripped.replace('\\', "/")
}

/// Reads metadata, audio properties, ReplayGain tags, and cover artwork bytes from `path`.
pub fn parse_audio_file(source_id: &SourceId, path: &Path) -> AppResult<ParsedTrackFile> {
    let meta = fs::metadata(path).map_err(|err| AppError::Library {
        message: format!("Failed to stat audio file '{}': {err}", path.display()),
    })?;

    let file_size = meta.len();
    let modified_ms = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));

    let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let file_path = normalize_path_string(&canonical);
    let folder_path = canonical
        .parent()
        .map(normalize_path_string)
        .unwrap_or_default();

    let tagged_file = Probe::open(&canonical)
        .map_err(|err| AppError::Library {
            message: format!("Failed to open '{}': {err}", canonical.display()),
        })?
        .options(ParseOptions::new())
        .read()
        .map_err(|err| AppError::Library {
            message: format!("Failed to parse audio metadata '{}': {err}", canonical.display()),
        })?;

    let props = tagged_file.properties();
    let tag = tagged_file
        .primary_tag()
        .or_else(|| tagged_file.first_tag());

    let fallback_title = canonical
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Untitled")
        .to_owned();

    let title = tag
        .and_then(|t| t.title().map(|s| s.trim().to_owned()))
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_title);

    let artist = tag
        .and_then(|t| t.artist().map(|s| s.trim().to_owned()))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Unknown Artist".to_owned());

    let album_artist = tag
        .and_then(|t| t.get_string(ItemKey::AlbumArtist).map(|s| s.trim().to_owned()))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| artist.clone());

    let album = tag
        .and_then(|t| t.album().map(|s| s.trim().to_owned()))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Unknown Album".to_owned());

    let genre = tag
        .and_then(|t| t.genre().map(|s| s.trim().to_owned()))
        .filter(|s| !s.is_empty());

    let year = tag.and_then(extract_year);
    let track_number = tag.and_then(Accessor::track);
    let disc_number = tag.and_then(Accessor::disk);

    let replay_gain = tag.map(extract_replay_gain).unwrap_or_default();
    let cover_bytes = tag
        .and_then(extract_embedded_cover)
        .or_else(|| load_sidecar_cover(&canonical));

    let format = detect_audio_format(tagged_file.file_type(), &canonical);
    let duration_ms = u64::try_from(props.duration().as_millis()).unwrap_or(u64::MAX);

    let record = TrackRecord {
        id: compute_stable_track_id(source_id, &file_path),
        source_id: source_id.clone(),
        title,
        artist,
        album_artist,
        album,
        genre,
        year,
        track_number,
        disc_number,
        duration_ms,
        sample_rate: props.sample_rate(),
        bit_depth: props.bit_depth().map(u32::from),
        channels: props.channels().map(u32::from),
        bitrate_kbps: props.audio_bitrate(),
        format,
        cover_hash: None,
        replay_gain,
    };

    Ok(ParsedTrackFile {
        record,
        file_path,
        folder_path,
        file_size,
        modified_ms,
        cover_bytes,
    })
}

fn extract_year(tag: &Tag) -> Option<u32> {
    if let Some(date) = tag.date() {
        return Some(u32::from(date.year));
    }
    let raw = tag
        .get_string(ItemKey::Year)
        .or_else(|| tag.get_string(ItemKey::RecordingDate))?;
    raw.trim().get(0..4)?.parse::<u32>().ok()
}

fn extract_embedded_cover(tag: &Tag) -> Option<Vec<u8>> {
    let pictures = tag.pictures();
    let front = pictures
        .iter()
        .find(|p| p.pic_type() == PictureType::CoverFront)
        .or_else(|| pictures.first())?;
    let bytes = front.data();
    (!bytes.is_empty()).then(|| bytes.to_vec())
}

fn load_sidecar_cover(audio_path: &Path) -> Option<Vec<u8>> {
    let dir = audio_path.parent()?;
    for name in SIDECAR_COVER_NAMES {
        let candidate = dir.join(name);
        if candidate.is_file()
            && let Ok(bytes) = fs::read(&candidate)
            && !bytes.is_empty()
        {
            return Some(bytes);
        }
    }
    None
}

fn detect_audio_format(file_type: FileType, path: &Path) -> AudioFormat {
    match file_type {
        FileType::Flac => AudioFormat::Flac,
        FileType::Mpeg => AudioFormat::Mp3,
        FileType::Opus => AudioFormat::Opus,
        FileType::Vorbis => AudioFormat::Vorbis,
        FileType::Wav => AudioFormat::Wav,
        FileType::Mp4 => AudioFormat::Aac,
        FileType::Aac => AudioFormat::Aac,
        _ => match path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("flac") => AudioFormat::Flac,
            Some("mp3") => AudioFormat::Mp3,
            Some("opus") => AudioFormat::Opus,
            Some("ogg" | "oga") => AudioFormat::Vorbis,
            Some("wav") => AudioFormat::Wav,
            Some("m4a" | "aac") => AudioFormat::Aac,
            _ => AudioFormat::Unknown,
        },
    }
}

/// Parses ReplayGain and Opus EBU R128 tags across ID3v2 TXXX, Vorbis Comments, APE, and MP4 freeform atoms.
#[must_use]
pub fn extract_replay_gain(tag: &Tag) -> ReplayGainInfo {
    let mut info = ReplayGainInfo::default();
    let mut r128_track_db: Option<f32> = None;
    let mut r128_album_db: Option<f32> = None;

    for item in tag.items() {
        let Some(value) = item.value().text() else {
            continue;
        };
        match item.key() {
            ItemKey::ReplayGainTrackGain => info.track_gain_db = parse_replay_gain_db(value),
            ItemKey::ReplayGainTrackPeak => info.track_peak = parse_replay_gain_peak(value),
            ItemKey::ReplayGainAlbumGain => info.album_gain_db = parse_replay_gain_db(value),
            ItemKey::ReplayGainAlbumPeak => info.album_peak = parse_replay_gain_peak(value),
            ItemKey::R128TrackGain => r128_track_db = parse_r128_gain_db(value),
            ItemKey::R128AlbumGain => r128_album_db = parse_r128_gain_db(value),
            _ => {}
        }
    }

    // Opus R128 reference is -23 LUFS vs ReplayGain 2.0 -18 LUFS (+5.0 dB offset).
    if info.track_gain_db.is_none() {
        info.track_gain_db = r128_track_db.map(|db| db + 5.0);
    }
    if info.album_gain_db.is_none() {
        info.album_gain_db = r128_album_db.map(|db| db + 5.0);
    }

    info
}

/// Parses an Opus EBU R128 Q7.8 fixed-point integer string (e.g. `"-512"` => `-2.0 dB`).
#[must_use]
pub fn parse_r128_gain_db(raw: &str) -> Option<f32> {
    let q78 = raw.trim().parse::<i16>().ok()?;
    Some(f32::from(q78) / 256.0)
}

/// Parses strings such as `"-6.42 dB"`, `"+1.5 dB"`, or `"-6.42"` into finite dB values.
#[must_use]
pub fn parse_replay_gain_db(raw: &str) -> Option<f32> {
    let cleaned = raw
        .trim()
        .trim_end_matches(|c: char| c.is_ascii_alphabetic() || c.is_ascii_whitespace());
    let val = cleaned.parse::<f32>().ok()?;
    val.is_finite().then_some(val)
}

/// Parses positive ReplayGain peak values such as `"0.988123"`.
#[must_use]
pub fn parse_replay_gain_peak(raw: &str) -> Option<f32> {
    let val = raw.trim().parse::<f32>().ok()?;
    (val.is_finite() && val > 0.0).then_some(val)
}
