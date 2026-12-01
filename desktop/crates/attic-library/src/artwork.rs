//! Port of playback/ArtProvider.kt and ui/Art.kt: a song's cover, downscaled and kept on disk.
//!
//! A cover comes from the song's embedded picture, front cover first, or from an image file beside
//! the song. Both are decoded once per source version and size; the result is an RGBA8 buffer ready
//! for an egui texture. The cache is safe to share between threads.

use std::fs::{self, File};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use attic_core::RawTrack;
use image::{GenericImageView, ImageReader, Limits, RgbaImage, imageops};
use lofty::config::ParseOptions;
use lofty::file::TaggedFileExt;
use lofty::picture::{Picture, PictureType};
use lofty::probe::Probe;

/// What went wrong while finding, decoding or caching a cover.
#[derive(Debug, thiserror::Error)]
pub enum CoverError {
    #[error("cannot read {path}: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("cannot use the cover cache at {path}: {source}")]
    Cache {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("cannot read the tags of {path}: {source}")]
    Tags {
        path: PathBuf,
        #[source]
        source: lofty::error::FileParseError,
    },
}

/// Result of a cover read.
pub type Result<T> = std::result::Result<T, CoverError>;

const CACHE_MAGIC: &[u8; 8] = b"ATTCVR01";
const MAX_DECODE_BYTES: u64 = 128 * 1024 * 1024;

/// A cover in RGBA8, row by row from the top left, for an egui texture.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Cover {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl Cover {
    fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(CACHE_MAGIC.len() + 8 + self.pixels.len());
        out.extend_from_slice(CACHE_MAGIC);
        out.extend_from_slice(&self.width.to_le_bytes());
        out.extend_from_slice(&self.height.to_le_bytes());
        out.extend_from_slice(&self.pixels);
        out
    }

    fn decode(bytes: &[u8]) -> Option<Self> {
        let header = CACHE_MAGIC.len();
        if bytes.len() < header + 8 || &bytes[..header] != CACHE_MAGIC {
            return None;
        }
        let width = u32::from_le_bytes(bytes[header..header + 4].try_into().ok()?);
        let height = u32::from_le_bytes(bytes[header + 4..header + 8].try_into().ok()?);
        let pixels = bytes[header + 8..].to_vec();
        let expected = width.checked_mul(height)?.checked_mul(4)? as usize;
        (expected == pixels.len()).then_some(Self {
            width,
            height,
            pixels,
        })
    }

    /// The cover's longest side, in pixels.
    pub fn longest_side(&self) -> u32 {
        self.width.max(self.height)
    }
}

enum Cached {
    Unknown,
    Miss,
    Cover(Cover),
}

/// Reads covers through a cache directory. Clone it to share one cache between threads.
#[derive(Clone, Debug)]
pub struct CoverCache {
    dir: PathBuf,
}

impl CoverCache {
    /// Use `dir` for cached covers. It is created on the first write.
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// The cover of one song at `path`, at most `size_px` on the long side.
    ///
    /// `modified_sec` is the song's modification time in seconds; the file's size is read from disk.
    /// A retagged song gets a new cache key. Returns `None` when neither the tags nor the folder
    /// have a usable image.
    pub fn cover(&self, path: &Path, modified_sec: i64, size_px: u32) -> Result<Option<Cover>> {
        let metadata = fs::metadata(path).map_err(|source| CoverError::Read {
            path: path.to_path_buf(),
            source,
        })?;
        let size_px = size_px.max(1);
        let embedded_key = cache_key(path, modified_sec, metadata.len(), size_px, "e");
        let embedded_cache = self.read_cache(&embedded_key)?;
        if let Cached::Cover(cover) = embedded_cache {
            return Ok(Some(cover));
        }
        let tried_embedded = !matches!(embedded_cache, Cached::Unknown);
        if !tried_embedded {
            match embedded_picture(path) {
                Ok(Some(bytes)) => match decode(&bytes, size_px) {
                    Some(cover) => {
                        self.write_cache(&embedded_key, &cover.encode())?;
                        return Ok(Some(cover));
                    }
                    None => log::debug!(
                        "Ignoring an unreadable embedded cover in {}",
                        path.display()
                    ),
                },
                Ok(None) => {}
                Err(error) => log::debug!("Skipping the tags of {}: {error}", path.display()),
            }
            self.write_cache(&embedded_key, &[])?;
        }

        let Some(sidecar) = sidecar_image(path) else {
            return Ok(None);
        };
        let side_meta = fs::metadata(&sidecar).map_err(|source| CoverError::Read {
            path: sidecar.clone(),
            source,
        })?;
        let side_key = cache_key(
            &sidecar,
            modified_time(&side_meta),
            side_meta.len(),
            size_px,
            "s",
        );
        match self.read_cache(&side_key)? {
            Cached::Cover(cover) => return Ok(Some(cover)),
            Cached::Miss => return Ok(None),
            Cached::Unknown => {}
        }
        let bytes = fs::read(&sidecar).map_err(|source| CoverError::Read {
            path: sidecar.clone(),
            source,
        })?;
        let result = decode(&bytes, size_px);
        match &result {
            Some(cover) => self.write_cache(&side_key, &cover.encode())?,
            None => {
                log::debug!(
                    "Ignoring an unreadable cover image at {}",
                    sidecar.display()
                );
                self.write_cache(&side_key, &[])?
            }
        }
        Ok(result)
    }

    /// The first cover among the album's songs, in the order given.
    pub fn album_cover(&self, tracks: &[RawTrack], size_px: u32) -> Result<Option<Cover>> {
        for track in tracks {
            if let Some(cover) = self.cover(&track.path, track.modified_sec, size_px)? {
                return Ok(Some(cover));
            }
        }
        Ok(None)
    }
}

/// Cover of one song using a cache in `cache_dir`.
pub fn cover(
    cache_dir: &Path,
    path: &Path,
    modified_sec: i64,
    size_px: u32,
) -> Result<Option<Cover>> {
    CoverCache::new(cache_dir).cover(path, modified_sec, size_px)
}

fn embedded_picture(path: &Path) -> Result<Option<Vec<u8>>> {
    let options = ParseOptions::new()
        .read_properties(false)
        .read_cover_art(true);
    let tagged = Probe::open(path)
        .and_then(|probe| probe.options(options).read())
        .map_err(|source| CoverError::Tags {
            path: path.to_path_buf(),
            source,
        })?;
    let mut first: Option<&Picture> = None;
    for tag in tagged.tags() {
        for picture in tag.pictures() {
            if picture.pic_type() == PictureType::CoverFront {
                return Ok(Some(picture.data().to_vec()));
            }
            if first.is_none() {
                first = Some(picture);
            }
        }
    }
    Ok(first.map(|picture| picture.data().to_vec()))
}

/// The image files Android treats as a folder's album art, in preference order.
const SIDECAR_NAMES: &[&str] = &[
    "cover",
    "folder",
    "front",
    "album art",
    "albumart",
    "albumartlarge",
    "album",
    "art",
    ".folder",
];
const SIDECAR_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp"];

fn sidecar_image(audio: &Path) -> Option<PathBuf> {
    let folder = audio.parent()?;
    let mut images = Vec::new();
    let entries = fs::read_dir(folder).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let Some((stem, extension)) = name.rsplit_once('.') else {
            continue;
        };
        if !SIDECAR_EXTENSIONS
            .iter()
            .any(|ext| extension.eq_ignore_ascii_case(ext))
        {
            continue;
        }
        images.push((
            stem.to_ascii_lowercase(),
            extension.to_ascii_lowercase(),
            entry.path(),
        ));
    }
    images.sort_by_key(|(stem, extension, _)| {
        let name = SIDECAR_NAMES
            .iter()
            .position(|wanted| stem == wanted)
            .unwrap_or(usize::MAX);
        let extension = SIDECAR_EXTENSIONS
            .iter()
            .position(|wanted| extension == wanted)
            .unwrap_or(usize::MAX);
        (name, extension)
    });
    images
        .into_iter()
        .find(|(stem, _, _)| SIDECAR_NAMES.contains(&stem.as_str()))
        .map(|(_, _, path)| path)
}

fn decode(bytes: &[u8], size_px: u32) -> Option<Cover> {
    let mut reader = ImageReader::new(Cursor::new(bytes));
    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    reader.limits(limits);
    let image = reader.with_guessed_format().ok()?.decode().ok()?;
    let (width, height) = image.dimensions();
    let scale = (size_px as f64) / (width.max(height) as f64);
    let rgba: RgbaImage = if width == 0 || height == 0 || scale >= 1.0 {
        image.to_rgba8()
    } else {
        let target_w = ((width as f64) * scale).round().max(1.0) as u32;
        let target_h = ((height as f64) * scale).round().max(1.0) as u32;
        image
            .resize_exact(target_w, target_h, imageops::FilterType::Lanczos3)
            .to_rgba8()
    };
    let (width, height) = rgba.dimensions();
    Some(Cover {
        width,
        height,
        pixels: rgba.into_raw(),
    })
}

fn modified_time(metadata: &fs::Metadata) -> i64 {
    metadata
        .modified()
        .ok()
        .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |age| age.as_secs() as i64)
}

fn fnv1a(bytes: &[u8], seed: u64) -> u64 {
    bytes.iter().fold(seed, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3)
    })
}

fn cache_key(source: &Path, modified_sec: i64, size: u64, size_px: u32, kind: &str) -> String {
    let mut data = Vec::new();
    data.extend_from_slice(kind.as_bytes());
    data.push(0);
    data.extend_from_slice(source.as_os_str().as_encoded_bytes());
    data.push(0);
    data.extend_from_slice(&modified_sec.to_le_bytes());
    data.extend_from_slice(&size.to_le_bytes());
    data.extend_from_slice(&size_px.to_le_bytes());
    let first = fnv1a(&data, 0xcbf2_9ce4_8422_2325);
    let second = fnv1a(&data, 0x9e37_79b9_7f4a_7c15);
    format!("{kind}-{first:016x}{second:016x}-{size_px}")
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

impl CoverCache {
    fn cache_path(&self, key: &str) -> PathBuf {
        self.dir.join(format!("attic-cover-{key}"))
    }

    fn read_cache(&self, key: &str) -> Result<Cached> {
        let path = self.cache_path(key);
        let mut file = match File::open(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Cached::Unknown);
            }
            Err(source) => {
                return Err(CoverError::Cache { path, source });
            }
        };
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)
            .map_err(|source| CoverError::Cache {
                path: path.clone(),
                source,
            })?;
        if bytes.is_empty() {
            Ok(Cached::Miss)
        } else {
            Ok(Cover::decode(&bytes).map_or(Cached::Unknown, Cached::Cover))
        }
    }

    /// A cache entry is complete only after the rename, so concurrent readers never see half a file.
    fn write_cache(&self, key: &str, bytes: &[u8]) -> Result<()> {
        fs::create_dir_all(&self.dir).map_err(|source| CoverError::Cache {
            path: self.dir.clone(),
            source,
        })?;
        let target = self.cache_path(key);
        let unique = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let temp = self.dir.join(format!(
            "attic-cover-{key}.{}.{}.part",
            std::process::id(),
            unique
        ));
        let result = (|| -> std::io::Result<()> {
            let mut file = File::create(&temp)?;
            file.write_all(bytes)?;
            drop(file);
            match fs::rename(&temp, &target) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    fs::remove_file(&target)?;
                    fs::rename(&temp, &target)
                }
                Err(error) => Err(error),
            }
        })();
        if let Err(source) = result {
            let _ = fs::remove_file(&temp);
            return Err(CoverError::Cache {
                path: target,
                source,
            });
        }
        Ok(())
    }
}
