//! Library keys are Android's `RELATIVE_PATH + DISPLAY_NAME`, with `/` separators on every platform.
//! The path starts at the music folder's own name, or at the first folder below a volume root:
//! MediaStore gives a song on `D:\` a relative path like `Artist/Album/`, never `/Artist/Album/`.
//! A folder below a mount, such as `/run/media/me/USB/Music`, is not a volume root.
//! Paths are handled as text so keys can be checked on any platform, including Windows-style paths
//! fed to the tests on a Mac. Where the folder exists, its device id is compared with its parent's
//! to tell a real mount from a folder below one; the path pattern is the fallback.

#[cfg(unix)]
use std::fs;
use std::path::{Path, PathBuf};

/// Whether a folder is a mount point, or `None` when it or its parent cannot be statted.
/// A scan computes this once per folder and passes it to [`relative_path_with`].
#[cfg(unix)]
pub fn is_mount_point(folder: &Path) -> Option<bool> {
    use std::os::unix::fs::MetadataExt;
    let here = fs::metadata(folder).ok()?;
    let parent = fs::metadata(folder.parent()?).ok()?;
    Some(here.dev() != parent.dev())
}

/// See the Unix version. Windows drive and UNC roots are unambiguous in the path, and std's
/// volume-serial API is unstable, so Windows uses the path pattern.
#[cfg(not(unix))]
pub fn is_mount_point(_folder: &Path) -> Option<bool> {
    None
}

/// The `RELATIVE_PATH` of a file under a music folder, with a trailing `/`. Empty when the file is
/// directly in a volume root.
pub fn relative_path(root: &Path, file: &Path) -> String {
    relative_path_with(root, file, is_mount_point(root))
}

/// [`relative_path`] with a mount decision supplied by the caller. `None` uses the path pattern.
pub fn relative_path_with(root: &Path, file: &Path, mount: Option<bool>) -> String {
    let Some((folder, below)) = split(root, file, mount) else {
        return String::new();
    };
    let mut parts = Vec::new();
    if let Some(name) = folder {
        parts.push(name);
    }
    parts.extend(below);
    if parts.is_empty() {
        String::new()
    } else {
        format!("{}/", parts.join("/"))
    }
}

/// The library key of a file under a music folder, or `None` when it is outside the folder.
pub fn key(root: &Path, file: &Path) -> Option<String> {
    key_with(root, file, is_mount_point(root))
}

/// [`key`] with a mount decision supplied by the caller. `None` uses the path pattern.
pub fn key_with(root: &Path, file: &Path, mount: Option<bool>) -> Option<String> {
    let (folder, below) = split(root, file, mount)?;
    let name = parts(file).last()?.clone();
    let mut parts = Vec::new();
    if let Some(name) = folder {
        parts.push(name);
    }
    parts.extend(below);
    parts.push(name);
    Some(parts.join("/"))
}

/// Drops the `\\?\` prefix std's canonicalize adds on Windows, turning its UNC spelling back into
/// the `\\server\share\…` form other paths use. Keys cannot contain the prefix, so saved folder
/// paths are simplified when they are read back, not only when `roots.json` is written.
pub fn simplify_stored_path(path: &Path) -> PathBuf {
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

/// Whether a path names an absolute location on either platform. Keys from Android backups carry
/// Unix-style `/storage/…` paths even when the app runs on Windows, so `/…` counts everywhere;
/// so do `D:\…` and `\\server\share\…` on a Unix host. A single leading `\` is not absolute on
/// Windows, where it is relative to the current drive.
pub fn is_absolute(path: &Path) -> bool {
    let text = path.as_os_str().to_string_lossy();
    let bytes = text.as_bytes();
    path.is_absolute()
        || text.starts_with('/')
        || text.starts_with("\\\\")
        || (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
}

fn split(root: &Path, file: &Path, mount: Option<bool>) -> Option<(Option<String>, Vec<String>)> {
    let root_parts = parts(root);
    let file_parts = parts(file);
    let parent = &file_parts[..file_parts.len().checked_sub(1)?];
    if !starts_with(parent, &root_parts) {
        return None;
    }
    let below = parent[root_parts.len()..].to_vec();
    let folder = if mount.unwrap_or_else(|| is_volume_root(&root_parts)) {
        None
    } else {
        root_parts.last().cloned()
    };
    Some((folder, below))
}

/// Splits either style of path into its names, resolving `.` and `..` without touching the disk.
/// A leading `//` marks a UNC share; a drive letter is kept as the first name.
fn parts(path: &Path) -> Vec<String> {
    let mut text = path.as_os_str().to_string_lossy().replace('\\', "/");
    if text.starts_with("//?/") || text.starts_with("//./") {
        text = text[4..].to_string();
        if text.len() >= 4 && text[..4].eq_ignore_ascii_case("UNC/") {
            text = format!("//{}", &text[4..]);
        }
    }
    let mut result = Vec::new();
    if text.starts_with("//") {
        result.push("//".to_owned());
    }
    for part in text.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if result.last().is_some_and(|last| last != "//") {
                    result.pop();
                }
            }
            name => result.push(name.to_owned()),
        }
    }
    result
}

/// A drive root, a UNC share root or a filesystem root has no folder name to put in the key.
/// The removable mounts used on Linux (`/media/<label>`, `/media/<user>/<label>`, `/mnt/<label>`
/// and `/run/media/<user>/<label>`) and macOS volumes (`/Volumes/<name>`) are volume roots too.
/// A folder below a mount keeps its own name in the key.
///
/// This path rule is the fallback when the folder cannot be statted. `/media/<a>/<b>` is ambiguous
/// on paper: it is a user's volume root or a folder below `/media/<a>`. A real device-id check
/// settles that case, so it takes precedence whenever it is available.
fn is_volume_root(parts: &[String]) -> bool {
    match parts.first().map(String::as_str) {
        None => true,
        Some("//") => parts.len() <= 3,
        Some(first) if first.len() == 2 && first.ends_with(':') => parts.len() == 1,
        Some(first) => {
            if parts.len() <= 1 {
                return true;
            }
            (parts.len() == 2 && first == "Volumes")
                || (parts.len() == 2 && (first == "media" || first == "mnt"))
                || (parts.len() == 3 && first == "media")
                || (parts.len() == 4 && first.eq_ignore_ascii_case("run") && parts[1] == "media")
        }
    }
}

fn starts_with(path: &[String], prefix: &[String]) -> bool {
    path.len() >= prefix.len()
        && path.iter().zip(prefix).all(|(part, expected)| {
            if cfg!(windows) {
                part.eq_ignore_ascii_case(expected)
            } else {
                part == expected
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key_of(root: &str, file: &str) -> Option<String> {
        key(Path::new(root), Path::new(file))
    }

    fn relative_of(root: &str, file: &str) -> String {
        relative_path(Path::new(root), Path::new(file))
    }

    fn key_at(root: &str, file: &str, mount: Option<bool>) -> Option<String> {
        key_with(Path::new(root), Path::new(file), mount)
    }

    fn relative_at(root: &str, file: &str, mount: Option<bool>) -> String {
        relative_path_with(Path::new(root), Path::new(file), mount)
    }

    #[test]
    fn a_volume_root_starts_the_key_at_the_first_folder_below_it() {
        for root in [r"D:\", r"\\?\D:\"] {
            let file = r"\\?\D:\Artist\Album\song.mp3";
            assert_eq!(
                Some("Artist/Album/song.mp3".into()),
                key_of(root, file),
                "{root}"
            );
            assert_eq!("Artist/Album/", relative_of(root, file), "{root}");
        }
        let unc = r"\\server\share\";
        let file = r"\\server\share\Artist\song.mp3";
        assert_eq!(Some("Artist/song.mp3".into()), key_of(unc, file));
        assert_eq!("Artist/", relative_of(unc, file));
        for root in ["/media/usb", "/mnt/usb", "/run/media/me/usb"] {
            let file = format!("{root}/Artist/song.mp3");
            assert_eq!(
                Some("Artist/song.mp3".into()),
                key_of(root, &file),
                "{root}"
            );
        }
    }

    #[test]
    fn only_mount_points_are_linux_volume_roots() {
        for root in [
            "/run/media/me/USB",
            "/media/me/USB",
            "/media/USB",
            "/mnt/music",
        ] {
            let file = format!("{root}/Artist/song.mp3");
            assert_eq!(
                Some("Artist/song.mp3".into()),
                key_at(root, &file, Some(true)),
                "{root}"
            );
            assert_eq!("Artist/", relative_at(root, &file, Some(true)), "{root}");
        }
        for root in [
            "/run/media/me/USB/Music",
            "/media/me/USB/Music",
            "/media/USB/Music",
            "/mnt/music/Music",
            "/home/me/Music",
        ] {
            let file = format!("{root}/Artist/song.mp3");
            assert_eq!(
                Some("Music/Artist/song.mp3".into()),
                key_at(root, &file, Some(false)),
                "{root}"
            );
            assert_eq!(
                "Music/Artist/",
                relative_at(root, &file, Some(false)),
                "{root}"
            );
        }
    }

    #[test]
    fn the_path_pattern_is_used_when_mount_state_is_unknown() {
        for (root, file) in [
            ("/run/media/me/USB", "/run/media/me/USB/Artist/song.mp3"),
            ("/media/me/USB", "/media/me/USB/Artist/song.mp3"),
            ("/media/USB", "/media/USB/Artist/song.mp3"),
            ("/mnt/music", "/mnt/music/Artist/song.mp3"),
            ("/Volumes/USB", "/Volumes/USB/Artist/song.mp3"),
            (r"D:\", r"D:\Artist\song.mp3"),
            (r"\\server\share", r"\\server\share\Artist\song.mp3"),
        ] {
            assert_eq!(
                Some("Artist/song.mp3".into()),
                key_at(root, file, None),
                "{root}"
            );
        }
        for root in ["/run/media/me/USB/Music", "/Volumes/USB/Music"] {
            let file = format!("{root}/Artist/song.mp3");
            assert_eq!(
                Some("Music/Artist/song.mp3".into()),
                key_at(root, &file, None),
                "{root}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn an_ordinary_folder_is_not_a_mount_point() {
        let root = std::env::temp_dir().join(format!("attic-library-key-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        assert_eq!(is_mount_point(&root), Some(false));
        let file = root.join("Artist/song.mp3");
        assert_eq!(
            key(&root, &file),
            Some(format!(
                "{}/Artist/song.mp3",
                root.file_name().unwrap().to_string_lossy()
            ))
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_folder_below_a_mounted_volume_is_not_a_volume_root() {
        for (root, file, expected) in [
            (
                r"D:\Music",
                r"D:\Music\Artist\song.mp3",
                "Music/Artist/song.mp3",
            ),
            (
                r"\\server\share\Music",
                r"\\server\share\Music\Artist\song.mp3",
                "Music/Artist/song.mp3",
            ),
            (
                "/Volumes/USB",
                "/Volumes/USB/Artist/song.mp3",
                "Artist/song.mp3",
            ),
            (
                "/Volumes/USB/Music",
                "/Volumes/USB/Music/Artist/song.mp3",
                "Music/Artist/song.mp3",
            ),
        ] {
            assert_eq!(Some(expected.into()), key_of(root, file), "{root}");
        }
    }

    #[test]
    fn an_ordinary_folder_starts_the_key_with_its_own_name() {
        let root = "/Users/me/Music";
        let file = "/Users/me/Music/Hindi/Jaan Se Guzarte Hain.mp3";
        assert_eq!(
            Some("Music/Hindi/Jaan Se Guzarte Hain.mp3".into()),
            key_of(root, file)
        );
        assert_eq!("Music/Hindi/", relative_of(root, file));
        assert_eq!(
            Some("Hindi/Jaan Se Guzarte Hain.mp3".into()),
            key_of("/Users/me/Music/Hindi", file)
        );
    }

    #[test]
    fn dots_repeated_separators_and_files_outside_the_root_are_handled() {
        assert_eq!(
            Some("Music/song.mp3".into()),
            key_of("/Users/me/Music", "/Users/me/Music/./Hindi/../song.mp3")
        );
        assert_eq!(None, key_of("/Users/me/Music", "/Users/me/Other/song.mp3"));
        assert_eq!(
            "",
            relative_of("/Users/me/Music", "/Users/me/Other/song.mp3")
        );
    }

    #[test]
    fn a_file_in_the_volume_root_has_only_its_name_in_the_key() {
        assert_eq!(Some("song.mp3".into()), key_of(r"D:\", r"D:\song.mp3"));
        assert_eq!("", relative_of(r"D:\", r"D:\song.mp3"));
    }

    #[test]
    fn stored_windows_paths_drop_the_long_path_prefix() {
        assert_eq!(
            simplify_stored_path(Path::new(r"\\?\D:\Music")),
            Path::new(r"D:\Music")
        );
        assert_eq!(
            simplify_stored_path(Path::new(r"\\?\UNC\server\share\Offline")),
            Path::new(r"\\server\share\Offline")
        );
        assert_eq!(
            simplify_stored_path(Path::new("/Volumes/USB/Music")),
            Path::new("/Volumes/USB/Music")
        );
    }

    #[test]
    fn absolute_paths_come_in_both_styles() {
        assert!(is_absolute(Path::new("/Users/me/Music/song.mp3")));
        assert!(is_absolute(Path::new(r"D:\Music\song.mp3")));
        assert!(is_absolute(Path::new(r"\\server\share\song.mp3")));
        assert!(!is_absolute(Path::new("Music/song.mp3")));
    }
}
