//! Library keys are Android's `RELATIVE_PATH + DISPLAY_NAME`, with `/` separators on every platform.
//! The path starts at the music folder's own name, or at the first folder below a volume root:
//! MediaStore gives a song on `D:\` a relative path like `Artist/Album/`, never `/Artist/Album/`.
//! Paths are handled as text so keys can be checked on any platform, including Windows-style paths
//! fed to the tests on a Mac.

use std::path::Path;

/// The `RELATIVE_PATH` of a file under a music folder, with a trailing `/`. Empty when the file is
/// directly in a volume root.
pub fn relative_path(root: &Path, file: &Path) -> String {
    let Some((folder, below)) = split(root, file) else {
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
    let (folder, below) = split(root, file)?;
    let name = parts(file).last()?.clone();
    let mut parts = Vec::new();
    if let Some(name) = folder {
        parts.push(name);
    }
    parts.extend(below);
    parts.push(name);
    Some(parts.join("/"))
}

/// Whether a path names an absolute location on either platform. Paths opened on Windows can reach
/// a test or a URI on a Mac, so `D:\…` and `\\server\share\…` count too.
pub fn is_absolute(path: &Path) -> bool {
    let text = path.as_os_str().to_string_lossy().replace('\\', "/");
    let bytes = text.as_bytes();
    path.is_absolute()
        || text.starts_with("//")
        || (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
}

fn split(root: &Path, file: &Path) -> Option<(Option<String>, Vec<String>)> {
    let root_parts = parts(root);
    let file_parts = parts(file);
    let parent = &file_parts[..file_parts.len().checked_sub(1)?];
    if !starts_with(parent, &root_parts) {
        return None;
    }
    let below = parent[root_parts.len()..].to_vec();
    let folder = if is_volume_root(&root_parts) {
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
/// `/media/usb`, `/mnt/usb` and `/run/media/me/usb` are the removable mounts used on Linux.
fn is_volume_root(parts: &[String]) -> bool {
    match parts.first().map(String::as_str) {
        None => true,
        Some("//") => parts.len() <= 3,
        Some(first) if first.len() == 2 && first.ends_with(':') => parts.len() == 1,
        Some(_) => {
            if parts.len() <= 1 {
                return true;
            }
            let parent = &parts[..parts.len() - 1];
            let last = parent.last().map(String::as_str);
            matches!(last, Some("media" | "mnt"))
                || (parts.len() >= 4
                    && parts[0].eq_ignore_ascii_case("run")
                    && parts[1].eq_ignore_ascii_case("media"))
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
    fn absolute_paths_come_in_both_styles() {
        assert!(is_absolute(Path::new("/Users/me/Music/song.mp3")));
        assert!(is_absolute(Path::new(r"D:\Music\song.mp3")));
        assert!(is_absolute(Path::new(r"\\server\share\song.mp3")));
        assert!(!is_absolute(Path::new("Music/song.mp3")));
    }
}
