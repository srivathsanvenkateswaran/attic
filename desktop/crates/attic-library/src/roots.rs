//! The music folders the user added, saved as JSON in a config directory.

use std::fs;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

const FILE_NAME: &str = "roots.json";

#[derive(Debug, Error)]
pub enum RootsError {
    #[error("music folder {0} does not exist")]
    NotFound(PathBuf),
    #[error("music folder {0} is not a directory")]
    NotADirectory(PathBuf),
    #[error("cannot resolve music folder {0}: {1}")]
    Resolve(PathBuf, #[source] std::io::Error),
    #[error("{0} is already a music folder")]
    Duplicate(PathBuf),
    #[error("music folder {0} is inside {1}, which is already added")]
    InsideExisting(PathBuf, PathBuf),
    #[error("music folder {0} contains {1}, which is already added")]
    ContainsExisting(PathBuf, PathBuf),
    #[error("{0} is not a music folder")]
    NotAdded(PathBuf),
    #[error("cannot read {0}: {1}")]
    Read(PathBuf, #[source] std::io::Error),
    #[error("cannot write {0}: {1}")]
    Write(PathBuf, #[source] std::io::Error),
    #[error("cannot decode music folders: {0}")]
    Decode(#[source] serde_json::Error),
    #[error("cannot encode music folders: {0}")]
    Encode(#[from] serde_json::Error),
}

/// A folder the user added and the stable id it is scanned under.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MusicRoot {
    /// The canonical path of the folder.
    pub path: PathBuf,
    /// A short id derived from the path, in place of Android's MediaStore volume name.
    pub volume: String,
}

/// The ordered list of music folders. Overlapping folders are rejected on add.
#[derive(Debug, Clone, Default)]
pub struct Roots {
    roots: Vec<MusicRoot>,
}

impl Roots {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a folder, resolving symlinks and rejecting any folder that is inside or contains one
    /// already added. The returned id stays the same if the folder is removed and added again.
    pub fn add(&mut self, path: &Path) -> Result<&MusicRoot, RootsError> {
        if !path.exists() {
            return Err(RootsError::NotFound(path.to_path_buf()));
        }
        if !path.is_dir() {
            return Err(RootsError::NotADirectory(path.to_path_buf()));
        }
        // `std::fs::canonicalize` adds `\\?\` on Windows. Dropped files carry plain paths, and
        // MediaStore-style keys cannot contain the prefix, so keep the simplified spelling.
        let canonical =
            dunce::canonicalize(path).map_err(|e| RootsError::Resolve(path.to_path_buf(), e))?;
        for existing in &self.roots {
            if canonical == existing.path {
                return Err(RootsError::Duplicate(canonical));
            }
            if canonical.starts_with(&existing.path) {
                return Err(RootsError::InsideExisting(canonical, existing.path.clone()));
            }
            if existing.path.starts_with(&canonical) {
                return Err(RootsError::ContainsExisting(
                    canonical,
                    existing.path.clone(),
                ));
            }
        }
        let volume = volume_id(&canonical);
        self.roots.push(MusicRoot {
            path: canonical,
            volume,
        });
        Ok(self.roots.last().expect("a root was just pushed"))
    }

    /// Removes a folder. The path may be relative or a symlink to the added folder.
    pub fn remove(&mut self, path: &Path) -> Result<MusicRoot, RootsError> {
        let resolved = absolute(path).map_err(|e| RootsError::Resolve(path.to_path_buf(), e))?;
        let at = self
            .roots
            .iter()
            .position(|root| root.path == resolved)
            .ok_or(RootsError::NotAdded(resolved))?;
        Ok(self.roots.remove(at))
    }

    /// The folders in the order they were added.
    pub fn list(&self) -> &[MusicRoot] {
        &self.roots
    }

    /// Reads `roots.json` from the config directory. A missing file means no folders yet.
    pub fn load(config_dir: &Path) -> Result<Self, RootsError> {
        let file = config_dir.join(FILE_NAME);
        let bytes = match fs::read(&file) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::new()),
            Err(e) => return Err(RootsError::Read(file, e)),
        };
        let roots: Vec<MusicRoot> = serde_json::from_slice(&bytes).map_err(RootsError::Decode)?;
        // Older versions saved `\\?\C:\…` from std's canonicalize. Simplify those paths on load
        // without recomputing the volume id they were scanned under.
        let roots = roots
            .into_iter()
            .map(|root| MusicRoot {
                path: simplify_stored_path(&root.path),
                volume: root.volume,
            })
            .collect();
        Ok(Self { roots })
    }

    /// Writes `roots.json` into the config directory, replacing an older copy.
    pub fn save(&self, config_dir: &Path) -> Result<(), RootsError> {
        fs::create_dir_all(config_dir)
            .map_err(|e| RootsError::Write(config_dir.to_path_buf(), e))?;
        let file = config_dir.join(FILE_NAME);
        let json = serde_json::to_string_pretty(&self.roots)?;
        let temporary = config_dir.join("roots.json.tmp");
        fs::write(&temporary, json).map_err(|e| RootsError::Write(temporary.clone(), e))?;
        fs::rename(&temporary, &file).map_err(|e| RootsError::Write(file, e))
    }
}

/// Drops the `\\?\` prefix std's canonicalize adds on Windows, turning its UNC spelling back into
/// the `\\server\share\…` form a dropped path uses. Other paths are returned unchanged.
fn simplify_stored_path(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    let Some(rest) = text.strip_prefix(r"\\?\") else {
        return path.to_path_buf();
    };
    if rest.len() >= 4 && rest[..4].eq_ignore_ascii_case("UNC\\") {
        PathBuf::from(format!(r"\\{}", &rest[4..]))
    } else {
        PathBuf::from(rest)
    }
}

/// FNV-1a over the path bytes, truncated to twelve hex digits. Stable across runs and machines.
fn volume_id(path: &Path) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in path.as_os_str().as_encoded_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100_0000_01b3);
    }
    format!("vol_{hash:012x}")
}

/// Resolves `..` and `.` without touching the disk, so a removed folder can still be found.
fn absolute(path: &Path) -> Result<PathBuf, std::io::Error> {
    if let Ok(canonical) = dunce::canonicalize(path) {
        return Ok(canonical);
    }
    let base = if path.is_absolute() {
        PathBuf::new()
    } else {
        std::env::current_dir()?
    };
    let mut result = base;
    for component in path.components() {
        match component {
            Component::ParentDir => {
                result.pop();
            }
            Component::CurDir => {}
            other => result.push(other.as_os_str()),
        }
    }
    Ok(result)
}
