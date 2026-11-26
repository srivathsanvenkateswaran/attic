//! Restore planning (RestorePlanner.kt) and the song matcher it uses.
//!
//! A merge never deletes. Duplicates are recognised by key, so restoring the same file twice adds
//! nothing the second time: a favourite by song, a playlist by name ignoring case and surrounding
//! spaces, a listen by song and start time, a play-count row by song, lyrics and languages by song,
//! the queue only when there is none, curves by song or album and presets by name.

use std::collections::{BTreeSet, HashMap};

use crate::records::{
    EQ_SCOPE_ALBUM, EQ_SCOPE_SONG, EqPreset, EqSetting, History, Liked, ListeningEvent, Lyrics,
    Playlist, SavedQueue, SongLanguage,
};

use super::model::{Backup, BackupEqualiser, BackupInterests, Interests};

/// The source of a language chosen by the user, rather than read from a labels file.
pub const SOURCE_MANUAL: &str = "manual";

/// What is on this device already, as far as a restore needs to know.
#[derive(Debug, Clone, Default)]
pub struct ExistingData {
    pub liked_keys: BTreeSet<String>,
    pub playlists: Vec<ExistingPlaylist>,
    pub history: HashMap<String, History>,
    /// Each listen as [`listen_id`].
    pub listen_ids: BTreeSet<String>,
    /// Songs with lyrics found. A checked miss doesn't count, so restored lyrics replace it.
    pub lyrics_found_keys: BTreeSet<String>,
    /// Song key to the language's source, `manual` or `imported`.
    pub language_sources: HashMap<String, String>,
    pub has_saved_queue: bool,
    /// Songs and albums with a curve of their own, as (scope, key).
    pub equaliser_targets: BTreeSet<(String, String)>,
    /// Names of the user's own presets.
    pub equaliser_preset_names: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExistingPlaylist {
    pub id: i64,
    pub name: String,
    pub keys: Vec<String>,
}

/// A playlist the restore creates, with its songs in order.
#[derive(Debug, Clone, PartialEq)]
pub struct NewPlaylist {
    pub entity: Playlist,
    pub keys: Vec<String>,
}

/// What a restore added, for the message afterwards.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RestoreReport {
    pub likes_added: i32,
    pub playlists_added: i32,
    /// Playlists that already existed here by the same name and gained songs.
    pub playlists_merged: i32,
    pub listens_added: i32,
    pub lyrics_added: i32,
    /// Songs the backup mentions that are in this device's library, by path or by file name.
    pub songs_matched: i32,
    /// Songs the backup mentions that aren't here. Their rows are kept and come back with the files.
    pub songs_missing: i32,
    /// The backup's mood-mix picks were taken, because this device had none.
    pub interests_added: bool,
}

/// Every row a restore writes. Nothing here deletes.
#[derive(Debug, Clone, Default)]
pub struct RestorePlan {
    pub likes: Vec<Liked>,
    pub new_playlists: Vec<NewPlaylist>,
    /// Existing playlist ID to the songs appended to its end.
    pub playlist_additions: HashMap<i64, Vec<String>>,
    /// Inserted or replaced whole: a merged row carries the larger of each value.
    pub history: Vec<History>,
    pub listens: Vec<ListeningEvent>,
    pub lyrics: Vec<Lyrics>,
    pub languages: Vec<SongLanguage>,
    pub queue: Option<SavedQueue>,
    /// Curves for songs and albums that have none here.
    pub equaliser: Vec<EqSetting>,
    pub equaliser_presets: Vec<EqPreset>,
    pub report: RestoreReport,
}

/// Merges a backup into what is here without removing anything.
pub fn plan(
    backup: &Backup,
    existing: &ExistingData,
    library_keys: &BTreeSet<String>,
) -> RestorePlan {
    let songs = backup.songs();
    let matches = match_songs(&songs, library_keys);
    let key = |song: &str| -> String {
        matches
            .get(song)
            .cloned()
            .unwrap_or_else(|| song.to_owned())
    };

    let mut likes: OrderedMap<String, Liked> = OrderedMap::new();
    for like in &backup.likes {
        let song = key(&like.song);
        if existing.liked_keys.contains(&song) {
            continue;
        }
        // A song liked twice in the file keeps the earlier time.
        match likes.get(&song) {
            Some(earlier) if like.liked_at >= earlier.liked_at => {}
            _ => likes.insert(
                song.clone(),
                Liked {
                    track_key: song,
                    liked_at: like.liked_at,
                },
            ),
        }
    }

    // Playlists: merge by name into one here, or into one this restore already created.
    let mut by_name: HashMap<String, Target> = HashMap::new();
    for playlist in &existing.playlists {
        by_name
            .entry(normalise(&playlist.name))
            .or_insert_with(|| Target::Existing {
                id: playlist.id,
                keys: playlist.keys.iter().cloned().collect(),
            });
    }
    let mut created: Vec<CreatedPlaylist> = Vec::new();
    let mut additions: OrderedMap<i64, Vec<String>> = OrderedMap::new();
    for playlist in &backup.playlists {
        let name = playlist.name.trim();
        if name.is_empty() {
            continue;
        }
        let mapped: Vec<String> = playlist.songs.iter().map(|song| key(song)).collect();
        let normalised = normalise(name);
        if let Some(target) = by_name.get_mut(&normalised) {
            match target {
                Target::Created(index) => add_all(&mut created[*index].keys, mapped),
                Target::Existing { id, keys } => {
                    for song in mapped {
                        if keys.insert(song.clone()) {
                            match additions.get_mut(id) {
                                Some(values) => values.push(song),
                                None => additions.insert(*id, vec![song]),
                            }
                        }
                    }
                }
            }
        } else {
            let index = created.len();
            created.push(CreatedPlaylist {
                entity: Playlist {
                    id: 0,
                    name: name.to_owned(),
                    created_at: playlist.created_at,
                },
                keys: Vec::new(),
            });
            add_all(&mut created[index].keys, mapped);
            by_name.insert(normalised, Target::Created(index));
        }
    }
    let new_playlists: Vec<NewPlaylist> = created
        .into_iter()
        .map(|playlist| NewPlaylist {
            entity: playlist.entity,
            keys: playlist.keys,
        })
        .collect();

    let mut history: OrderedMap<String, History> = OrderedMap::new();
    for play in &backup.plays {
        let song = key(&play.song);
        let base = history
            .get(&song)
            .cloned()
            .or_else(|| existing.history.get(&song).cloned());
        let merged = match base {
            None => History {
                track_key: song.clone(),
                last_played_at: play.last_played_at,
                play_count: play.play_count,
            },
            Some(base) => History {
                track_key: song.clone(),
                last_played_at: base.last_played_at.max(play.last_played_at),
                play_count: base.play_count.max(play.play_count),
            },
        };
        if existing.history.get(&song) != Some(&merged) {
            history.insert(song, merged);
        }
    }

    let mut seen_listens: BTreeSet<String> = existing.listen_ids.iter().cloned().collect();
    let mut listens = Vec::new();
    for listen in &backup.listens {
        let song = key(&listen.song);
        if !seen_listens.insert(listen_id(&song, listen.started_at)) {
            continue;
        }
        listens.push(ListeningEvent {
            id: 0,
            track_key: song,
            started_at: listen.started_at,
            listened_ms: listen.listened_ms,
            duration_ms: listen.duration_ms,
            outcome: listen.outcome.clone(),
            context_name: listen.context.clone(),
            radio_cross: listen.radio_cross,
        });
    }

    let mut lyrics: OrderedMap<String, Lyrics> = OrderedMap::new();
    for entry in &backup.lyrics {
        let song = key(&entry.song);
        if existing.lyrics_found_keys.contains(&song) || lyrics.contains_key(&song) {
            continue;
        }
        if entry.synced.is_none() && entry.plain.is_none() && !entry.instrumental {
            continue;
        }
        lyrics.insert(
            song.clone(),
            Lyrics {
                track_key: song,
                synced: entry.synced.clone(),
                plain: entry.plain.clone(),
                instrumental: entry.instrumental,
                found: true,
                fetched_at: entry.fetched_at,
                source: "lrclib".to_owned(),
            },
        );
    }

    let mut languages: OrderedMap<String, SongLanguage> = OrderedMap::new();
    for entry in &backup.languages {
        let song = key(&entry.song);
        let here = existing.language_sources.get(&song).map(String::as_str);
        let wins = here.is_none() || (entry.source == SOURCE_MANUAL && here != Some(SOURCE_MANUAL));
        if wins && !languages.contains_key(&song) {
            languages.insert(
                song.clone(),
                SongLanguage {
                    track_key: song,
                    language: entry.language.clone(),
                    source: entry.source.clone(),
                },
            );
        }
    }

    let queue = match &backup.queue {
        Some(queue) if !existing.has_saved_queue && !queue.songs.is_empty() => Some(SavedQueue {
            queue_keys: join_keys(&queue.songs, &key),
            index: queue.index,
            position_ms: queue.position_ms,
            repeat_mode: queue.repeat_mode,
            shuffle: queue.shuffle,
            base_keys: queue
                .base_order
                .as_ref()
                .map(|order| join_keys(order, &key)),
            context_name: queue.context.clone(),
            radio_seed: queue.radio_seed.as_ref().map(|seed| key(seed)),
        }),
        _ => None,
    };

    let mut equaliser: OrderedMap<(String, String), EqSetting> = OrderedMap::new();
    for entry in &backup.equaliser_songs {
        add_curve(
            &mut equaliser,
            existing,
            EQ_SCOPE_SONG,
            key(&entry.target),
            entry,
        );
    }
    for entry in &backup.equaliser_albums {
        add_curve(
            &mut equaliser,
            existing,
            EQ_SCOPE_ALBUM,
            entry.target.clone(),
            entry,
        );
    }

    let mut preset_names: BTreeSet<String> = existing
        .equaliser_preset_names
        .iter()
        .map(|name| normalise(name))
        .collect();
    let mut presets = Vec::new();
    for preset in &backup.equaliser_presets {
        let name = preset.name.trim();
        if name.is_empty() || !preset_names.insert(normalise(name)) {
            continue;
        }
        presets.push(EqPreset {
            id: 0,
            name: name.to_owned(),
            gains: preset.gains.clone(),
            created_at: preset.created_at,
        });
    }

    let matched = songs
        .iter()
        .filter(|song| matches.contains_key(*song))
        .count() as i32;
    let report = RestoreReport {
        likes_added: likes.entries.len() as i32,
        playlists_added: new_playlists.len() as i32,
        playlists_merged: additions.entries.len() as i32,
        listens_added: listens.len() as i32,
        lyrics_added: lyrics.entries.len() as i32,
        songs_matched: matched,
        songs_missing: songs.len() as i32 - matched,
        ..Default::default()
    };
    RestorePlan {
        likes: likes.into_values(),
        new_playlists,
        playlist_additions: additions.into_map(),
        history: history.into_values(),
        listens,
        lyrics: lyrics.into_values(),
        languages: languages.into_values(),
        queue,
        equaliser: equaliser.into_values(),
        equaliser_presets: presets,
        report,
    }
}

/// The mood-mix picks to take from a backup: the backup's, when this device has never had any and
/// the backup has some; otherwise `None`, and the device keeps its own. Nothing here is replaced.
pub fn interests(backup: Option<&BackupInterests>, here: &Interests) -> Option<Interests> {
    let backup = backup?;
    if !here.is_unset()
        || backup.moods.is_empty() && backup.genres.is_empty() && backup.languages.is_empty()
    {
        return None;
    }
    Some(Interests {
        moods: distinct(&backup.moods),
        genres: distinct(&backup.genres),
        languages: distinct(&backup.languages),
        updated_at: backup.updated_at.max(1),
    })
}

/// How a listen is told apart from another: the same song started at the same millisecond is the
/// same listen.
pub fn listen_id(key: &str, started_at: i64) -> String {
    format!("{}\u{0}{}", started_at, key)
}

/// Keeps songs a reorder didn't mention, in their old order, after the ones it did (PlaylistOrder
/// in Database.kt).
pub fn reordered(current: &[String], shown: &[String]) -> Vec<String> {
    let mut placed = Vec::new();
    for song in shown {
        if !placed.contains(song) {
            placed.push(song.clone());
        }
    }
    let set: BTreeSet<String> = placed.iter().cloned().collect();
    placed.extend(current.iter().filter(|song| !set.contains(*song)).cloned());
    placed
}

/// Backup key to library key, for the songs that are here.
///
/// A key is the file's path from the top of its volume, so a song copied to the same folder matches
/// exactly. When the folders differ (`Music/` here and `Music/Offline/` there), a song still matches
/// by file name, but only when exactly one file in the library and one song in the backup has that
/// name, so two different `01 Intro.mp3` are never confused.
pub fn match_songs(
    songs: &BTreeSet<String>,
    library_keys: &BTreeSet<String>,
) -> HashMap<String, String> {
    let mut library_by_name: HashMap<&str, Vec<&str>> = HashMap::new();
    for key in library_keys {
        library_by_name.entry(file_name(key)).or_default().push(key);
    }
    let mut backup_name_counts: HashMap<&str, usize> = HashMap::new();
    for song in songs {
        *backup_name_counts.entry(file_name(song)).or_default() += 1;
    }
    let mut result = HashMap::new();
    for song in songs {
        if library_keys.contains(song) {
            result.insert(song.clone(), song.clone());
            continue;
        }
        let name = file_name(song);
        let Some(candidates) = library_by_name.get(name) else {
            continue;
        };
        if candidates.len() == 1 && backup_name_counts.get(name) == Some(&1) {
            result.insert(song.clone(), (*candidates[0]).to_owned());
        }
    }
    result
}

fn file_name(key: &str) -> &str {
    match key.rfind('/') {
        Some(index) => &key[index + 1..],
        None => key,
    }
}

fn normalise(name: &str) -> String {
    name.trim().to_lowercase()
}

fn distinct(values: &[String]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    values
        .iter()
        .filter(|value| seen.insert((*value).clone()))
        .cloned()
        .collect()
}

fn add_all(keys: &mut Vec<String>, songs: Vec<String>) {
    for song in songs {
        if !keys.contains(&song) {
            keys.push(song);
        }
    }
}

fn add_curve(
    equaliser: &mut OrderedMap<(String, String), EqSetting>,
    existing: &ExistingData,
    scope: &str,
    target: String,
    entry: &BackupEqualiser,
) {
    if target.is_empty() {
        return;
    }
    let id = (scope.to_owned(), target.clone());
    if existing.equaliser_targets.contains(&id) || equaliser.contains_key(&id) {
        return;
    }
    equaliser.insert(
        id,
        EqSetting {
            scope: scope.to_owned(),
            key: target,
            gains: entry.gains.clone(),
            saved_at: entry.saved_at,
        },
    );
}

fn join_keys<F: Fn(&str) -> String>(songs: &[String], key: &F) -> String {
    songs
        .iter()
        .map(|song| key(song))
        .collect::<Vec<_>>()
        .join("\n")
}

enum Target {
    Existing { id: i64, keys: BTreeSet<String> },
    Created(usize),
}

struct CreatedPlaylist {
    entity: Playlist,
    keys: Vec<String>,
}

/// A map that keeps the order keys were first inserted in, as Kotlin's `LinkedHashMap` does.
struct OrderedMap<K: PartialEq, V> {
    entries: Vec<(K, V)>,
}

impl<K: PartialEq, V> OrderedMap<K, V> {
    fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    fn get(&self, key: &K) -> Option<&V> {
        self.entries
            .iter()
            .find(|(entry, _)| entry == key)
            .map(|(_, value)| value)
    }

    fn get_mut(&mut self, key: &K) -> Option<&mut V> {
        self.entries
            .iter_mut()
            .find(|(entry, _)| entry == key)
            .map(|(_, value)| value)
    }

    fn contains_key(&self, key: &K) -> bool {
        self.get(key).is_some()
    }

    fn insert(&mut self, key: K, value: V) {
        match self.entries.iter_mut().find(|(entry, _)| entry == &key) {
            Some(slot) => slot.1 = value,
            None => self.entries.push((key, value)),
        }
    }

    fn into_values(self) -> Vec<V> {
        self.entries.into_iter().map(|(_, value)| value).collect()
    }

    fn into_map(self) -> HashMap<K, V>
    where
        K: std::hash::Hash + Eq,
    {
        self.entries.into_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::super::{
        BackupEqualiserPreset, BackupLanguage, BackupLike, BackupListen, BackupLyrics, BackupPlay,
        BackupPlaylist, BackupQueue,
    };
    use super::*;

    fn backup<F: FnOnce(&mut Backup)>(edit: F) -> Backup {
        let mut backup = Backup::default();
        edit(&mut backup);
        backup
    }

    fn listen(song: &str, at: i64) -> BackupListen {
        BackupListen {
            song: song.to_owned(),
            started_at: at,
            listened_ms: 60_000,
            duration_ms: 200_000,
            outcome: "finished".to_owned(),
            context: None,
            radio_cross: false,
        }
    }

    #[test]
    fn into_an_empty_phone_everything_is_added() {
        let file = backup(|file| {
            file.likes = vec![
                BackupLike {
                    song: kabira().to_owned(),
                    liked_at: 10,
                },
                BackupLike {
                    song: gone().to_owned(),
                    liked_at: 11,
                },
            ];
            file.playlists = vec![BackupPlaylist {
                name: "Late drive".to_owned(),
                created_at: 5,
                songs: vec![viva().to_owned(), kabira().to_owned(), gone().to_owned()],
            }];
            file.listens = vec![listen(kabira(), 100), listen(gone(), 200)];
        });
        let plan = plan(
            &file,
            &ExistingData::default(),
            &BTreeSet::from([kabira().to_owned(), viva().to_owned()]),
        );
        assert_eq!(
            vec![
                Liked {
                    track_key: kabira().to_owned(),
                    liked_at: 10
                },
                Liked {
                    track_key: gone().to_owned(),
                    liked_at: 11
                },
            ],
            plan.likes
        );
        assert_eq!(1, plan.new_playlists.len());
        assert_eq!(
            vec![viva().to_owned(), kabira().to_owned(), gone().to_owned()],
            plan.new_playlists[0].keys
        );
        assert_eq!("Late drive", plan.new_playlists[0].entity.name);
        assert_eq!(2, plan.listens.len());
        assert_eq!(
            RestoreReport {
                likes_added: 2,
                playlists_added: 1,
                listens_added: 2,
                songs_matched: 2,
                songs_missing: 1,
                ..Default::default()
            },
            plan.report
        );
    }

    #[test]
    fn restoring_twice_adds_nothing() {
        let file = backup(|file| {
            file.likes = vec![BackupLike {
                song: kabira().to_owned(),
                liked_at: 10,
            }];
            file.playlists = vec![BackupPlaylist {
                name: "Late drive".to_owned(),
                created_at: 5,
                songs: vec![viva().to_owned(), kabira().to_owned()],
            }];
            file.plays = vec![BackupPlay {
                song: kabira().to_owned(),
                last_played_at: 300,
                play_count: 4,
            }];
            file.listens = vec![listen(kabira(), 100)];
            file.lyrics = vec![BackupLyrics {
                song: kabira().to_owned(),
                synced: None,
                plain: Some("words".to_owned()),
                instrumental: false,
                fetched_at: 9,
            }];
            file.languages = vec![BackupLanguage {
                song: kabira().to_owned(),
                language: "hi".to_owned(),
                source: SOURCE_MANUAL.to_owned(),
            }];
        });
        let existing = ExistingData {
            liked_keys: BTreeSet::from([kabira().to_owned()]),
            playlists: vec![ExistingPlaylist {
                id: 1,
                name: "Late drive".to_owned(),
                keys: vec![viva().to_owned(), kabira().to_owned()],
            }],
            history: HashMap::from([(
                kabira().to_owned(),
                History {
                    track_key: kabira().to_owned(),
                    last_played_at: 300,
                    play_count: 4,
                },
            )]),
            listen_ids: BTreeSet::from([listen_id(kabira(), 100)]),
            lyrics_found_keys: BTreeSet::from([kabira().to_owned()]),
            language_sources: HashMap::from([(kabira().to_owned(), SOURCE_MANUAL.to_owned())]),
            ..Default::default()
        };
        let plan = plan(
            &file,
            &existing,
            &BTreeSet::from([kabira().to_owned(), viva().to_owned()]),
        );
        assert!(plan.likes.is_empty());
        assert!(plan.new_playlists.is_empty());
        assert!(plan.playlist_additions.is_empty());
        assert!(plan.history.is_empty());
        assert!(plan.listens.is_empty());
        assert!(plan.lyrics.is_empty());
        assert!(plan.languages.is_empty());
    }

    #[test]
    fn playlist_with_same_name_gains_only_missing_songs() {
        let file = backup(|file| {
            file.playlists = vec![BackupPlaylist {
                name: "  late DRIVE ".to_owned(),
                created_at: 5,
                songs: vec![viva().to_owned(), kabira().to_owned(), gone().to_owned()],
            }];
        });
        let existing = ExistingData {
            playlists: vec![ExistingPlaylist {
                id: 7,
                name: "Late drive".to_owned(),
                keys: vec![kabira().to_owned()],
            }],
            ..Default::default()
        };
        let plan = plan(
            &file,
            &existing,
            &BTreeSet::from([kabira().to_owned(), viva().to_owned()]),
        );
        assert!(plan.new_playlists.is_empty());
        assert_eq!(
            HashMap::from([(7i64, vec![viva().to_owned(), gone().to_owned()])]),
            plan.playlist_additions
        );
        assert_eq!(1, plan.report.playlists_merged);
    }

    #[test]
    fn two_backup_playlists_with_one_name_become_one() {
        let file = backup(|file| {
            file.playlists = vec![
                BackupPlaylist {
                    name: "Mix".to_owned(),
                    created_at: 1,
                    songs: vec![kabira().to_owned()],
                },
                BackupPlaylist {
                    name: "mix".to_owned(),
                    created_at: 2,
                    songs: vec![viva().to_owned(), kabira().to_owned()],
                },
            ];
        });
        let plan = plan(
            &file,
            &ExistingData::default(),
            &BTreeSet::from([kabira().to_owned(), viva().to_owned()]),
        );
        assert_eq!(1, plan.new_playlists.len());
        assert_eq!(
            vec![kabira().to_owned(), viva().to_owned()],
            plan.new_playlists[0].keys
        );
    }

    #[test]
    fn history_keeps_later_time_and_larger_count() {
        let file = backup(|file| {
            file.plays = vec![
                BackupPlay {
                    song: kabira().to_owned(),
                    last_played_at: 100,
                    play_count: 40,
                },
                BackupPlay {
                    song: viva().to_owned(),
                    last_played_at: 900,
                    play_count: 1,
                },
            ];
        });
        let existing = ExistingData {
            history: HashMap::from([
                (
                    kabira().to_owned(),
                    History {
                        track_key: kabira().to_owned(),
                        last_played_at: 500,
                        play_count: 3,
                    },
                ),
                (
                    viva().to_owned(),
                    History {
                        track_key: viva().to_owned(),
                        last_played_at: 50,
                        play_count: 6,
                    },
                ),
            ]),
            ..Default::default()
        };
        let plan = plan(
            &file,
            &existing,
            &BTreeSet::from([kabira().to_owned(), viva().to_owned()]),
        );
        assert_eq!(
            vec![
                History {
                    track_key: kabira().to_owned(),
                    last_played_at: 500,
                    play_count: 40
                },
                History {
                    track_key: viva().to_owned(),
                    last_played_at: 900,
                    play_count: 6
                },
            ],
            plan.history
        );
    }

    #[test]
    fn lyrics_replace_a_checked_miss_but_not_found_lyrics() {
        let file = backup(|file| {
            file.lyrics = vec![
                BackupLyrics {
                    song: kabira().to_owned(),
                    synced: None,
                    plain: Some("backup words".to_owned()),
                    instrumental: false,
                    fetched_at: 1,
                },
                BackupLyrics {
                    song: viva().to_owned(),
                    synced: Some("[00:01.00] line".to_owned()),
                    plain: None,
                    instrumental: false,
                    fetched_at: 2,
                },
            ];
        });
        let existing = ExistingData {
            lyrics_found_keys: BTreeSet::from([kabira().to_owned()]),
            ..Default::default()
        };
        let plan = plan(
            &file,
            &existing,
            &BTreeSet::from([kabira().to_owned(), viva().to_owned()]),
        );
        assert_eq!(
            vec![viva().to_owned()],
            plan.lyrics
                .iter()
                .map(|row| row.track_key.clone())
                .collect::<Vec<_>>()
        );
        assert!(plan.lyrics[0].found);
    }

    #[test]
    fn manual_language_beats_imported_only() {
        let file = backup(|file| {
            file.languages = vec![
                BackupLanguage {
                    song: kabira().to_owned(),
                    language: "hi".to_owned(),
                    source: SOURCE_MANUAL.to_owned(),
                },
                BackupLanguage {
                    song: viva().to_owned(),
                    language: "en".to_owned(),
                    source: "imported".to_owned(),
                },
            ];
        });
        let existing = ExistingData {
            language_sources: HashMap::from([
                (kabira().to_owned(), "imported".to_owned()),
                (viva().to_owned(), SOURCE_MANUAL.to_owned()),
            ]),
            ..Default::default()
        };
        let plan = plan(
            &file,
            &existing,
            &BTreeSet::from([kabira().to_owned(), viva().to_owned()]),
        );
        assert_eq!(
            vec![kabira().to_owned()],
            plan.languages
                .iter()
                .map(|row| row.track_key.clone())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn queue_only_when_none_is_saved() {
        let queue = BackupQueue {
            songs: vec![kabira().to_owned(), viva().to_owned()],
            index: 1,
            position_ms: 5_000,
            repeat_mode: 0,
            shuffle: false,
            base_order: None,
            context: Some("Late drive".to_owned()),
            radio_seed: None,
        };
        let file = backup(|file| file.queue = Some(queue.clone()));
        let restored = plan(
            &file,
            &ExistingData::default(),
            &BTreeSet::from([kabira().to_owned()]),
        );
        assert_eq!(
            format!("{}\n{}", kabira(), viva()),
            restored.queue.unwrap().queue_keys
        );
        let existing = ExistingData {
            has_saved_queue: true,
            ..Default::default()
        };
        assert!(
            plan(&file, &existing, &BTreeSet::from([kabira().to_owned()]))
                .queue
                .is_none()
        );
    }

    #[test]
    fn song_in_another_folder_matches_by_unique_file_name() {
        let here = "Music/Hindi/Kabira.mp3";
        let file = backup(|file| {
            file.likes = vec![BackupLike {
                song: kabira().to_owned(),
                liked_at: 1,
            }];
            file.listens = vec![listen(kabira(), 5)];
        });
        let plan = plan(
            &file,
            &ExistingData::default(),
            &BTreeSet::from([here.to_owned(), viva().to_owned()]),
        );
        assert_eq!(
            vec![here.to_owned()],
            plan.likes
                .iter()
                .map(|row| row.track_key.clone())
                .collect::<Vec<_>>()
        );
        assert_eq!(here, plan.listens[0].track_key);
        assert_eq!(1, plan.report.songs_matched);
        assert_eq!(0, plan.report.songs_missing);
    }

    #[test]
    fn ambiguous_file_names_stay_unmatched() {
        // Two files named Intro.mp3 here: neither is guessed.
        let two_here = match_songs(
            &BTreeSet::from(["Old/A/Intro.mp3".to_owned()]),
            &BTreeSet::from(["New/A/Intro.mp3".to_owned(), "New/B/Intro.mp3".to_owned()]),
        );
        assert!(two_here.is_empty());
        // Two in the backup: neither is guessed either.
        let two_there = match_songs(
            &BTreeSet::from(["Old/A/Intro.mp3".to_owned(), "Old/B/Intro.mp3".to_owned()]),
            &BTreeSet::from(["New/Intro.mp3".to_owned()]),
        );
        assert!(two_there.is_empty());
    }

    #[test]
    fn exact_path_wins_over_file_name() {
        let matched = match_songs(
            &BTreeSet::from([kabira().to_owned()]),
            &BTreeSet::from([kabira().to_owned(), "Elsewhere/Kabira.mp3".to_owned()]),
        );
        assert_eq!(
            HashMap::from([(kabira().to_owned(), kabira().to_owned())]),
            matched
        );
    }

    #[test]
    fn earliest_like_of_a_duplicate_is_kept() {
        let file = backup(|file| {
            file.likes = vec![
                BackupLike {
                    song: kabira().to_owned(),
                    liked_at: 50,
                },
                BackupLike {
                    song: kabira().to_owned(),
                    liked_at: 20,
                },
            ];
        });
        let plan = plan(
            &file,
            &ExistingData::default(),
            &BTreeSet::from([kabira().to_owned()]),
        );
        assert_eq!(
            vec![Liked {
                track_key: kabira().to_owned(),
                liked_at: 20
            }],
            plan.likes
        );
    }

    #[test]
    fn reorder_keeps_songs_the_screen_did_not_show() {
        assert_eq!(
            vec![viva().to_owned(), kabira().to_owned(), gone().to_owned()],
            reordered(
                &[kabira().to_owned(), gone().to_owned(), viva().to_owned()],
                &[viva().to_owned(), kabira().to_owned()],
            )
        );
    }

    #[test]
    fn equaliser_curves_fill_only_songs_and_albums_without_one() {
        let file = Backup {
            created_at: 1,
            equaliser_songs: vec![
                BackupEqualiser {
                    target: "Music/Kabira.mp3".to_owned(),
                    gains: "1,1,1,1,1,1,1,1,1,1".to_owned(),
                    saved_at: 10,
                },
                BackupEqualiser {
                    target: viva().to_owned(),
                    gains: "2,2,2,2,2,2,2,2,2,2".to_owned(),
                    saved_at: 11,
                },
            ],
            equaliser_albums: vec![
                BackupEqualiser {
                    target: "monsoon tapes|kavya".to_owned(),
                    gains: "3,3,3,3,3,3,3,3,3,3".to_owned(),
                    saved_at: 12,
                },
                BackupEqualiser {
                    target: "night bus|".to_owned(),
                    gains: "4,4,4,4,4,4,4,4,4,4".to_owned(),
                    saved_at: 13,
                },
            ],
            ..Default::default()
        };
        let existing = ExistingData {
            equaliser_targets: BTreeSet::from([
                (EQ_SCOPE_SONG.to_owned(), viva().to_owned()),
                (EQ_SCOPE_ALBUM.to_owned(), "night bus|".to_owned()),
            ]),
            ..Default::default()
        };
        // The song moved folders and is found by its file name; the ones set here stay as they are.
        let plan = plan(
            &file,
            &existing,
            &BTreeSet::from([kabira().to_owned(), viva().to_owned()]),
        );
        assert_eq!(
            vec![
                (EQ_SCOPE_SONG.to_owned(), kabira().to_owned()),
                (EQ_SCOPE_ALBUM.to_owned(), "monsoon tapes|kavya".to_owned()),
            ],
            plan.equaliser
                .iter()
                .map(|row| (row.scope.clone(), row.key.clone()))
                .collect::<Vec<_>>()
        );
        assert_eq!("1,1,1,1,1,1,1,1,1,1", plan.equaliser[0].gains);
    }

    #[test]
    fn equaliser_presets_merge_by_name() {
        let file = Backup {
            created_at: 1,
            equaliser_presets: vec![
                BackupEqualiserPreset {
                    name: " car ".to_owned(),
                    gains: "1,1,1,1,1,1,1,1,1,1".to_owned(),
                    created_at: 1,
                },
                BackupEqualiserPreset {
                    name: "Night".to_owned(),
                    gains: "2,2,2,2,2,2,2,2,2,2".to_owned(),
                    created_at: 2,
                },
                BackupEqualiserPreset {
                    name: "night".to_owned(),
                    gains: "3,3,3,3,3,3,3,3,3,3".to_owned(),
                    created_at: 3,
                },
                BackupEqualiserPreset {
                    name: "  ".to_owned(),
                    gains: "4,4,4,4,4,4,4,4,4,4".to_owned(),
                    created_at: 4,
                },
            ],
            ..Default::default()
        };
        let existing = ExistingData {
            equaliser_preset_names: BTreeSet::from(["Car".to_owned()]),
            ..Default::default()
        };
        let plan = plan(&file, &existing, &BTreeSet::new());
        assert_eq!(
            vec!["Night".to_owned()],
            plan.equaliser_presets
                .iter()
                .map(|row| row.name.clone())
                .collect::<Vec<_>>()
        );
        assert_eq!("2,2,2,2,2,2,2,2,2,2", plan.equaliser_presets[0].gains);
    }

    #[test]
    fn picks_fill_a_phone_that_never_had_any() {
        let saved = BackupInterests {
            moods: vec!["chill".to_owned(), "chill".to_owned(), "focus".to_owned()],
            genres: vec!["pop".to_owned()],
            languages: vec!["ta".to_owned()],
            updated_at: 1_795_000_000_000,
        };
        assert_eq!(
            Some(Interests {
                moods: vec!["chill".to_owned(), "focus".to_owned()],
                genres: vec!["pop".to_owned()],
                languages: vec!["ta".to_owned()],
                updated_at: 1_795_000_000_000,
            }),
            interests(Some(&saved), &Interests::default())
        );
        let older = BackupInterests {
            updated_at: 0,
            ..saved
        };
        assert_eq!(
            Some(1),
            interests(Some(&older), &Interests::default()).map(|picks| picks.updated_at)
        );
    }

    #[test]
    fn picks_on_the_phone_stay() {
        let saved = BackupInterests {
            moods: vec!["party".to_owned()],
            ..Default::default()
        };
        assert!(
            interests(
                Some(&saved),
                &Interests {
                    moods: vec!["chill".to_owned()],
                    updated_at: 5,
                    ..Default::default()
                }
            )
            .is_none()
        );
        // Saved once as nothing at all: a choice too, so it stays.
        assert!(
            interests(
                Some(&saved),
                &Interests {
                    updated_at: 5,
                    ..Default::default()
                }
            )
            .is_none()
        );
        assert!(interests(None, &Interests::default()).is_none());
        assert!(interests(Some(&BackupInterests::default()), &Interests::default()).is_none());
    }

    #[test]
    fn listen_id_separates_song_and_time() {
        assert_eq!("123\0Music/A.mp3", listen_id("Music/A.mp3", 123));
        assert_ne!(listen_id("A.mp3", 1), listen_id("A.mp3", 2));
    }

    fn kabira() -> &'static str {
        "Music/Offline/Hindi/Kabira.mp3"
    }

    fn viva() -> &'static str {
        "Music/Offline/English/Viva La Vida.mp3"
    }

    fn gone() -> &'static str {
        "Music/Offline/Tamil/Aaruyire.mp3"
    }
}
