//! Port of data/OpenWithResolver.kt and data/ExternalTrack.kt. Desktop resolves an absolute file
//! path from the OS against the music folders the user added; the URI rules stay for callers that
//! get a content/file URI. Nothing here touches the filesystem: paths are compared lexically.

use std::path::{Component, Path, PathBuf};

use crate::library_key;
use crate::models::{Library, Track};

const MEDIA: &str = "media";
const MEDIA_DOCUMENTS: &str = "com.android.providers.media.documents";
const DOWNLOADS_DOCUMENTS: &str = "com.android.providers.downloads.documents";
const STORAGE_DOCUMENTS: &str = "com.android.externalstorage.documents";

/// A file opened from the OS, or a playable file the library doesn't hold, or something else.
#[derive(Debug, Clone, PartialEq)]
pub enum OpenTarget {
    /// A song in the library: it plays there, in its album or among all songs.
    InLibrary(Box<Track>),
    /// A playable file the library doesn't hold: it plays once and is kept nowhere. On desktop
    /// the one-off file is an [`ExternalTrack`], whose key carries the path it was opened from.
    NotInLibrary(ExternalTrack),
    /// Not something Attic can open (a URI with no scheme or an unsupported one).
    Unsupported,
}

/// A song opened outside the library that plays once. Its key carries the path, so the player can
/// rebuild it from the key alone. Nothing about it is saved: no listening history, favourites,
/// playlists or saved queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalTrack {
    pub key: String,
}

impl ExternalTrack {
    const PREFIX: &str = "external:";

    /// A one-off track for an absolute path opened from the OS.
    pub fn new(path: &Path) -> Self {
        Self::from_uri(&path.to_string_lossy())
    }

    /// A one-off track for a URI or path string.
    pub fn from_uri(uri: &str) -> Self {
        Self {
            key: Self::key_for(uri),
        }
    }

    /// The key that carries the URI, so a later run can rebuild the track from the key alone.
    pub fn key_for(uri: &str) -> String {
        format!("{}{uri}", Self::PREFIX)
    }

    pub fn is_external(key: &str) -> bool {
        key.starts_with(Self::PREFIX)
    }

    /// The URI an external key was made from, or `None` for a library key.
    pub fn uri_of(key: &str) -> Option<&str> {
        key.strip_prefix(Self::PREFIX)
    }
}

/// Whether a track was opened outside the library, as Kotlin's `Track.isExternal`.
pub trait TrackExt {
    /// Whether this track was opened from outside the library.
    fn is_external(&self) -> bool;
}

impl TrackExt for Track {
    fn is_external(&self) -> bool {
        ExternalTrack::is_external(&self.key)
    }
}

/// The parts of a URI the resolver reads, taken from `android.net.Uri` by the caller so this stays
/// free of Android and can be tested. `path_segments` are decoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UriParts {
    pub scheme: Option<String>,
    pub authority: Option<String>,
    pub path_segments: Vec<String>,
}

/// Works out which library song, if any, an opened file points at. A library key is the file's path
/// relative to its music folder, starting with that folder's own name. A file inside a music folder
/// resolves to its library track; anything else still plays, as a file of its own.
pub struct OpenWithResolver;

impl OpenWithResolver {
    /// Resolves an absolute path opened from Finder/Explorer or dropped on the window. Each added
    /// music folder is tried; the key follows the scan's rule, so a file under `…/Music` gets a key
    /// beginning `Music/`. Symlinks are not followed, and a relative path is unsupported.
    pub fn resolve(path: &Path, music_folders: &[PathBuf], library: &Library) -> OpenTarget {
        if !library_key::is_absolute(path) {
            return OpenTarget::Unsupported;
        }
        let path = normalize(path);
        for folder in music_folders {
            let Some(key) = library_key::key(folder, &path) else {
                continue;
            };
            if let Some(track) = library.track(&key) {
                return OpenTarget::InLibrary(Box::new(track.clone()));
            }
        }
        OpenTarget::NotInLibrary(ExternalTrack::new(&path))
    }

    /// The Kotlin resolver for a content/file URI, kept for URIs handed over by other apps.
    pub fn resolve_uri(parts: &UriParts, library: &Library) -> OpenTarget {
        if !is_scheme(parts, "content") && !is_scheme(parts, "file") {
            return OpenTarget::Unsupported;
        }
        let track = Self::media_store_id(parts)
            .and_then(|id| library.tracks.iter().find(|track| track.media_id == id))
            .or_else(|| Self::library_key(parts).and_then(|key| library.track(&key)));
        match track {
            Some(track) => OpenTarget::InLibrary(Box::new(track.clone())),
            None => OpenTarget::NotInLibrary(ExternalTrack::from_uri(&uri_of_parts(parts))),
        }
    }

    /// The MediaStore row a URI names, from MediaStore itself or from a documents provider that wraps it.
    pub fn media_store_id(parts: &UriParts) -> Option<i64> {
        if !is_scheme(parts, "content") {
            return None;
        }
        match parts.authority.as_deref() {
            // content://media/external/audio/media/123, or …/file/123 on another volume.
            Some(MEDIA) => last_id(&parts.path_segments),
            // A document id like "audio:123".
            Some(MEDIA_DOCUMENTS) => document_id(parts).and_then(|id| id_after(id, "audio:")),
            // "msf:123" is a MediaStore id; a bare number is the downloads list's own id and says nothing here.
            Some(DOWNLOADS_DOCUMENTS) => document_id(parts).and_then(|id| id_after(id, "msf:")),
            _ => None,
        }
    }

    /// The library key (path relative to its volume) a URI names, or `None` when it gives no path.
    pub fn library_key(parts: &UriParts) -> Option<String> {
        if is_scheme(parts, "file") {
            return Self::key_for_path(&format!("/{}", parts.path_segments.join("/")));
        }
        if !is_scheme(parts, "content") {
            return None;
        }
        match parts.authority.as_deref() {
            Some(MEDIA) | Some(MEDIA_DOCUMENTS) => None,
            // "raw:/storage/emulated/0/Download/song.mp3".
            Some(DOWNLOADS_DOCUMENTS) => document_id(parts)
                .and_then(|id| id.strip_prefix("raw:"))
                .and_then(Self::key_for_path),
            // "primary:Music/song.mp3" or "1A2B-3C4D:Music/song.mp3": the part after the colon is the key.
            Some(STORAGE_DOCUMENTS) => document_id(parts)
                .map(|id| id.split_once(':').map_or("", |(_, key)| key))
                .and_then(clean_key),
            // Many file managers serve their own URIs with the real path inside them.
            _ => Self::key_for_path(&format!("/{}", parts.path_segments.join("/"))),
        }
    }

    /// `/storage/emulated/0/…`, `/storage/self/primary/…`, `/sdcard/…`, or a volume's `/storage/1A2B-3C4D/…`.
    /// Rewritten from Kotlin's regex without its lookahead, which the Rust regex crate does not support.
    pub fn key_for_path(path: &str) -> Option<String> {
        let segments: Vec<&str> = path.split('/').collect();
        for start in 0..segments.len() {
            let rest = &segments[start..];
            let consumed = match rest {
                ["storage", "emulated", volume, ..]
                    if !volume.is_empty() && volume.bytes().all(|b| b.is_ascii_digit()) =>
                {
                    3
                }
                ["storage", "self", "primary", ..] => 3,
                ["sdcard", ..] => 1,
                // The volume can't be emulated/ or self/ followed by a slash; those are the forms above.
                ["storage", volume, ..]
                    if !volume.is_empty() && *volume != "emulated" && *volume != "self" =>
                {
                    2
                }
                _ => continue,
            };
            let remainder = &rest[consumed..];
            if remainder.is_empty() {
                continue;
            }
            return clean_key(&remainder.join("/"));
        }
        None
    }
}

/// Removes `.` and `..` and repeated separators without touching the filesystem.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn is_scheme(parts: &UriParts, expected: &str) -> bool {
    parts
        .scheme
        .as_deref()
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case(expected))
}

fn last_id(segments: &[String]) -> Option<i64> {
    segments
        .last()
        .and_then(|last| last.parse::<i64>().ok())
        .filter(|&id| id >= 0)
}

/// Rejects keys that climb out of their folder or end in a folder, which no song's key does.
fn clean_key(key: &str) -> Option<String> {
    if key.is_empty() || key.ends_with('/') {
        return None;
    }
    if key
        .split('/')
        .any(|segment| segment.is_empty() || segment == "." || segment == "..")
    {
        return None;
    }
    Some(key.to_string())
}

/// The document id in `…/document/<id>` or `…/tree/<tree>/document/<id>`.
fn document_id(parts: &UriParts) -> Option<&str> {
    let at = parts
        .path_segments
        .iter()
        .rposition(|segment| segment == "document")?;
    parts
        .path_segments
        .get(at + 1)
        .filter(|id| !id.is_empty())
        .map(String::as_str)
}

fn id_after(document_id: &str, prefix: &str) -> Option<i64> {
    document_id
        .strip_prefix(prefix)
        .and_then(|id| id.parse::<i64>().ok())
        .filter(|&id| id >= 0)
}

fn uri_of_parts(parts: &UriParts) -> String {
    let scheme = parts.scheme.as_deref().unwrap_or("");
    let authority = parts.authority.as_deref().unwrap_or("");
    format!("{scheme}://{authority}/{}", parts.path_segments.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(key: &str, media_id: i64) -> Track {
        Track {
            key: key.to_string(),
            media_id,
            title: key.rsplit('/').next().unwrap_or(key).to_string(),
            artist: String::new(),
            artist_keys: Vec::new(),
            album: None,
            album_key: None,
            folder: None,
            track_number: None,
            duration_ms: 0,
            year: None,
            date_added_sec: 0,
            genre: None,
            composer: None,
            path: PathBuf::from(format!("/storage/emulated/0/{key}")),
        }
    }

    /// A path that is absolute on Windows as well as on Unix. `/Users/me/…` is not.
    fn music_root() -> PathBuf {
        std::env::temp_dir()
            .join("attic-open-with-tests")
            .join("Music")
    }

    fn downloads_root() -> PathBuf {
        std::env::temp_dir()
            .join("attic-open-with-tests")
            .join("Downloads")
    }

    fn library() -> Library {
        Library::new(
            vec![
                track("Music/Hindi/Jaan Se Guzarte Hain.mp3", 42),
                track("Download/Udd Gaye.m4a", 7),
            ],
            Vec::new(),
            Vec::new(),
            Vec::new(),
        )
    }

    fn content(authority: &str, segments: &[&str]) -> UriParts {
        UriParts {
            scheme: Some("content".into()),
            authority: Some(authority.into()),
            path_segments: segments
                .iter()
                .map(|segment| (*segment).to_string())
                .collect(),
        }
    }

    fn file_uri(path: &str) -> UriParts {
        UriParts {
            scheme: Some("file".into()),
            authority: Some(String::new()),
            path_segments: path
                .trim_matches('/')
                .split('/')
                .map(str::to_string)
                .collect(),
        }
    }

    fn in_library(parts: &UriParts, key: &str) {
        let library = library();
        let expected = OpenTarget::InLibrary(Box::new(library.track(key).unwrap().clone()));
        assert_eq!(
            expected,
            OpenWithResolver::resolve_uri(parts, &library),
            "{parts:?}"
        );
    }

    fn not_in_library(parts: &UriParts) {
        let library = library();
        assert!(
            matches!(
                OpenWithResolver::resolve_uri(parts, &library),
                OpenTarget::NotInLibrary(_)
            ),
            "{parts:?}"
        );
    }

    #[test]
    fn a_media_store_audio_uri_finds_the_song_by_id() {
        let song = "Music/Hindi/Jaan Se Guzarte Hain.mp3";
        in_library(
            &content("media", &["external", "audio", "media", "42"]),
            song,
        );
        in_library(
            &content("media", &["external_primary", "audio", "media", "42"]),
            song,
        );
        in_library(
            &content("media", &["1a2b-3c4d", "file", "7"]),
            "Download/Udd Gaye.m4a",
        );
    }

    #[test]
    fn a_media_store_id_the_library_does_not_hold_plays_on_its_own() {
        // A ringtone, a voice note, or a song in a folder the library leaves out.
        not_in_library(&content("media", &["external", "audio", "media", "999"]));
    }

    #[test]
    fn the_media_documents_provider_wraps_a_media_store_id() {
        let song = "Music/Hindi/Jaan Se Guzarte Hain.mp3";
        in_library(
            &content(
                "com.android.providers.media.documents",
                &["document", "audio:42"],
            ),
            song,
        );
        not_in_library(&content(
            "com.android.providers.media.documents",
            &["document", "image:42"],
        ));
    }

    #[test]
    fn the_downloads_list_gives_a_media_store_id_or_a_raw_path() {
        let downloads = "com.android.providers.downloads.documents";
        in_library(
            &content(downloads, &["document", "msf:7"]),
            "Download/Udd Gaye.m4a",
        );
        in_library(
            &content(
                downloads,
                &["document", "raw:/storage/emulated/0/Download/Udd Gaye.m4a"],
            ),
            "Download/Udd Gaye.m4a",
        );
        // Its own numeric id names a row in the downloads database, not a song.
        not_in_library(&content(downloads, &["document", "7"]));
    }

    #[test]
    fn the_storage_documents_provider_gives_a_path_on_a_volume() {
        let storage = "com.android.externalstorage.documents";
        let song = "Music/Hindi/Jaan Se Guzarte Hain.mp3";
        in_library(
            &content(
                storage,
                &["document", "primary:Music/Hindi/Jaan Se Guzarte Hain.mp3"],
            ),
            song,
        );
        in_library(
            &content(
                storage,
                &["document", "1A2B-3C4D:Music/Hindi/Jaan Se Guzarte Hain.mp3"],
            ),
            song,
        );
        in_library(
            &content(
                storage,
                &[
                    "tree",
                    "primary:Music",
                    "document",
                    "primary:Music/Hindi/Jaan Se Guzarte Hain.mp3",
                ],
            ),
            song,
        );
    }

    #[test]
    fn file_uris_match_by_path_on_any_volume() {
        let song = "Music/Hindi/Jaan Se Guzarte Hain.mp3";
        in_library(
            &file_uri("/storage/emulated/0/Music/Hindi/Jaan Se Guzarte Hain.mp3"),
            song,
        );
        in_library(
            &file_uri("/sdcard/Music/Hindi/Jaan Se Guzarte Hain.mp3"),
            song,
        );
        in_library(
            &file_uri("/storage/1A2B-3C4D/Music/Hindi/Jaan Se Guzarte Hain.mp3"),
            song,
        );
        in_library(
            &UriParts {
                scheme: Some("FILE".into()),
                authority: None,
                path_segments: vec![
                    "storage".into(),
                    "self".into(),
                    "primary".into(),
                    "Download".into(),
                    "Udd Gaye.m4a".into(),
                ],
            },
            "Download/Udd Gaye.m4a",
        );
        not_in_library(&file_uri("/storage/emulated/0/Music/Somewhere else.mp3"));
    }

    #[test]
    fn a_file_managers_own_uri_is_matched_when_the_real_path_is_inside_it() {
        let song = "Music/Hindi/Jaan Se Guzarte Hain.mp3";
        in_library(
            &content(
                "com.example.files.provider",
                &[
                    "root",
                    "storage",
                    "emulated",
                    "0",
                    "Music",
                    "Hindi",
                    "Jaan Se Guzarte Hain.mp3",
                ],
            ),
            song,
        );
        not_in_library(&content(
            "com.example.files.provider",
            &["external_files", "Music", "a.mp3"],
        ));
    }

    #[test]
    fn odd_uris_never_crash_and_never_match() {
        let odd = [
            UriParts {
                scheme: Some("content".into()),
                authority: None,
                path_segments: Vec::new(),
            },
            content("media", &[]),
            content("media", &["external", "audio", "media", "-1"]),
            content("media", &["external", "audio", "media", "not-a-number"]),
            content(
                "media",
                &["external", "audio", "media", "99999999999999999999999"],
            ),
            content("com.android.providers.media.documents", &["document"]),
            content(
                "com.android.providers.media.documents",
                &["document", "audio:"],
            ),
            content(
                "com.android.providers.downloads.documents",
                &["document", "msf:abc"],
            ),
            content(
                "com.android.providers.downloads.documents",
                &["document", "raw:"],
            ),
            content(
                "com.android.providers.downloads.documents",
                &["document", "raw:relative/path.mp3"],
            ),
            content(
                "com.android.externalstorage.documents",
                &["document", "primary"],
            ),
            content(
                "com.android.externalstorage.documents",
                &["document", "primary:"],
            ),
            content(
                "com.android.externalstorage.documents",
                &[
                    "document",
                    "primary:Music/../Music/Hindi/Jaan Se Guzarte Hain.mp3",
                ],
            ),
            content(
                "com.android.externalstorage.documents",
                &["document", "primary:Music/Hindi/"],
            ),
            file_uri("/"),
            file_uri("/storage/emulated/0/"),
            file_uri("/storage/emulated/0/Music/./Hindi/Jaan Se Guzarte Hain.mp3"),
            UriParts {
                scheme: Some("file".into()),
                authority: None,
                path_segments: vec![String::new(), String::new(), String::new()],
            },
        ];
        for parts in &odd {
            not_in_library(parts);
        }
    }

    #[test]
    fn schemes_other_than_content_and_file_are_not_opened() {
        let library = library();
        assert_eq!(
            OpenTarget::Unsupported,
            OpenWithResolver::resolve_uri(
                &UriParts {
                    scheme: Some("https".into()),
                    authority: Some("example.com".into()),
                    path_segments: vec!["song.mp3".into()],
                },
                &library
            )
        );
        assert_eq!(
            OpenTarget::Unsupported,
            OpenWithResolver::resolve_uri(
                &UriParts {
                    scheme: None,
                    authority: None,
                    path_segments: vec!["song.mp3".into()]
                },
                &library
            )
        );
        assert_eq!(
            OpenTarget::Unsupported,
            OpenWithResolver::resolve_uri(
                &UriParts {
                    scheme: Some(String::new()),
                    authority: None,
                    path_segments: Vec::new()
                },
                &library
            )
        );
    }

    #[test]
    fn paths_off_a_volume_give_no_key() {
        assert_eq!(
            None,
            OpenWithResolver::key_for_path("/data/data/app/files/song.mp3")
        );
        assert_eq!(None, OpenWithResolver::key_for_path("Music/song.mp3"));
        assert_eq!(
            Some("Music/song.mp3".into()),
            OpenWithResolver::key_for_path("/storage/emulated/10/Music/song.mp3")
        );
    }

    #[test]
    fn a_file_inside_a_music_folder_resolves_to_its_library_key() {
        let library = library();
        let folders = [music_root()];
        let path = music_root().join("Hindi/Jaan Se Guzarte Hain.mp3");
        assert_eq!(
            OpenTarget::InLibrary(Box::new(
                library
                    .track("Music/Hindi/Jaan Se Guzarte Hain.mp3")
                    .unwrap()
                    .clone(),
            )),
            OpenWithResolver::resolve(&path, &folders, &library)
        );
    }

    #[test]
    fn a_folder_added_below_music_starts_the_key_with_its_own_name() {
        let nested = Track {
            key: "Hindi/Jaan Se Guzarte Hain.mp3".into(),
            ..track("Unused", 99)
        };
        let library = Library::new(vec![nested.clone()], Vec::new(), Vec::new(), Vec::new());
        let folders = [music_root().join("Hindi")];
        let path = music_root().join("Hindi/Jaan Se Guzarte Hain.mp3");
        assert_eq!(
            OpenTarget::InLibrary(Box::new(nested)),
            OpenWithResolver::resolve(&path, &folders, &library)
        );
    }

    #[test]
    fn a_file_outside_the_music_folders_is_a_one_off() {
        let library = library();
        let folders = [music_root()];
        let path = downloads_root().join("Udd Gaye.m4a");
        assert_eq!(
            OpenTarget::NotInLibrary(ExternalTrack::from_uri(&path.to_string_lossy())),
            OpenWithResolver::resolve(&path, &folders, &library)
        );
    }

    #[test]
    fn a_file_in_a_music_folder_but_not_in_the_library_is_still_a_one_off() {
        let library = library();
        let folders = [music_root()];
        let path = music_root().join("New Song.mp3");
        assert_eq!(
            OpenTarget::NotInLibrary(ExternalTrack::from_uri(&path.to_string_lossy())),
            OpenWithResolver::resolve(&path, &folders, &library)
        );
    }

    #[test]
    fn dots_in_a_dropped_path_do_not_stop_the_match() {
        let library = library();
        let folders = [music_root()];
        let path = music_root().join("Hindi/./Jaan Se Guzarte Hain.mp3");
        assert_eq!(
            OpenTarget::InLibrary(Box::new(
                library
                    .track("Music/Hindi/Jaan Se Guzarte Hain.mp3")
                    .unwrap()
                    .clone(),
            )),
            OpenWithResolver::resolve(&path, &folders, &library)
        );
    }

    #[test]
    fn a_file_on_a_volume_root_uses_the_first_folder_as_its_key() {
        let song = "Artist/Album/song.mp3";
        let library = Library::new(vec![track(song, 3)], Vec::new(), Vec::new(), Vec::new());
        let expected = OpenTarget::InLibrary(Box::new(library.track(song).unwrap().clone()));
        for (folder, file) in [
            (r"D:\", r"D:\Artist\Album\song.mp3"),
            (r"\\?\D:\", r"\\?\D:\Artist\Album\song.mp3"),
            (r"\\server\share\", r"\\server\share\Artist\Album\song.mp3"),
            ("/media/usb", "/media/usb/Artist/Album/song.mp3"),
        ] {
            assert_eq!(
                expected,
                OpenWithResolver::resolve(Path::new(file), &[PathBuf::from(folder)], &library),
                "{folder}"
            );
        }
    }

    #[test]
    fn a_relative_path_is_unsupported() {
        let library = library();
        assert_eq!(
            OpenTarget::Unsupported,
            OpenWithResolver::resolve(Path::new("Music/Hindi/song.mp3"), &[], &library)
        );
    }

    #[test]
    fn external_keys_carry_the_path() {
        let key = ExternalTrack::key_for("/Users/me/Downloads/song.mp3");
        assert_eq!("external:/Users/me/Downloads/song.mp3", key);
        assert!(ExternalTrack::is_external(&key));
        assert!(!ExternalTrack::is_external("Music/song.mp3"));
        assert_eq!(
            Some("/Users/me/Downloads/song.mp3"),
            ExternalTrack::uri_of(&key)
        );
        assert_eq!(None, ExternalTrack::uri_of("Music/song.mp3"));

        let library_track = track("Music/song.mp3", 1);
        assert!(!library_track.is_external());
        let one_off = ExternalTrack::from_uri("file:///tmp/song.mp3");
        assert!(ExternalTrack::is_external(&one_off.key));
    }
}
