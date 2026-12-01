use std::fs;
use std::time::Duration;

use attic_library::roots::Roots;
use attic_library::watch::{FolderWatcher, relevant_path};
use crossbeam_channel::unbounded;
use notify::event::{EventKind, ModifyKind, RemoveKind, RenameMode};
use tempfile::TempDir;

#[test]
fn sends_one_rescan_after_audio_cover_or_lyrics_change() {
    let temp = TempDir::new().unwrap();
    let music = temp.path().join("Music");
    fs::create_dir_all(&music).unwrap();
    let mut roots = Roots::new();
    roots.add(&music).unwrap();

    let (rescan_tx, rescan_rx) = unbounded();
    let watcher = FolderWatcher::start(&roots, rescan_tx).unwrap();

    fs::write(music.join("notes.txt"), b"hello").unwrap();
    assert!(
        rescan_rx.recv_timeout(Duration::from_millis(600)).is_err(),
        "a text file should not start a rescan"
    );

    for index in 0..3 {
        fs::write(music.join(format!("song{index}.mp3")), b"audio").unwrap();
    }
    rescan_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("a rescan after new audio files");
    assert!(
        rescan_rx.recv_timeout(Duration::from_millis(400)).is_err(),
        "a burst should send just one rescan"
    );

    fs::write(music.join("cover.jpg"), b"cover").unwrap();
    rescan_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("a rescan after a cover image");

    fs::write(music.join("song.lrc"), b"[00:00.00]hello").unwrap();
    rescan_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("a rescan after a lyrics file");

    drop(watcher);
}

#[test]
fn a_deleted_folder_still_counts_as_a_relevant_change() {
    let removed = std::path::Path::new("/music/Artist/Album");
    assert!(relevant_path(removed, &EventKind::Remove(RemoveKind::Any)));
    assert!(relevant_path(
        removed,
        &EventKind::Modify(ModifyKind::Name(RenameMode::From))
    ));
    assert!(relevant_path(
        removed,
        &EventKind::Modify(ModifyKind::Name(RenameMode::To))
    ));
    assert!(!relevant_path(
        std::path::Path::new("/music/notes.txt"),
        &EventKind::Modify(ModifyKind::Name(RenameMode::From))
    ));
}

#[test]
fn ignoring_non_audio_files_does_not_delay_a_later_scan() {
    let temp = TempDir::new().unwrap();
    let music = temp.path().join("Music");
    fs::create_dir_all(music.join("Ringtones")).unwrap();
    let mut roots = Roots::new();
    roots.add(&music).unwrap();

    let (rescan_tx, rescan_rx) = unbounded();
    let watcher = FolderWatcher::start(&roots, rescan_tx).unwrap();

    fs::write(music.join("Ringtones/Bell.mp3"), b"ring").unwrap();
    assert!(rescan_rx.recv_timeout(Duration::from_millis(600)).is_err());

    fs::write(music.join("Song.flac"), b"audio").unwrap();
    rescan_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("a rescan after a song");
    drop(watcher);
}
