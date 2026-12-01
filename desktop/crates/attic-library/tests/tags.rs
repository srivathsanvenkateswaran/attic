//! Tag reading on the generated fixtures, one file per format Attic plays.

use std::fs;
use std::path::{Path, PathBuf};

use attic_library::tags::{ReplayGainTags, read_file};
use tempfile::TempDir;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/Music/Artist/Album")
        .join(name)
}

fn assert_common(path: &Path) {
    let tags = read_file(path).unwrap();
    assert_eq!(
        tags.title.as_deref(),
        Some("Fixture Song"),
        "{}",
        path.display()
    );
    assert_eq!(tags.artist.as_deref(), Some("Fixture Artist"));
    assert_eq!(tags.album.as_deref(), Some("Fixture Album"));
    assert_eq!(tags.genre.as_deref(), Some("Fixture Genre"));
    assert_eq!(tags.cd_track_number.as_deref(), Some("3/12"));
    assert_eq!(tags.year, Some(2024));
    assert!(
        (900..1200).contains(&tags.duration_ms),
        "{}",
        tags.duration_ms
    );
}

fn assert_replay_gain(tags: &ReplayGainTags) {
    assert_eq!(tags.track_gain_db, Some(-6.48));
    assert_eq!(tags.track_peak, Some(0.988312));
    assert_eq!(tags.album_gain_db, Some(-7.1));
    assert_eq!(tags.album_peak, Some(0.95));
}

#[test]
fn reads_mp3_flac_ogg_and_opus_tags() {
    for name in ["01 Sine.mp3", "03 Sine.flac", "04 Sine.ogg", "05 Sine.opus"] {
        let path = fixture(name);
        assert_common(&path);
        let tags = read_file(&path).unwrap();
        assert_eq!(tags.album_artist.as_deref(), Some("Fixture Album Artist"));
        assert_eq!(tags.composer.as_deref(), Some("Fixture Composer"));
        assert_replay_gain(&tags.replay_gain);
    }
}

#[test]
fn reads_m4a_tags() {
    let path = fixture("02 Sine.m4a");
    assert_common(&path);
    let tags = read_file(&path).unwrap();
    assert_eq!(tags.album_artist.as_deref(), Some("Fixture Album Artist"));
    assert_eq!(tags.composer.as_deref(), Some("Fixture Composer"));
    // ffmpeg writes either standard atoms or freeform ReplayGain atoms, not both; this file keeps
    // the standard atoms so the common tags are readable.
    assert!(tags.replay_gain.is_empty());
}

#[test]
fn reads_wav_info_tags() {
    let path = fixture("06 Sine.wav");
    assert_common(&path);
    let tags = read_file(&path).unwrap();
    // RIFF INFO has no album-artist, composer or ReplayGain fields.
    assert_eq!(tags.album_artist, None);
    assert_eq!(tags.composer, None);
    assert!(tags.replay_gain.is_empty());
}

#[test]
fn a_bad_file_is_an_error_not_a_panic() {
    let temp = TempDir::new().unwrap();
    let path = temp.path().join("broken.mp3");
    fs::write(&path, b"this is not audio").unwrap();
    assert!(read_file(&path).is_err());
}
