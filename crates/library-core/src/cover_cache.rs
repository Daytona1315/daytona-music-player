use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use core_types::{AppError, AppResult};
use image::ImageFormat;

/// Available cached thumbnail sizes served via the `cover://` protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoverSize {
    /// 256×256 thumbnail for artist/album grids and compact player bar.
    Thumb256,
    /// 800×800 high-res cover for the full-screen Now Playing view.
    Full800,
}

impl CoverSize {
    const fn max_dimension(self) -> u32 {
        match self {
            Self::Thumb256 => 256,
            Self::Full800 => 800,
        }
    }

    const fn suffix(self) -> &'static str {
        match self {
            Self::Thumb256 => "256",
            Self::Full800 => "800",
        }
    }
}

/// Content-addressed disk cache for cover art thumbnails (never stored in SQLite).
#[derive(Debug, Clone)]
pub struct CoverCache {
    covers_dir: PathBuf,
}

impl CoverCache {
    /// Creates or opens the cover cache directory at `<cache_root>/covers`.
    pub fn new(cache_root: impl AsRef<Path>) -> AppResult<Self> {
        let covers_dir = cache_root.as_ref().join("covers");
        fs::create_dir_all(&covers_dir).map_err(|err| AppError::Library {
            message: format!("Failed to initialize cover cache directory: {err}"),
        })?;
        Ok(Self { covers_dir })
    }

    /// Returns the base directory where thumbnails are stored.
    #[must_use]
    pub fn covers_dir(&self) -> &Path {
        &self.covers_dir
    }

    /// Hashes `raw_bytes` via BLAKE3, deduplicates against existing files, and
    /// generates resized JPEG thumbnails (`256px` and `800px`) atomically.
    pub fn store_image_bytes(&self, raw_bytes: &[u8]) -> AppResult<String> {
        if raw_bytes.is_empty() {
            return Err(AppError::Library {
                message: "Cannot cache empty cover image".to_owned(),
            });
        }

        let full_hex = blake3::hash(raw_bytes).to_hex();
        let hash = full_hex.as_str()[..32].to_owned();

        let thumb_path = self.file_path(&hash, CoverSize::Thumb256);
        let full_path = self.file_path(&hash, CoverSize::Full800);

        if thumb_path.exists() && full_path.exists() {
            return Ok(hash);
        }

        let decoded = image::load_from_memory(raw_bytes).map_err(|err| AppError::Library {
            message: format!("Failed to decode cover artwork: {err}"),
        })?;

        write_resized_jpeg(&decoded, CoverSize::Thumb256.max_dimension(), &thumb_path)?;
        write_resized_jpeg(&decoded, CoverSize::Full800.max_dimension(), &full_path)?;

        Ok(hash)
    }

    /// Safely resolves a validated hex cover hash to its cached file path.
    /// Rejects non-hex inputs to prevent path traversal when exposed via `cover://`.
    #[must_use]
    pub fn resolve_path(&self, hash: &str, size: CoverSize) -> Option<PathBuf> {
        if hash.len() != 32 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let path = self.file_path(hash, size);
        path.exists().then_some(path)
    }

    fn file_path(&self, hash: &str, size: CoverSize) -> PathBuf {
        self.covers_dir
            .join(format!("{hash}_{}.jpg", size.suffix()))
    }
}

fn write_resized_jpeg(
    img: &image::DynamicImage,
    max_dim: u32,
    destination: &Path,
) -> AppResult<()> {
    let resized = if img.width() > max_dim || img.height() > max_dim {
        img.thumbnail(max_dim, max_dim)
    } else {
        img.clone()
    };

    let rgb = resized.to_rgb8();
    let mut buffer = Cursor::new(Vec::new());
    rgb.write_to(&mut buffer, ImageFormat::Jpeg)
        .map_err(|err| AppError::Library {
            message: format!("Failed to encode cover thumbnail JPEG: {err}"),
        })?;

    let temp_path = destination.with_extension("jpg.tmp");
    fs::write(&temp_path, buffer.into_inner()).map_err(|err| AppError::Library {
        message: format!("Failed to write temp cover thumbnail: {err}"),
    })?;

    if destination.exists() {
        let _ = fs::remove_file(destination);
    }

    fs::rename(&temp_path, destination).map_err(|err| AppError::Library {
        message: format!("Failed to finalize cover thumbnail: {err}"),
    })?;

    Ok(())
}
