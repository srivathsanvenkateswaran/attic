//! Covers and lyrics read from the fixtures in `tests/artwork_lyrics/fixtures`.

use std::borrow::Cow;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::thread;

use attic_core::records::LocalLyricsCheck;
use attic_library::artwork::{Cover, CoverCache};
use attic_library::lyrics_files::{
    EmbeddedLyrics, LyricsFileError, MAX_SIDECAR_BYTES, embedded_lyrics, find_sidecar, is_synced,
    is_unchanged, local_lyrics_check, needs_read, read_local, read_sidecar, sylt_to_lrc, uslt_text,
};
use lofty::TextEncoding;
use lofty::config::{ParseOptions, WriteOptions};
use lofty::file::AudioFile;
use lofty::id3::v2::{BinaryFrame, Frame, FrameId, UnsynchronizedTextFrame};
use lofty::mpeg::MpegFile;

const MP3_LYRICS: &str = "Morning window\nTea cups on the sill";
const M4A_LYRICS: &str = "[00:00.50]First bell\n[00:01.20]Second bell";
const FLAC_LYRICS: &str = "Quiet street after rain";
const OPUS_LYRICS: &str = "Opus words";

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/artwork_lyrics/fixtures")
        .join(name)
}

fn copy_fixture(name: &str, dir: &Path) -> PathBuf {
    let target = dir.join(name);
    fs::copy(fixture(name), &target).expect("copy fixture");
    target
}

/// ffmpeg writes the cover but not ID3 USLT or SYLT frames; lofty writes those into a test copy.
fn add_id3_lyrics(path: &Path, uslt: Option<&str>, sylt: Option<Vec<u8>>) {
    let options = ParseOptions::new().read_properties(false);
    let mut file = File::open(path).expect("open mp3");
    let mut mpeg = MpegFile::read_from(&mut file, options).expect("read mp3");
    let mut tag = mpeg.id3v2().cloned().unwrap_or_default();
    if let Some(text) = uslt {
        tag.insert(Frame::UnsynchronizedText(UnsynchronizedTextFrame::new(
            TextEncoding::UTF8,
            *b"eng",
            "",
            text.to_owned(),
        )));
    }
    if let Some(body) = sylt {
        tag.insert(Frame::Binary(BinaryFrame::new(
            FrameId::Valid(Cow::Borrowed("SYLT")),
            body,
        )));
    }
    mpeg.set_id3v2(tag);
    mpeg.save_to_path(path, WriteOptions::new())
        .expect("write mp3 tags");
}

fn sylt_body(entries: &[(&str, u32)]) -> Vec<u8> {
    let mut body = vec![0, b'e', b'n', b'g', 2, 1, 0];
    for (words, ms) in entries {
        body.extend_from_slice(words.as_bytes());
        body.push(0);
        body.extend_from_slice(&ms.to_be_bytes());
    }
    body
}

fn modified_sec(path: &Path) -> i64 {
    fs::metadata(path)
        .unwrap()
        .modified()
        .unwrap()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

fn assert_cover(cover: &Cover, longest: u32) {
    assert!(cover.longest_side() <= longest);
    assert_eq!(
        cover.pixels.len(),
        cover.width as usize * cover.height as usize * 4
    );
    assert!(cover.width > 0 && cover.height > 0);
}

#[test]
fn embedded_cover_is_downscaled_to_the_long_side() {
    let cache = tempfile::tempdir().unwrap();
    let path = fixture("mp3_cover.mp3");
    let cache = CoverCache::new(cache.path());
    let cover = cache
        .cover(&path, modified_sec(&path), 64)
        .unwrap()
        .expect("an embedded cover");
    assert_eq!((cover.width, cover.height), (64, 48));
    assert_cover(&cover, 64);
}

#[test]
fn a_large_request_never_upscales() {
    let dir = tempfile::tempdir().unwrap();
    let path = fixture("mp3_cover.mp3");
    let cover = CoverCache::new(dir.path())
        .cover(&path, modified_sec(&path), 640)
        .unwrap()
        .expect("an embedded cover");
    assert_eq!((cover.width, cover.height), (160, 120));
}

#[test]
fn sidecar_cover_is_found_beside_the_song() {
    let cache = tempfile::tempdir().unwrap();
    let path = fixture("flac_lyrics.flac");
    let cover = CoverCache::new(cache.path())
        .cover(&path, modified_sec(&path), 320)
        .unwrap()
        .expect("a cover.jpg sidecar");
    assert_cover(&cover, 320);
}

#[test]
fn a_song_without_a_cover_has_none_twice() {
    let dir = tempfile::tempdir().unwrap();
    let path = copy_fixture("plain.mp3", dir.path());
    let cache = CoverCache::new(dir.path().join("cache"));
    assert!(
        cache
            .cover(&path, modified_sec(&path), 160)
            .unwrap()
            .is_none()
    );
    assert!(
        cache
            .cover(&path, modified_sec(&path), 160)
            .unwrap()
            .is_none()
    );
}

#[test]
fn an_unreadable_sidecar_is_ignored() {
    let dir = tempfile::tempdir().unwrap();
    let path = fixture("broken/track.mp3");
    let cover = CoverCache::new(dir.path())
        .cover(&path, modified_sec(&path), 160)
        .unwrap();
    assert!(cover.is_none());
}

#[test]
fn sidecar_names_are_case_insensitive() {
    let dir = tempfile::tempdir().unwrap();
    let path = fixture("sidecar_names/quiet.mp3");
    let cover = CoverCache::new(dir.path())
        .cover(&path, modified_sec(&path), 160)
        .unwrap()
        .expect("FRONT.WEBP or folder.PNG");
    assert_cover(&cover, 160);
}

#[test]
fn cache_is_used_for_the_same_source_and_size() {
    let dir = tempfile::tempdir().unwrap();
    let path = copy_fixture("mp3_cover.mp3", dir.path());
    let cache = CoverCache::new(dir.path().join("cache"));
    let first = cache.cover(&path, 1234, 64).unwrap().unwrap();
    // The file changes, but the caller reports the same modification time and size: a cache hit.
    let length = fs::metadata(&path).unwrap().len() as usize;
    let mut file = File::options()
        .write(true)
        .truncate(true)
        .open(&path)
        .unwrap();
    file.write_all(&vec![b'x'; length]).unwrap();
    drop(file);
    let second = cache.cover(&path, 1234, 64).unwrap().unwrap();
    assert_eq!(first, second);
    // A different size needs a new decode of the new (broken) source and finds no cover.
    assert!(cache.cover(&path, 1234, 96).unwrap().is_none());
}

#[test]
fn concurrent_readers_share_one_cache() {
    let dir = tempfile::tempdir().unwrap();
    let path = fixture("mp3_cover.mp3");
    let modified = modified_sec(&path);
    let cache = CoverCache::new(dir.path().join("cache"));
    let handles: Vec<_> = (0..8)
        .map(|_| {
            let cache = cache.clone();
            let path = path.clone();
            thread::spawn(move || cache.cover(&path, modified, 160).unwrap())
        })
        .collect();
    let covers: Vec<_> = handles
        .into_iter()
        .map(|handle| handle.join().unwrap())
        .collect();
    assert!(covers.iter().all(|cover| cover.is_some()));
    assert!(covers.iter().all(|cover| cover == &covers[0]));
}

#[test]
fn album_cover_tries_each_song_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let first = raw_track("plain.mp3");
    let second = raw_track("mp3_cover.mp3");
    let tracks = [first, second];
    let cover = CoverCache::new(dir.path())
        .album_cover(&tracks, 160)
        .unwrap()
        .expect("the second song has art");
    assert_cover(&cover, 160);
}

fn raw_track(name: &str) -> attic_core::RawTrack {
    attic_core::RawTrack {
        media_id: 1,
        display_name: name.into(),
        relative_path: "Music/".into(),
        title: None,
        artist: None,
        album: None,
        cd_track_number: None,
        duration_ms: 300,
        year: None,
        date_added_sec: 0,
        volume: "v".into(),
        album_artist: None,
        composer: None,
        genre: None,
        path: fixture(name),
        modified_sec: modified_sec(&fixture(name)),
        size_bytes: fs::metadata(fixture(name)).unwrap().len(),
    }
}

#[test]
fn plain_uslt_from_an_mp3() {
    let dir = tempfile::tempdir().unwrap();
    let path = copy_fixture("mp3_cover.mp3", dir.path());
    add_id3_lyrics(&path, Some(MP3_LYRICS), None);
    assert_eq!(
        embedded_lyrics(&path).unwrap(),
        EmbeddedLyrics {
            synced: None,
            plain: Some(MP3_LYRICS.into()),
        }
    );
}

#[test]
fn an_lrc_document_inside_uslt_is_synced() {
    let dir = tempfile::tempdir().unwrap();
    let path = copy_fixture("mp3_cover.mp3", dir.path());
    let lrc = "[ar:Made up]\n[00:01.00]First line\n[00:02.50]Second line";
    add_id3_lyrics(&path, Some(lrc), None);
    let lyrics = embedded_lyrics(&path).unwrap();
    assert!(lyrics.plain.is_none());
    let synced = lyrics.synced.expect("synced lyrics");
    assert!(is_synced(&synced));
    assert!(synced.contains("[00:01.00]First line"));
}

#[test]
fn sylt_becomes_lrc_and_beats_a_plain_uslt() {
    let dir = tempfile::tempdir().unwrap();
    let path = copy_fixture("mp3_cover.mp3", dir.path());
    add_id3_lyrics(
        &path,
        Some("Plain words"),
        Some(sylt_body(&[
            ("Hello", 1000),
            ("\nworld", 2500),
            (" again", 3000),
        ])),
    );
    assert_eq!(
        embedded_lyrics(&path).unwrap(),
        EmbeddedLyrics {
            synced: Some("[00:01.000]Hello\n[00:02.500]world again".into()),
            plain: Some("Plain words".into()),
        }
    );
}

#[test]
fn sylt_entries_without_breaks_get_a_line_each() {
    let body = sylt_body(&[("One", 100), ("Two", 1000)]);
    assert_eq!(
        sylt_to_lrc(&body).as_deref(),
        Some("[00:00.100]One\n[00:01.000]Two")
    );
    let mut frames = body.clone();
    frames[4] = 1; // MPEG frame timestamps can't be converted.
    assert_eq!(sylt_to_lrc(&frames), None);
    assert_eq!(sylt_to_lrc(&[]), None);
    assert_eq!(sylt_to_lrc(&[0, 0]), None);
}

#[test]
fn raw_uslt_bodies_are_decoded() {
    let mut body = vec![3, b'e', b'n', b'g'];
    body.push(0); // empty description
    body.extend_from_slice(M4A_LYRICS.as_bytes());
    assert_eq!(uslt_text(&body).as_deref(), Some(M4A_LYRICS));
    assert_eq!(uslt_text(&body[..3]), None);
}

#[test]
fn lyrics_in_an_m4a_are_synced() {
    let path = fixture("m4a_cover_lyr.m4a");
    let lyrics = embedded_lyrics(&path).unwrap();
    assert!(lyrics.plain.is_none());
    assert_eq!(lyrics.synced.as_deref(), Some(M4A_LYRICS));
    assert!(is_synced(M4A_LYRICS));
}

#[test]
fn lyrics_in_an_m4a_with_moov_at_the_end() {
    assert_eq!(
        embedded_lyrics(&fixture("m4a_moov_last.m4a")).unwrap(),
        EmbeddedLyrics {
            synced: Some(M4A_LYRICS.into()),
            plain: None,
        }
    );
}

#[test]
fn lyrics_comment_in_a_flac() {
    assert_eq!(
        embedded_lyrics(&fixture("flac_lyrics.flac")).unwrap(),
        EmbeddedLyrics {
            synced: None,
            plain: Some(FLAC_LYRICS.into()),
        }
    );
}

#[test]
fn lyrics_comment_in_ogg_opus() {
    assert_eq!(
        embedded_lyrics(&fixture("lyrics.opus")).unwrap(),
        EmbeddedLyrics {
            synced: None,
            plain: Some(OPUS_LYRICS.into()),
        }
    );
}

#[test]
fn a_song_without_lyrics_has_none() {
    assert_eq!(
        embedded_lyrics(&fixture("plain.mp3")).unwrap(),
        EmbeddedLyrics::NONE
    );
    assert!(EmbeddedLyrics::NONE.is_empty());
}

#[test]
fn a_missing_lrc_file_is_not_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let path = copy_fixture("plain.mp3", dir.path());
    assert_eq!(find_sidecar(&path), None);
    let check = local_lyrics_check("k", &path).unwrap();
    assert_eq!(check.sidecar_modified_sec, None);
    assert_eq!(check.audio_modified_sec, modified_sec(&path));
    assert!(needs_read(None, &check));
    assert!(!needs_read(Some(&check), &check));
}

#[test]
fn an_lrc_beside_the_song_is_read_and_checked() {
    let path = fixture("sidecar.mp3");
    let sidecar = find_sidecar(&path).expect("sidecar.lrc");
    assert_eq!(sidecar.file_name().unwrap(), "sidecar.lrc");
    let text = read_sidecar(&sidecar).unwrap().unwrap();
    assert!(text.contains("[00:00.40]Morning window"));
    assert!(is_synced(&text));

    let read = read_local("k", &path).unwrap();
    assert_eq!(read.sidecar.as_deref(), Some(text.as_str()));
    assert_eq!(read.check.track_key, "k");
    assert_eq!(
        read.check.sidecar_modified_sec,
        Some(modified_sec(&sidecar))
    );

    let saved = read.check.clone();
    assert!(!needs_read(Some(&saved), &read.check));
    let retagged = LocalLyricsCheck {
        audio_modified_sec: saved.audio_modified_sec + 1,
        ..saved.clone()
    };
    assert!(needs_read(Some(&saved), &retagged));
    let no_sidecar = LocalLyricsCheck {
        sidecar_modified_sec: None,
        ..saved.clone()
    };
    assert!(needs_read(Some(&saved), &no_sidecar));
    assert!(is_unchanged(&saved, &read.check));
}

#[test]
fn old_lrc_files_are_decoded_as_windows_1252() {
    let dir = tempfile::tempdir().unwrap();
    let sidecar = dir.path().join("plain.lrc");
    let mut bytes = b"[00:01.00]".to_vec();
    bytes.extend_from_slice(&[0x93, b'C', b'a', b'f', b'e', 0x94]);
    fs::write(&sidecar, bytes).unwrap();
    let text = read_sidecar(&sidecar).unwrap().unwrap();
    assert_eq!(text, "[00:01.00]\u{201c}Cafe\u{201d}");
}

#[test]
fn a_huge_lrc_file_is_truncated() {
    let dir = tempfile::tempdir().unwrap();
    let sidecar = dir.path().join("huge.lrc");
    let mut file = File::create(&sidecar).unwrap();
    file.write_all(&vec![b'a'; MAX_SIDECAR_BYTES + 10]).unwrap();
    drop(file);
    assert_eq!(
        read_sidecar(&sidecar).unwrap().unwrap().len(),
        MAX_SIDECAR_BYTES
    );
}

#[test]
fn an_unreadable_sidecar_reports_a_path_error() {
    let error = read_sidecar(&fixture("no-such-file.lrc")).unwrap_err();
    assert!(matches!(error, LyricsFileError::Read { .. }));
}

#[test]
fn only_a_leading_stamp_counts_as_synced() {
    assert!(is_synced("[ar:Made up]\n[00:01.00]words"));
    assert!(!is_synced("[Chorus]\nwords"));
    assert!(!is_synced("[ar:Made up]\n[ti:Fixture]"));
    assert!(!is_synced("words at [00:01.00]"));
    assert!(!is_synced("[0:1.00]words"));
}
