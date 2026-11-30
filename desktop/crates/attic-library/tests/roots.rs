use std::fs;

use attic_library::roots::{Roots, RootsError};
use tempfile::TempDir;

#[test]
fn adds_removes_and_lists_folders() {
    let temp = TempDir::new().unwrap();
    let music = temp.path().join("Music");
    let downloads = temp.path().join("Download");
    fs::create_dir_all(&music).unwrap();
    fs::create_dir_all(&downloads).unwrap();

    let mut roots = Roots::new();
    assert!(roots.list().is_empty());
    let first = roots.add(&music).unwrap().clone();
    let second = roots.add(&downloads).unwrap().clone();

    assert_eq!(
        roots
            .list()
            .iter()
            .map(|root| &root.path)
            .collect::<Vec<_>>(),
        vec![
            &dunce::canonicalize(&music).unwrap(),
            &dunce::canonicalize(&downloads).unwrap()
        ]
    );
    assert_eq!(first.path, dunce::canonicalize(&music).unwrap());
    assert_ne!(first.volume, second.volume);
    assert!(first.volume.starts_with("vol_"));

    let removed = roots.remove(&music).unwrap();
    assert_eq!(removed, first);
    assert_eq!(roots.list(), std::slice::from_ref(&second));
    assert!(matches!(roots.remove(&music), Err(RootsError::NotAdded(_))));
}

#[test]
fn rejects_overlapping_and_missing_folders() {
    let temp = TempDir::new().unwrap();
    let music = temp.path().join("Music");
    let child = music.join("Artist");
    fs::create_dir_all(&child).unwrap();

    let mut roots = Roots::new();
    roots.add(&music).unwrap();

    assert!(matches!(
        roots.add(&child),
        Err(RootsError::InsideExisting(_, _))
    ));
    assert!(matches!(
        roots.add(temp.path()),
        Err(RootsError::ContainsExisting(_, _))
    ));
    assert!(matches!(roots.add(&music), Err(RootsError::Duplicate(_))));
    assert!(matches!(
        roots.add(&temp.path().join("Missing")),
        Err(RootsError::NotFound(_))
    ));
    let file = temp.path().join("song.mp3");
    fs::write(&file, b"not a folder").unwrap();
    assert!(matches!(
        roots.add(&file),
        Err(RootsError::NotADirectory(_))
    ));
    assert_eq!(roots.list().len(), 1);
}

#[test]
fn loading_roots_simplifies_windows_paths_but_keeps_their_ids() {
    let temp = TempDir::new().unwrap();
    let config = temp.path().join("config");
    fs::create_dir_all(&config).unwrap();
    fs::write(
        config.join("roots.json"),
        r#"[{"path":"\\\\?\\D:\\Music","volume":"vol_123456789abc"},{"path":"\\\\?\\UNC\\server\\share\\Offline","volume":"vol_abcdef123456"}]"#,
    )
    .unwrap();

    let loaded = Roots::load(&config).unwrap();
    assert_eq!(loaded.list()[0].path, std::path::PathBuf::from(r"D:\Music"));
    assert_eq!(loaded.list()[0].volume, "vol_123456789abc");
    assert_eq!(
        loaded.list()[1].path,
        std::path::PathBuf::from(r"\\server\share\Offline")
    );
    assert_eq!(loaded.list()[1].volume, "vol_abcdef123456");
}

#[test]
fn saves_and_reloads_paths_and_ids() {
    let temp = TempDir::new().unwrap();
    let music = temp.path().join("Music");
    fs::create_dir_all(&music).unwrap();

    let mut roots = Roots::new();
    roots.add(&music).unwrap();
    let config = temp.path().join("config");
    roots.save(&config).unwrap();

    let loaded = Roots::load(&config).unwrap();
    assert_eq!(loaded.list(), roots.list());

    let removed = loaded.list()[0].clone();
    let mut again = Roots::new();
    assert_eq!(again.add(&music).unwrap().volume, removed.volume);

    let empty = temp.path().join("empty-config");
    assert!(Roots::load(&empty).unwrap().list().is_empty());
}
