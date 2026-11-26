//! Per-OS folders for the database, the cover and scan caches, and the settings.
//!
//! `ATTIC_HOME` replaces the system folders with one root, for tests and screenshot runs: data is
//! `$ATTIC_HOME/data`, cache is `$ATTIC_HOME/cache` and config is `$ATTIC_HOME/config`.
//!
//! On Windows `ProjectDirs::from("app", "attic", "Attic")` uses the organisation and app names and
//! ignores the qualifier: `data_dir()` is `%APPDATA%\attic\Attic\data`, `config_dir()` is
//! `%APPDATA%\attic\Attic\config` and `cache_dir()` is `%LOCALAPPDATA%\attic\Attic\cache`. The
//! roaming folders follow the user's profile; no installer path is involved.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;

/// The environment variable that switches to a single test root.
pub const HOME_OVERRIDE: &str = "ATTIC_HOME";

/// Why a folder could not be returned.
#[derive(Debug, thiserror::Error)]
pub enum PathsError {
    /// The system does not expose an application data folder.
    #[error("this operating system has no application data folder")]
    NoProjectDirs,
    /// The folder could not be created.
    #[error("cannot create folder {path}: {source}")]
    Create {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

#[derive(Clone, Copy, Debug)]
enum Folder {
    Data,
    Cache,
    Config,
}

impl Folder {
    fn name(self) -> &'static str {
        match self {
            Self::Data => "data",
            Self::Cache => "cache",
            Self::Config => "config",
        }
    }

    fn in_root(self, root: &Path) -> PathBuf {
        root.join(self.name())
    }

    fn system_path(self) -> Result<PathBuf, PathsError> {
        let dirs = ProjectDirs::from("app", "attic", "Attic").ok_or(PathsError::NoProjectDirs)?;
        Ok(match self {
            Self::Data => dirs.data_dir().to_path_buf(),
            Self::Cache => dirs.cache_dir().to_path_buf(),
            Self::Config => dirs.config_dir().to_path_buf(),
        })
    }

    fn resolve(self) -> Result<PathBuf, PathsError> {
        let path = match env::var_os(HOME_OVERRIDE) {
            Some(root) if !root.is_empty() => self.in_root(&PathBuf::from(root)),
            _ => self.system_path()?,
        };
        fs::create_dir_all(&path).map_err(|source| PathsError::Create {
            path: path.clone(),
            source,
        })?;
        Ok(path)
    }
}

/// The folder for the database. Created on first use.
pub fn data_dir() -> Result<PathBuf, PathsError> {
    Folder::Data.resolve()
}

/// The folder for cover art and the library scan cache. Created on first use.
pub fn cache_dir() -> Result<PathBuf, PathsError> {
    Folder::Cache.resolve()
}

/// The folder for the list of music folders and other settings. Created on first use.
pub fn config_dir() -> Result<PathBuf, PathsError> {
    Folder::Config.resolve()
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::{Folder, HOME_OVERRIDE, cache_dir, config_dir, data_dir};

    // std::env::set_var is process-wide, so the tests that touch it run one at a time.
    static ENV_LOCK: Mutex<()> = Mutex::new(());
    static NEXT_ROOT: AtomicUsize = AtomicUsize::new(0);

    fn env_lock() -> std::sync::MutexGuard<'static, ()> {
        ENV_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn temp_root() -> PathBuf {
        let n = NEXT_ROOT.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("attic-paths-test-{}-{n}", std::process::id()))
    }

    #[test]
    fn folders_are_named_by_role() {
        let root = Path::new("/attic-test");
        assert_eq!(Folder::Data.in_root(root), Path::new("/attic-test/data"));
        assert_eq!(Folder::Cache.in_root(root), Path::new("/attic-test/cache"));
        assert_eq!(
            Folder::Config.in_root(root),
            Path::new("/attic-test/config")
        );
    }

    #[test]
    fn attic_home_overrides_all_three_folders() {
        let _guard = env_lock();
        let root = temp_root();
        // SAFETY: the process-wide variable is held under ENV_LOCK for this test.
        unsafe { std::env::set_var(HOME_OVERRIDE, &root) };

        let folders = [data_dir(), cache_dir(), config_dir()];
        for (folder, name) in folders.iter().zip(["data", "cache", "config"]) {
            let path = folder.as_ref().expect("folder is created on first use");
            assert_eq!(path.as_path(), root.join(name).as_path());
            assert!(path.is_dir());
        }

        // SAFETY: paired with the set above, under the same lock.
        unsafe { std::env::remove_var(HOME_OVERRIDE) };
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn empty_override_uses_the_system_folders() {
        let _guard = env_lock();
        // SAFETY: the process-wide variable is held under ENV_LOCK for this test.
        unsafe { std::env::set_var(HOME_OVERRIDE, "") };
        let path = data_dir().expect("system data folder exists");
        assert!(path.is_dir());
        // SAFETY: paired with the set above, under the same lock.
        unsafe { std::env::remove_var(HOME_OVERRIDE) };
    }
}
