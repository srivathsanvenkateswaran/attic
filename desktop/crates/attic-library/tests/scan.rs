use std::fs;
use std::fs::FileTimes;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use attic_library::roots::Roots;
use attic_library::scan::{ScanProgress, attributes_of, scan, scan_silent, skipped_by_name};
use tempfile::TempDir;

const NAMES: [&str; 6] = [
    "01 Sine.mp3",
    "02 Sine.m4a",
    "03 Sine.flac",
    "04 Sine.ogg",
    "05 Sine.opus",
    "06 Sine.wav",
];

fn fixture_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/Music")
}

fn roots_for(path: &Path) -> Roots {
    let mut roots = Roots::new();
    roots.add(path).unwrap();
    roots
}

#[test]
fn windows_system_folders_and_online_only_files_are_recognised_by_their_flags() {
    for name in ["$RECYCLE.BIN", "System Volume Information", ".hidden"] {
        assert!(skipped_by_name(name), "{name}");
    }
    assert!(!skipped_by_name("Music"));
    assert!(!skipped_by_name("My Album"));

    let system = attributes_of(0x2 | 0x4);
    assert!(system.hidden_or_system);
    assert!(!system.online_only);
    let online = attributes_of(0x400000);
    assert!(online.online_only);
    assert!(!online.hidden_or_system);
    let recall_on_open = attributes_of(0x40000);
    assert!(recall_on_open.online_only);
    assert!(!recall_on_open.hidden_or_system);
    let both = attributes_of(0x400000 | 0x40000);
    assert!(both.online_only);
    let plain = attributes_of(0);
    assert!(!plain.hidden_or_system);
    assert!(!plain.online_only);
}

#[test]
fn builds_tracks_keys_and_replay_gain_from_the_fixtures() {
    let temp = TempDir::new().unwrap();
    let roots = roots_for(&fixture_root());
    let started = Instant::now();
    let result = scan(&roots, &temp.path().join("cache"), |_| {}).unwrap();
    let elapsed = started.elapsed();

    assert_eq!(result.stats.files_seen, 6);
    assert_eq!(result.stats.tags_read, 6);
    assert_eq!(result.tracks.len(), 6);
    println!(
        "first scan of {} fixtures took {elapsed:?} ({:.0} files/s)",
        result.stats.files_seen,
        result.stats.files_seen as f64 / elapsed.as_secs_f64()
    );

    let first = &result.tracks[0];
    assert_eq!(first.media_id, 0);
    assert_eq!(first.volume, roots.list()[0].volume);
    assert!(first.path.starts_with(fixture_root()));
    assert!(first.size_bytes > 0);
    assert!(first.date_added_sec > 0);
    assert!(first.modified_sec > 0);
    assert_eq!(first.duration_ms, 1152);
    assert!(first.path.is_absolute());

    let mut keys: Vec<String> = result
        .tracks
        .iter()
        .map(|track| format!("{}{}", track.relative_path, track.display_name))
        .collect();
    keys.sort();
    assert_eq!(
        keys,
        vec![
            "Music/Artist/Album/01 Sine.mp3",
            "Music/Artist/Album/02 Sine.m4a",
            "Music/Artist/Album/03 Sine.flac",
            "Music/Artist/Album/04 Sine.ogg",
            "Music/Artist/Album/05 Sine.opus",
            "Music/Artist/Album/06 Sine.wav",
        ]
    );
    assert!(
        result
            .tracks
            .iter()
            .all(|track| track.relative_path == "Music/Artist/Album/")
    );

    let mut gain_keys: Vec<String> = result.replay_gain.keys().cloned().collect();
    gain_keys.sort();
    assert_eq!(
        gain_keys,
        vec![
            "Music/Artist/Album/01 Sine.mp3",
            "Music/Artist/Album/03 Sine.flac",
            "Music/Artist/Album/04 Sine.ogg",
            "Music/Artist/Album/05 Sine.opus",
        ]
    );
    assert_eq!(
        result.replay_gain["Music/Artist/Album/01 Sine.mp3"].track_gain_db,
        Some(-6.48)
    );
}

#[test]
#[cfg(unix)]
fn reports_a_folder_the_system_refuses_to_list() {
    use std::os::unix::fs::PermissionsExt;

    let temp = TempDir::new().unwrap();
    let denied = temp.path().join("Downloads");
    fs::create_dir(&denied).unwrap();
    fs::set_permissions(&denied, fs::Permissions::from_mode(0o000)).unwrap();
    assert!(
        fs::read_dir(&denied).is_err(),
        "the folder must be unreadable"
    );

    let roots = roots_for(&denied);
    let result = scan_silent(&roots, &temp.path().join("cache")).unwrap();
    fs::set_permissions(&denied, fs::Permissions::from_mode(0o755)).unwrap();

    assert_eq!(result.denied.len(), 1);
    assert_eq!(result.denied[0].path, denied.canonicalize().unwrap());
    assert!(result.tracks.is_empty());
}

#[test]
fn skips_hidden_excluded_and_non_audio_files() {
    let temp = TempDir::new().unwrap();
    let result = scan_silent(&roots_for(&fixture_root()), &temp.path().join("cache")).unwrap();
    let names: Vec<&str> = result
        .tracks
        .iter()
        .map(|track| track.display_name.as_str())
        .collect();
    assert_eq!(names.len(), 6);
    assert!(names.iter().all(|name| *name != "Secret.mp3"));
    assert!(names.iter().all(|name| *name != "Bell.mp3"));
    assert!(names.iter().all(|name| !name.ends_with(".txt")));
    assert_eq!(result.stats.skipped, 0);
}

#[test]
fn a_rescan_only_reads_files_that_changed() {
    let temp = TempDir::new().unwrap();
    let root = temp.path().join("Music");
    fs::create_dir_all(&root).unwrap();
    for name in NAMES {
        fs::copy(
            fixture_root().join("Artist/Album").join(name),
            root.join(name),
        )
        .unwrap();
    }
    let cache = temp.path().join("cache");
    let roots = roots_for(&root);
    let mut progress: Vec<ScanProgress> = Vec::new();
    let first = scan(&roots, &cache, |update| progress.push(update)).unwrap();
    assert_eq!(progress.last().unwrap().files_seen, 6);
    assert_eq!(progress.last().unwrap().tags_read, 6);

    let unchanged = scan(&roots, &cache, |_| {}).unwrap();
    assert_eq!(unchanged.stats.tags_read, 0);
    assert_eq!(unchanged.tracks, first.tracks);
    assert_eq!(unchanged.replay_gain, first.replay_gain);

    let path = root.join("01 Sine.mp3");
    let file = fs::File::options().write(true).open(&path).unwrap();
    file.set_times(FileTimes::new().set_modified(SystemTime::now() + Duration::from_secs(3600)))
        .unwrap();
    drop(file);

    let touched = scan(&roots, &cache, |_| {}).unwrap();
    assert_eq!(touched.stats.tags_read, 1);
    assert_eq!(touched.stats.files_seen, 6);
    assert!(touched.tracks[0].modified_sec > first.tracks[0].modified_sec);
    assert_eq!(touched.tracks[0].title, first.tracks[0].title);
}

#[test]
#[cfg(unix)]
fn follows_an_album_symlink_and_keys_it_by_the_link_name() {
    let temp = TempDir::new().unwrap();
    let music = temp.path().join("Music");
    let album = temp.path().join("Elsewhere");
    fs::create_dir_all(&music).unwrap();
    fs::create_dir_all(&album).unwrap();
    fs::copy(
        fixture_root().join("Artist/Album/01 Sine.mp3"),
        album.join("01 Sine.mp3"),
    )
    .unwrap();
    std::os::unix::fs::symlink(&album, music.join("Linked Album")).unwrap();

    let result = scan_silent(&roots_for(&music), &temp.path().join("cache")).unwrap();
    assert_eq!(result.tracks.len(), 1);
    assert_eq!(
        format!(
            "{}{}",
            result.tracks[0].relative_path, result.tracks[0].display_name
        ),
        "Music/Linked Album/01 Sine.mp3"
    );
}

#[test]
fn scans_each_added_folder_under_its_own_name() {
    let temp = TempDir::new().unwrap();
    let offline = temp.path().join("Offline");
    fs::create_dir_all(&offline).unwrap();
    fs::copy(
        fixture_root().join("Artist/Album/03 Sine.flac"),
        offline.join("Copie.flac"),
    )
    .unwrap();

    let mut roots = Roots::new();
    roots.add(&fixture_root()).unwrap();
    roots.add(&offline).unwrap();
    let result = scan_silent(&roots, &temp.path().join("cache")).unwrap();
    assert_eq!(result.tracks.len(), 7);

    let copied = result
        .tracks
        .iter()
        .find(|track| track.display_name == "Copie.flac")
        .unwrap();
    let from_fixture = result
        .tracks
        .iter()
        .find(|track| track.display_name == "03 Sine.flac")
        .expect("a track from the first folder");
    assert_eq!(copied.relative_path, "Offline/");
    assert_eq!(copied.volume, roots.list()[1].volume);
    assert_eq!(from_fixture.volume, roots.list()[0].volume);
    assert_ne!(copied.volume, from_fixture.volume);
}
