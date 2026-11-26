//! Port of data/Database.kt MusicDao, on rusqlite.
//!
//! Every query is the one Room declares, with `:name` replaced by a numbered parameter. Reads are
//! plain calls; callers re-read after a [`Change`] arrives on [`Store::subscribe`]. All writes run
//! in a transaction and notify subscribers once it has committed.

use std::path::Path;
use std::sync::Arc;

use attic_core::records::{
    CrossCount, EmbeddingRow, EqPreset, EqSetting, EventStart, FlowTraits, History, Liked,
    ListenRow, ListeningEvent, LocalLyricsCheck, Lyrics, LyricsTextRow, MoodInputRow, MoodRow,
    OutcomeCount, PlayCount, Playlist, PlaylistTrack, RecentListen, SavedQueue, SongAnalysis,
    SongLanguage, SongLoudness, SongMoods, SongStyles, SongTransitions, StylesRow,
};
use parking_lot::Mutex;
use rusqlite::{Connection, OptionalExtension, Params, Row, ToSql, params, params_from_iter};

use crate::{Change, Result};

/// Cheap to clone; every clone shares one connection. Methods are safe to call from any thread.
#[derive(Clone)]
pub struct Store {
    conn: Arc<Mutex<Connection>>,
    subscribers: Arc<Mutex<Vec<crossbeam_channel::Sender<Change>>>>,
    had_values_at_start: bool,
}

impl Store {
    /// Opens the database at `path`, creating Room schema 8 and the desktop settings table if needed.
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        crate::schema::create(&conn)?;
        let had_values_at_start = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM settings WHERE key != 'onboarding_done')",
            [],
            |row| row.get::<_, bool>(0),
        )?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            subscribers: Arc::new(Mutex::new(Vec::new())),
            had_values_at_start,
        })
    }

    /// A channel that receives every [`Change`] after it commits.
    pub fn subscribe(&self) -> crossbeam_channel::Receiver<Change> {
        let (tx, rx) = crossbeam_channel::unbounded();
        self.subscribers.lock().push(tx);
        rx
    }

    /// True when settings held any value other than the onboarding flag when the store opened.
    pub fn had_values_at_start(&self) -> bool {
        self.had_values_at_start
    }

    fn notify(&self, change: Change) {
        self.subscribers.lock().retain(|tx| tx.send(change).is_ok());
    }

    fn read<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let conn = self.conn.lock();
        f(&conn)
    }

    fn write(&self, change: Change, f: impl FnOnce(&Connection) -> Result<()>) -> Result<()> {
        {
            let conn = self.conn.lock();
            let tx = conn.unchecked_transaction()?;
            f(&tx)?;
            tx.commit()?;
        }
        self.notify(change);
        Ok(())
    }

    fn write_value<T>(
        &self,
        change: Change,
        f: impl FnOnce(&Connection) -> Result<T>,
    ) -> Result<T> {
        let value = {
            let conn = self.conn.lock();
            let tx = conn.unchecked_transaction()?;
            let value = f(&tx)?;
            tx.commit()?;
            value
        };
        self.notify(change);
        Ok(value)
    }

    /// Reads one raw setting value, for the typed accessors in [`crate::settings`].
    pub(crate) fn setting(&self, key: &str) -> Result<Option<String>> {
        self.read(|conn| {
            conn.query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .optional()
            .map_err(Into::into)
        })
    }

    /// Writes one raw setting value and reports [`Change::Settings`].
    pub(crate) fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.set_settings(&[(key, value.to_string())])
    }

    /// Writes several raw setting values in one transaction, reporting one [`Change::Settings`].
    pub(crate) fn set_settings(&self, values: &[(&str, String)]) -> Result<()> {
        self.write(Change::Settings, |conn| {
            let mut statement = conn.prepare(
                "INSERT INTO settings (key, value) VALUES (?1, ?2) \
                 ON CONFLICT(key) DO UPDATE SET value = ?2",
            )?;
            for (key, value) in values {
                statement.execute(params![key, value])?;
            }
            Ok(())
        })
    }

    // Lyrics.

    /// The saved lyrics for one song, if any.
    pub fn lyrics(&self, key: &str) -> Result<Option<Lyrics>> {
        self.read(|conn| {
            one(
                conn,
                "SELECT * FROM lyrics WHERE trackKey = ?1",
                [key],
                lyrics,
            )
        })
    }

    /// Keys of songs whose lyrics were found.
    pub fn lyrics_found_keys(&self) -> Result<Vec<String>> {
        self.read(|conn| {
            all(
                conn,
                "SELECT trackKey FROM lyrics WHERE found = 1",
                [],
                string_row,
            )
        })
    }

    /// Keys of every song checked for lyrics, found or not.
    pub fn lyrics_checked_keys(&self) -> Result<Vec<String>> {
        self.read(|conn| all(conn, "SELECT trackKey FROM lyrics", [], string_row))
    }

    /// Saves or replaces one song's lyrics.
    pub fn save_lyrics(&self, entity: &Lyrics) -> Result<()> {
        self.write(Change::Lyrics, |conn| {
            conn.execute(LYRICS_REPLACE, params_from_iter(lyrics_params(entity)))?;
            Ok(())
        })
    }

    /// The saved lyrics for one song, read directly rather than observed.
    pub fn lyrics_now(&self, key: &str) -> Result<Option<Lyrics>> {
        self.lyrics(key)
    }

    /// All saved lyrics, including checked misses.
    pub fn all_lyrics(&self) -> Result<Vec<Lyrics>> {
        self.read(|conn| all(conn, "SELECT * FROM lyrics", [], lyrics))
    }

    /// Forgets the lyrics saved for one song.
    pub fn delete_lyrics(&self, key: &str) -> Result<()> {
        self.write(Change::Lyrics, |conn| {
            conn.execute("DELETE FROM lyrics WHERE trackKey = ?1", [key])?;
            Ok(())
        })
    }

    /// Every recorded check of a song's own lyric files.
    pub fn local_lyrics_checks(&self) -> Result<Vec<LocalLyricsCheck>> {
        self.read(|conn| {
            all(
                conn,
                "SELECT * FROM local_lyrics_checks",
                [],
                local_lyrics_check,
            )
        })
    }

    /// The recorded check for one song's own lyric files, if any.
    pub fn local_lyrics_check(&self, key: &str) -> Result<Option<LocalLyricsCheck>> {
        self.read(|conn| {
            one(
                conn,
                "SELECT * FROM local_lyrics_checks WHERE trackKey = ?1",
                [key],
                local_lyrics_check,
            )
        })
    }

    /// Saves or replaces a check of a song's own lyric files.
    pub fn save_local_lyrics_check(&self, entity: &LocalLyricsCheck) -> Result<()> {
        self.write(Change::Lyrics, |conn| {
            conn.execute(
                "INSERT OR REPLACE INTO local_lyrics_checks (trackKey, audioModifiedSec, sidecarModifiedSec) \
                 VALUES (?1, ?2, ?3)",
                params![entity.track_key, entity.audio_modified_sec, entity.sidecar_modified_sec],
            )?;
            Ok(())
        })
    }

    // Likes and playlists.

    /// Liked song keys, most recently liked first.
    pub fn liked_keys(&self) -> Result<Vec<String>> {
        self.read(|conn| {
            all(
                conn,
                "SELECT trackKey FROM liked ORDER BY likedAt DESC",
                [],
                string_row,
            )
        })
    }

    /// Likes a song, replacing an earlier like with a new time.
    pub fn like(&self, entity: &Liked) -> Result<()> {
        self.write(Change::Liked, |conn| {
            conn.execute(
                "INSERT OR REPLACE INTO liked (trackKey, likedAt) VALUES (?1, ?2)",
                params![entity.track_key, entity.liked_at],
            )?;
            Ok(())
        })
    }

    /// Removes a like.
    pub fn unlike(&self, key: &str) -> Result<()> {
        self.write(Change::Liked, |conn| {
            conn.execute("DELETE FROM liked WHERE trackKey = ?1", [key])?;
            Ok(())
        })
    }

    /// Playlists, newest first.
    pub fn playlists(&self) -> Result<Vec<Playlist>> {
        self.read(|conn| {
            all(
                conn,
                "SELECT * FROM playlists ORDER BY createdAt DESC",
                [],
                playlist,
            )
        })
    }

    /// Every playlist track, grouped by playlist and in saved order.
    pub fn playlist_tracks(&self) -> Result<Vec<PlaylistTrack>> {
        self.read(|conn| {
            all(
                conn,
                "SELECT * FROM playlist_tracks ORDER BY playlistId, position",
                [],
                playlist_track,
            )
        })
    }

    /// Inserts a playlist and returns its id. A zero id gets a new one; other ids are kept, for restore.
    pub fn insert_playlist(&self, entity: &Playlist) -> Result<i64> {
        self.write_value(Change::Playlists, |conn| {
            let id = autogen_id(entity.id);
            conn.execute(
                "INSERT INTO playlists (id, name, createdAt) VALUES (?1, ?2, ?3)",
                params![id, entity.name, entity.created_at],
            )?;
            Ok(conn.last_insert_rowid())
        })
    }

    /// Renames a playlist.
    pub fn rename_playlist(&self, id: i64, name: &str) -> Result<()> {
        self.write(Change::Playlists, |conn| {
            conn.execute(
                "UPDATE playlists SET name = ?1 WHERE id = ?2",
                params![name, id],
            )?;
            Ok(())
        })
    }

    /// Deletes a playlist and, through the foreign key, its tracks.
    pub fn delete_playlist(&self, id: i64) -> Result<()> {
        self.write(Change::Playlists, |conn| {
            conn.execute("DELETE FROM playlists WHERE id = ?1", [id])?;
            Ok(())
        })
    }

    /// The highest position in a playlist, or -1 for an empty one.
    pub fn max_position(&self, id: i64) -> Result<i32> {
        self.read(|conn| {
            conn.query_row(
                "SELECT COALESCE(MAX(position), -1) FROM playlist_tracks WHERE playlistId = ?1",
                [id],
                count,
            )
            .map_err(Into::into)
        })
    }

    /// Adds one track to a playlist, returning -1 when it is already there.
    pub fn insert_playlist_track(&self, entity: &PlaylistTrack) -> Result<i64> {
        self.write_value(Change::Playlists, |conn| {
            conn.execute(
                "INSERT OR IGNORE INTO playlist_tracks (playlistId, trackKey, position) VALUES (?1, ?2, ?3)",
                params![entity.playlist_id, entity.track_key, entity.position],
            )?;
            if conn.changes() == 1 {
                Ok(conn.last_insert_rowid())
            } else {
                Ok(-1)
            }
        })
    }

    /// Removes one track from a playlist.
    pub fn remove_playlist_track(&self, id: i64, key: &str) -> Result<()> {
        self.write(Change::Playlists, |conn| {
            conn.execute(
                "DELETE FROM playlist_tracks WHERE playlistId = ?1 AND trackKey = ?2",
                params![id, key],
            )?;
            Ok(())
        })
    }

    /// Removes every track from a playlist, leaving the playlist itself.
    pub fn clear_playlist(&self, id: i64) -> Result<()> {
        self.write(Change::Playlists, |conn| {
            conn.execute("DELETE FROM playlist_tracks WHERE playlistId = ?1", [id])?;
            Ok(())
        })
    }

    /// Adds several tracks to a playlist in one transaction.
    pub fn insert_playlist_tracks(&self, entities: &[PlaylistTrack]) -> Result<()> {
        self.write(Change::Playlists, |conn| {
            let mut stmt = conn.prepare(
                "INSERT INTO playlist_tracks (playlistId, trackKey, position) VALUES (?1, ?2, ?3)",
            )?;
            for entity in entities {
                stmt.execute(params![
                    entity.playlist_id,
                    entity.track_key,
                    entity.position
                ])?;
            }
            Ok(())
        })
    }

    /// A playlist's track keys in saved order.
    pub fn playlist_keys(&self, id: i64) -> Result<Vec<String>> {
        self.read(|conn| {
            all(
                conn,
                "SELECT trackKey FROM playlist_tracks WHERE playlistId = ?1 ORDER BY position",
                [id],
                string_row,
            )
        })
    }

    /// Puts the shown keys first in this order, keeping unshown keys after them in their old order.
    pub fn reorder_playlist(&self, id: i64, keys: &[String]) -> Result<()> {
        self.write(Change::Playlists, |conn| {
            let current = all(
                conn,
                "SELECT trackKey FROM playlist_tracks WHERE playlistId = ?1 ORDER BY position",
                [id],
                string_row,
            )?;
            let order = reordered(&current, keys);
            conn.execute("DELETE FROM playlist_tracks WHERE playlistId = ?1", [id])?;
            let mut stmt = conn.prepare(
                "INSERT INTO playlist_tracks (playlistId, trackKey, position) VALUES (?1, ?2, ?3)",
            )?;
            for (position, key) in order.iter().enumerate() {
                let position = i32::try_from(position).unwrap_or(i32::MAX);
                stmt.execute(params![id, key, position])?;
            }
            Ok(())
        })
    }

    // History and the saved queue.

    /// The 200 most recently played songs.
    pub fn history(&self) -> Result<Vec<History>> {
        self.read(|conn| {
            all(
                conn,
                "SELECT * FROM history ORDER BY lastPlayedAt DESC LIMIT 200",
                [],
                history,
            )
        })
    }

    /// Records a play, incrementing the count for a song already in history.
    pub fn record_play(&self, key: &str, at: i64) -> Result<()> {
        self.write(Change::History, |conn| {
            conn.execute(
                "INSERT INTO history (trackKey, lastPlayedAt, playCount) VALUES (?1, ?2, 1) \
                 ON CONFLICT(trackKey) DO UPDATE SET lastPlayedAt = ?2, playCount = playCount + 1",
                params![key, at],
            )?;
            Ok(())
        })
    }

    /// Saves or replaces the one saved queue row.
    pub fn save_queue(&self, entity: &SavedQueue) -> Result<()> {
        self.write(Change::SavedQueue, |conn| {
            conn.execute(
                "INSERT OR REPLACE INTO saved_queue \
                 (id, queueKeys, `index`, positionMs, repeatMode, shuffle, baseKeys, contextName, radioSeed) \
                 VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    entity.queue_keys,
                    entity.index,
                    entity.position_ms,
                    entity.repeat_mode,
                    entity.shuffle,
                    entity.base_keys,
                    entity.context_name,
                    entity.radio_seed,
                ],
            )?;
            Ok(())
        })
    }

    /// The saved queue, if one has been stored.
    pub fn saved_queue(&self) -> Result<Option<SavedQueue>> {
        self.read(|conn| {
            one(
                conn,
                "SELECT * FROM saved_queue WHERE id = 1",
                [],
                saved_queue,
            )
        })
    }

    // Listening log.

    /// Appends one listen to the log.
    pub fn insert_event(&self, entity: &ListeningEvent) -> Result<()> {
        self.write(Change::ListeningEvents, |conn| {
            conn.execute(EVENT_INSERT, params_from_iter(event_params(entity)))?;
            Ok(())
        })
    }

    /// Counts each outcome for each song.
    pub fn outcome_counts(&self) -> Result<Vec<OutcomeCount>> {
        self.read(|conn| {
            all(
                conn,
                "SELECT trackKey, outcome, COUNT(*) AS total FROM listening_events GROUP BY trackKey, outcome",
                [],
                outcome_count,
            )
        })
    }

    /// Counts each outcome for listens that crossed radio boundaries.
    pub fn cross_counts(&self) -> Result<Vec<CrossCount>> {
        self.read(|conn| {
            all(
                conn,
                "SELECT outcome, COUNT(*) AS total FROM listening_events WHERE radioCross = 1 GROUP BY outcome",
                [],
                cross_count,
            )
        })
    }

    // Analysis.

    /// Saves or replaces one song's analysis.
    pub fn save_analysis(&self, entity: &SongAnalysis) -> Result<()> {
        self.write(Change::Analysis, |conn| {
            conn.execute(ANALYSIS_REPLACE, params_from_iter(analysis_params(entity)))?;
            Ok(())
        })
    }

    /// Keys analysed with the given model, observed.
    pub fn analyzed_keys(&self, version: i32) -> Result<Vec<String>> {
        self.analyzed_keys_now(version)
    }

    /// Keys analysed with the given model.
    pub fn analyzed_keys_now(&self, version: i32) -> Result<Vec<String>> {
        self.read(|conn| {
            all(
                conn,
                "SELECT trackKey FROM song_analysis WHERE modelVersion = ?1",
                [version],
                string_row,
            )
        })
    }

    /// Embeddings analysed with the given model.
    pub fn embeddings(&self, version: i32) -> Result<Vec<EmbeddingRow>> {
        self.read(|conn| {
            all(
                conn,
                "SELECT trackKey, embedding FROM song_analysis \
                 WHERE modelVersion = ?1 AND embedding IS NOT NULL",
                [version],
                embedding_row,
            )
        })
    }

    /// Saves or replaces one song's styles.
    pub fn save_styles(&self, entity: &SongStyles) -> Result<()> {
        self.write(Change::Analysis, |conn| {
            conn.execute(
                "INSERT OR REPLACE INTO song_styles (trackKey, modelVersion, top) VALUES (?1, ?2, ?3)",
                params![entity.track_key, entity.model_version, entity.top],
            )?;
            Ok(())
        })
    }

    /// Saves one decode's results together. A missing part is left as it was.
    pub fn save_song_analysis(
        &self,
        analysis: Option<&SongAnalysis>,
        styles: Option<&SongStyles>,
        loudness: Option<&SongLoudness>,
        transitions: Option<&SongTransitions>,
    ) -> Result<()> {
        self.write(Change::Analysis, |conn| {
            if let Some(analysis) = analysis {
                conn.execute(ANALYSIS_REPLACE, params_from_iter(analysis_params(analysis)))?;
                // A new embedding means new mood scores; the next scoring pass writes them.
                conn.execute("DELETE FROM song_moods WHERE trackKey = ?1", [&analysis.track_key])?;
            }
            if let Some(styles) = styles {
                conn.execute(
                    "INSERT OR REPLACE INTO song_styles (trackKey, modelVersion, top) VALUES (?1, ?2, ?3)",
                    params![styles.track_key, styles.model_version, styles.top],
                )?;
            }
            if let Some(loudness) = loudness {
                conn.execute(LOUDNESS_REPLACE, params_from_iter(loudness_params(loudness)))?;
            }
            if let Some(transitions) = transitions {
                conn.execute(TRANSITIONS_REPLACE, params_from_iter(transitions_params(transitions)))?;
            }
            Ok(())
        })
    }

    /// Saves loudness and transitions measured in one decode.
    pub fn save_measured(
        &self,
        loudness: &SongLoudness,
        transitions: &SongTransitions,
    ) -> Result<()> {
        self.write(Change::Analysis, |conn| {
            conn.execute(
                LOUDNESS_REPLACE,
                params_from_iter(loudness_params(loudness)),
            )?;
            conn.execute(
                TRANSITIONS_REPLACE,
                params_from_iter(transitions_params(transitions)),
            )?;
            Ok(())
        })
    }

    /// Saves or replaces one song's measured transitions.
    pub fn save_transitions(&self, entity: &SongTransitions) -> Result<()> {
        self.write(Change::Analysis, |conn| {
            conn.execute(
                TRANSITIONS_REPLACE,
                params_from_iter(transitions_params(entity)),
            )?;
            Ok(())
        })
    }

    /// Keys with transitions measured at the given version.
    pub fn transitioned_keys_now(&self, version: i32) -> Result<Vec<String>> {
        self.read(|conn| {
            all(
                conn,
                "SELECT trackKey FROM song_transitions WHERE version = ?1",
                [version],
                string_row,
            )
        })
    }

    /// Measured transitions at the given version, observed.
    pub fn transitions(&self, version: i32) -> Result<Vec<SongTransitions>> {
        self.read(|conn| {
            all(
                conn,
                "SELECT * FROM song_transitions WHERE version = ?1 AND decodedMs IS NOT NULL",
                [version],
                song_transitions,
            )
        })
    }

    /// The fields radio reads to order picks, without the level curves.
    pub fn flow_traits(&self, version: i32) -> Result<Vec<FlowTraits>> {
        self.read(|conn| {
            all(
                conn,
                "SELECT trackKey, introBpm, introBeatConfidence, outroBpm, outroBeatConfidence, \
                 energy, `key`, keyConfidence \
                 FROM song_transitions WHERE version = ?1 AND decodedMs IS NOT NULL",
                [version],
                flow_traits,
            )
        })
    }

    /// Forgets one song's transitions so the next run measures it again.
    pub fn forget_transitions(&self, key: &str) -> Result<()> {
        self.write(Change::Analysis, |conn| {
            conn.execute("DELETE FROM song_transitions WHERE trackKey = ?1", [key])?;
            Ok(())
        })
    }

    /// Stored styles at the given model version, observed.
    pub fn styles(&self, version: i32) -> Result<Vec<StylesRow>> {
        self.styles_now(version)
    }

    /// Stored styles at the given model version.
    pub fn styles_now(&self, version: i32) -> Result<Vec<StylesRow>> {
        self.read(|conn| {
            all(
                conn,
                "SELECT trackKey, top FROM song_styles WHERE modelVersion = ?1",
                [version],
                styles_row,
            )
        })
    }

    /// Songs analysis has finished with, observed.
    pub fn finished_keys(&self, version: i32) -> Result<Vec<String>> {
        self.finished_keys_now(version)
    }

    /// Songs analysis has finished with: unreadable, or analysed with styles and a known length.
    pub fn finished_keys_now(&self, version: i32) -> Result<Vec<String>> {
        self.read(|conn| {
            all(
                conn,
                "SELECT a.trackKey FROM song_analysis a \
                 LEFT JOIN song_styles s ON s.trackKey = a.trackKey AND s.modelVersion = ?1 \
                 WHERE a.modelVersion = ?1 AND (a.embedding IS NULL OR \
                 (s.trackKey IS NOT NULL AND a.embeddingNorm IS NOT NULL))",
                [version],
                string_row,
            )
        })
    }

    /// Whether styles are stored for one song at the given model version.
    pub fn has_styles(&self, key: &str, version: i32) -> Result<bool> {
        self.read(|conn| {
            conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM song_styles WHERE trackKey = ?1 AND modelVersion = ?2)",
                params![key, version],
                |row| row.get::<_, bool>(0),
            )
            .map_err(Into::into)
        })
    }

    /// Marks a song's embedding length as unknown without recording a value.
    pub fn mark_norm_unknown(&self, key: &str) -> Result<()> {
        self.write(Change::Analysis, |conn| {
            conn.execute(
                "UPDATE song_analysis SET embeddingNorm = 0 WHERE trackKey = ?1 AND embeddingNorm IS NULL",
                [key],
            )?;
            Ok(())
        })
    }

    /// Embeddings that need mood scores, at most `limit`, in key order.
    pub fn mood_inputs(
        &self,
        model_version: i32,
        version: i32,
        limit: i32,
    ) -> Result<Vec<MoodInputRow>> {
        self.read(|conn| {
            all(
                conn,
                "SELECT a.trackKey, a.embedding, a.embeddingNorm FROM song_analysis a \
                 LEFT JOIN song_moods m ON m.trackKey = a.trackKey \
                 WHERE a.modelVersion = ?1 AND a.embedding IS NOT NULL \
                 AND (m.trackKey IS NULL OR m.version != ?2 OR (m.exact = 0 AND a.embeddingNorm > 0)) \
                 ORDER BY a.trackKey LIMIT ?3",
                params![model_version, version, limit],
                mood_input_row,
            )
        })
    }

    /// Saves or replaces mood scores in bulk.
    pub fn save_moods(&self, entities: &[SongMoods]) -> Result<()> {
        self.write(Change::Analysis, |conn| {
            let mut stmt = conn.prepare(
                "INSERT OR REPLACE INTO song_moods (trackKey, version, exact, scores) \
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            for entity in entities {
                stmt.execute(params![
                    entity.track_key,
                    entity.version,
                    entity.exact,
                    entity.scores
                ])?;
            }
            Ok(())
        })
    }

    /// Forgets one song's mood scores.
    pub fn delete_moods(&self, key: &str) -> Result<()> {
        self.write(Change::Analysis, |conn| {
            conn.execute("DELETE FROM song_moods WHERE trackKey = ?1", [key])?;
            Ok(())
        })
    }

    /// Mood scores saved at the given version.
    pub fn moods(&self, version: i32) -> Result<Vec<MoodRow>> {
        self.read(|conn| {
            all(
                conn,
                "SELECT trackKey, exact, scores FROM song_moods WHERE version = ?1",
                [version],
                mood_row,
            )
        })
    }

    /// How many mood scores are saved at the given version.
    pub fn mood_count(&self, version: i32) -> Result<i32> {
        self.read(|conn| {
            conn.query_row(
                "SELECT COUNT(*) FROM song_moods WHERE version = ?1",
                [version],
                count,
            )
            .map_err(Into::into)
        })
    }

    /// Embeddings for the given keys, analysed with the given model.
    pub fn embeddings_for(&self, version: i32, keys: &[String]) -> Result<Vec<EmbeddingRow>> {
        self.read(|conn| {
            let placeholders = (2..=keys.len() + 1)
                .map(|index| format!("?{index}"))
                .collect::<Vec<_>>()
                .join(", ");
            let sql = format!(
                "SELECT trackKey, embedding FROM song_analysis \
                 WHERE modelVersion = ?1 AND embedding IS NOT NULL AND trackKey IN ({placeholders})"
            );
            let mut bound: Vec<&dyn ToSql> = vec![&version];
            bound.extend(keys.iter().map(|key| key as &dyn ToSql));
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(params_from_iter(bound), embedding_row)?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }

    /// The chroma saved for one song, if it has any.
    pub fn chroma(&self, key: &str) -> Result<Option<Vec<u8>>> {
        self.read(|conn| {
            conn.query_row(
                "SELECT chroma FROM song_analysis WHERE trackKey = ?1",
                [key],
                |row| row.get(0),
            )
            .optional()
            .map_err(Into::into)
        })
    }

    /// Saves or replaces one song's loudness.
    pub fn save_loudness(&self, entity: &SongLoudness) -> Result<()> {
        self.write(Change::Analysis, |conn| {
            conn.execute(LOUDNESS_REPLACE, params_from_iter(loudness_params(entity)))?;
            Ok(())
        })
    }

    /// Keys with loudness measured at the given version.
    pub fn measured_keys_now(&self, version: i32) -> Result<Vec<String>> {
        self.measured_keys(version)
    }

    /// Keys with loudness measured at the given version, observed.
    pub fn measured_keys(&self, version: i32) -> Result<Vec<String>> {
        self.read(|conn| {
            all(
                conn,
                "SELECT trackKey FROM song_loudness WHERE version = ?1",
                [version],
                string_row,
            )
        })
    }

    /// Songs with nothing left for analysis to do, observed.
    pub fn complete_keys(
        &self,
        model_version: i32,
        loudness_version: i32,
        transitions_version: i32,
    ) -> Result<Vec<String>> {
        self.read(|conn| {
            all(
                conn,
                "SELECT a.trackKey FROM song_analysis a \
                 LEFT JOIN song_styles s ON s.trackKey = a.trackKey AND s.modelVersion = ?1 \
                 JOIN song_loudness l ON l.trackKey = a.trackKey AND l.version = ?2 \
                 JOIN song_transitions t ON t.trackKey = a.trackKey AND t.version = ?3 \
                 WHERE a.modelVersion = ?1 AND (a.embedding IS NULL OR \
                 (s.trackKey IS NOT NULL AND a.embeddingNorm IS NOT NULL))",
                params![model_version, loudness_version, transitions_version],
                string_row,
            )
        })
    }

    /// Measured loudness at the given version, observed.
    pub fn loudness(&self, version: i32) -> Result<Vec<SongLoudness>> {
        self.read(|conn| {
            all(
                conn,
                "SELECT * FROM song_loudness WHERE version = ?1 AND integratedLufs IS NOT NULL",
                [version],
                song_loudness,
            )
        })
    }

    // Languages.

    /// Every language saved by hand or imported from a file.
    pub fn stored_languages(&self) -> Result<Vec<SongLanguage>> {
        self.read(|conn| all(conn, "SELECT * FROM song_language", [], song_language))
    }

    /// The language saved for one song, observed.
    pub fn stored_language(&self, key: &str) -> Result<Option<String>> {
        self.read(|conn| {
            conn.query_row(
                "SELECT language FROM song_language WHERE trackKey = ?1",
                [key],
                |row| row.get(0),
            )
            .optional()
            .map_err(Into::into)
        })
    }

    /// Saves or replaces one song's language.
    pub fn save_language(&self, entity: &SongLanguage) -> Result<()> {
        self.write(Change::Languages, |conn| {
            conn.execute(LANGUAGE_REPLACE, params_from_iter(language_params(entity)))?;
            Ok(())
        })
    }

    /// Saves or replaces languages in bulk.
    pub fn save_languages(&self, entities: &[SongLanguage]) -> Result<()> {
        self.write(Change::Languages, |conn| {
            let mut stmt = conn.prepare(LANGUAGE_REPLACE)?;
            for entity in entities {
                stmt.execute(params_from_iter(language_params(entity)))?;
            }
            Ok(())
        })
    }

    // Listening summaries.

    /// Lyrics text for every song with found lyrics.
    pub fn lyrics_texts(&self) -> Result<Vec<LyricsTextRow>> {
        self.read(|conn| {
            all(
                conn,
                "SELECT trackKey, plain, synced, instrumental FROM lyrics WHERE found = 1",
                [],
                lyrics_text_row,
            )
        })
    }

    /// Play count for every song in history.
    pub fn play_counts(&self) -> Result<Vec<PlayCount>> {
        self.read(|conn| {
            all(
                conn,
                "SELECT trackKey, playCount FROM history",
                [],
                play_count,
            )
        })
    }

    /// Most recently played song keys, at most `limit`.
    pub fn recent_keys(&self, limit: i32) -> Result<Vec<String>> {
        self.read(|conn| {
            all(
                conn,
                "SELECT trackKey FROM history ORDER BY lastPlayedAt DESC LIMIT ?1",
                [limit],
                string_row,
            )
        })
    }

    /// Every listen with a positive duration, in time order.
    pub fn listens(&self) -> Result<Vec<ListenRow>> {
        self.read(|conn| {
            all(
                conn,
                "SELECT trackKey, startedAt, listenedMs, outcome, contextName \
                 FROM listening_events WHERE listenedMs > 0 ORDER BY startedAt",
                [],
                listen_row,
            )
        })
    }

    /// How many listens have a positive duration, observed.
    pub fn listen_count(&self) -> Result<i32> {
        self.read(|conn| {
            conn.query_row(
                "SELECT COUNT(*) FROM listening_events WHERE listenedMs > 0",
                [],
                count,
            )
            .map_err(Into::into)
        })
    }

    /// Listens from `since` on, for the listening summary.
    pub fn listens_since(&self, since: i64) -> Result<Vec<RecentListen>> {
        self.read(|conn| {
            all(
                conn,
                "SELECT trackKey, startedAt, outcome FROM listening_events \
                 WHERE startedAt >= ?1 AND listenedMs > 0",
                [since],
                recent_listen,
            )
        })
    }

    // Equaliser.

    /// Every saved song and album curve.
    pub fn eq_settings(&self) -> Result<Vec<EqSetting>> {
        self.read(|conn| all(conn, "SELECT * FROM eq_settings", [], eq_setting))
    }

    /// Saves or replaces one song or album curve.
    pub fn save_eq_setting(&self, entity: &EqSetting) -> Result<()> {
        self.write(Change::Equaliser, |conn| {
            conn.execute(
                "INSERT OR REPLACE INTO eq_settings (`scope`, `key`, gains, savedAt) \
                 VALUES (?1, ?2, ?3, ?4)",
                params![entity.scope, entity.key, entity.gains, entity.saved_at],
            )?;
            Ok(())
        })
    }

    /// Deletes one song or album curve.
    pub fn delete_eq_setting(&self, scope: &str, key: &str) -> Result<()> {
        self.write(Change::Equaliser, |conn| {
            conn.execute(
                "DELETE FROM eq_settings WHERE scope = ?1 AND `key` = ?2",
                params![scope, key],
            )?;
            Ok(())
        })
    }

    /// Named curves, oldest first.
    pub fn eq_presets(&self) -> Result<Vec<EqPreset>> {
        self.read(|conn| {
            all(
                conn,
                "SELECT * FROM eq_presets ORDER BY createdAt, id",
                [],
                eq_preset,
            )
        })
    }

    /// Inserts a named curve and returns its id. A zero id gets a new one.
    pub fn insert_eq_preset(&self, entity: &EqPreset) -> Result<i64> {
        self.write_value(Change::Equaliser, |conn| {
            let id = autogen_id(entity.id);
            conn.execute(
                "INSERT INTO eq_presets (id, name, gains, createdAt) VALUES (?1, ?2, ?3, ?4)",
                params![id, entity.name, entity.gains, entity.created_at],
            )?;
            Ok(conn.last_insert_rowid())
        })
    }

    /// Renames a named curve.
    pub fn rename_eq_preset(&self, id: i64, name: &str) -> Result<()> {
        self.write(Change::Equaliser, |conn| {
            conn.execute(
                "UPDATE eq_presets SET name = ?1 WHERE id = ?2",
                params![name, id],
            )?;
            Ok(())
        })
    }

    /// Deletes a named curve.
    pub fn delete_eq_preset(&self, id: i64) -> Result<()> {
        self.write(Change::Equaliser, |conn| {
            conn.execute("DELETE FROM eq_presets WHERE id = ?1", [id])?;
            Ok(())
        })
    }

    // Backup and restore.

    /// Every like, oldest first, for a backup.
    pub fn all_liked(&self) -> Result<Vec<Liked>> {
        self.read(|conn| all(conn, "SELECT * FROM liked ORDER BY likedAt", [], liked))
    }

    /// Every playlist, oldest first, for a backup.
    pub fn all_playlists(&self) -> Result<Vec<Playlist>> {
        self.read(|conn| {
            all(
                conn,
                "SELECT * FROM playlists ORDER BY createdAt, id",
                [],
                playlist,
            )
        })
    }

    /// Every playlist track, for a backup.
    pub fn all_playlist_tracks(&self) -> Result<Vec<PlaylistTrack>> {
        self.read(|conn| {
            all(
                conn,
                "SELECT * FROM playlist_tracks ORDER BY playlistId, position",
                [],
                playlist_track,
            )
        })
    }

    /// Every history row, for a backup.
    pub fn all_history(&self) -> Result<Vec<History>> {
        self.read(|conn| all(conn, "SELECT * FROM history", [], history))
    }

    /// Every listen in time order, for a backup.
    pub fn all_events(&self) -> Result<Vec<ListeningEvent>> {
        self.read(|conn| {
            all(
                conn,
                "SELECT * FROM listening_events ORDER BY startedAt, id",
                [],
                listening_event,
            )
        })
    }

    /// Song and start time of every listen, for matching a restored backup to existing rows.
    pub fn event_starts(&self) -> Result<Vec<EventStart>> {
        self.read(|conn| {
            all(
                conn,
                "SELECT trackKey, startedAt FROM listening_events",
                [],
                event_start,
            )
        })
    }

    /// Every found lyrics row, for a backup.
    pub fn all_found_lyrics(&self) -> Result<Vec<Lyrics>> {
        self.read(|conn| all(conn, "SELECT * FROM lyrics WHERE found = 1", [], lyrics))
    }

    /// Every equaliser curve, for a backup.
    pub fn all_eq_settings(&self) -> Result<Vec<EqSetting>> {
        self.read(|conn| {
            all(
                conn,
                "SELECT * FROM eq_settings ORDER BY scope, `key`",
                [],
                eq_setting,
            )
        })
    }

    /// Every named curve, for a backup.
    pub fn all_eq_presets(&self) -> Result<Vec<EqPreset>> {
        self.read(|conn| {
            all(
                conn,
                "SELECT * FROM eq_presets ORDER BY createdAt, id",
                [],
                eq_preset,
            )
        })
    }

    /// Inserts equaliser curves that are not already saved.
    pub fn insert_eq_settings_if_absent(&self, entities: &[EqSetting]) -> Result<()> {
        self.write(Change::Equaliser, |conn| {
            let mut stmt = conn.prepare(
                "INSERT OR IGNORE INTO eq_settings (`scope`, `key`, gains, savedAt) \
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            for entity in entities {
                stmt.execute(params![
                    entity.scope,
                    entity.key,
                    entity.gains,
                    entity.saved_at
                ])?;
            }
            Ok(())
        })
    }

    /// Inserts named curves in bulk.
    pub fn insert_eq_presets(&self, entities: &[EqPreset]) -> Result<()> {
        self.write(Change::Equaliser, |conn| {
            let mut stmt = conn.prepare(
                "INSERT INTO eq_presets (id, name, gains, createdAt) VALUES (?1, ?2, ?3, ?4)",
            )?;
            for entity in entities {
                stmt.execute(params![
                    autogen_id(entity.id),
                    entity.name,
                    entity.gains,
                    entity.created_at
                ])?;
            }
            Ok(())
        })
    }

    /// Inserts likes that are not already saved.
    pub fn insert_liked(&self, entities: &[Liked]) -> Result<()> {
        self.write(Change::Liked, |conn| {
            let mut stmt =
                conn.prepare("INSERT OR IGNORE INTO liked (trackKey, likedAt) VALUES (?1, ?2)")?;
            for entity in entities {
                stmt.execute(params![entity.track_key, entity.liked_at])?;
            }
            Ok(())
        })
    }

    /// Inserts playlist tracks that are not already saved.
    pub fn insert_playlist_tracks_if_absent(&self, entities: &[PlaylistTrack]) -> Result<()> {
        self.write(Change::Playlists, |conn| {
            let mut stmt = conn.prepare(
                "INSERT OR IGNORE INTO playlist_tracks (playlistId, trackKey, position) \
                 VALUES (?1, ?2, ?3)",
            )?;
            for entity in entities {
                stmt.execute(params![
                    entity.playlist_id,
                    entity.track_key,
                    entity.position
                ])?;
            }
            Ok(())
        })
    }

    /// Saves or replaces history rows in bulk.
    pub fn save_history(&self, entities: &[History]) -> Result<()> {
        self.write(Change::History, |conn| {
            let mut stmt = conn.prepare(
                "INSERT OR REPLACE INTO history (trackKey, lastPlayedAt, playCount) \
                 VALUES (?1, ?2, ?3)",
            )?;
            for entity in entities {
                stmt.execute(params![
                    entity.track_key,
                    entity.last_played_at,
                    entity.play_count
                ])?;
            }
            Ok(())
        })
    }

    /// Inserts listens in bulk.
    pub fn insert_events(&self, entities: &[ListeningEvent]) -> Result<()> {
        self.write(Change::ListeningEvents, |conn| {
            let mut stmt = conn.prepare(EVENT_INSERT)?;
            for entity in entities {
                stmt.execute(params_from_iter(event_params(entity)))?;
            }
            Ok(())
        })
    }

    /// Saves or replaces lyrics in bulk. Kotlin's list overload of `saveLyrics`.
    pub fn save_lyrics_many(&self, entities: &[Lyrics]) -> Result<()> {
        self.write(Change::Lyrics, |conn| {
            let mut stmt = conn.prepare(LYRICS_REPLACE)?;
            for entity in entities {
                stmt.execute(params_from_iter(lyrics_params(entity)))?;
            }
            Ok(())
        })
    }

    /// True when any user data has been saved.
    pub fn has_user_data(&self) -> Result<bool> {
        self.read(|conn| {
            conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM liked) OR EXISTS(SELECT 1 FROM playlists) \
                 OR EXISTS(SELECT 1 FROM history) OR EXISTS(SELECT 1 FROM saved_queue) \
                 OR EXISTS(SELECT 1 FROM lyrics) OR EXISTS(SELECT 1 FROM listening_events) \
                 OR EXISTS(SELECT 1 FROM song_analysis) OR EXISTS(SELECT 1 FROM song_language) \
                 OR EXISTS(SELECT 1 FROM eq_settings) OR EXISTS(SELECT 1 FROM eq_presets)",
                [],
                |row| row.get::<_, bool>(0),
            )
            .map_err(Into::into)
        })
    }
}

// Statements shared by single-row and bulk writes.

const LYRICS_REPLACE: &str = "INSERT OR REPLACE INTO lyrics \
    (trackKey, synced, plain, instrumental, found, fetchedAt, source) \
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)";
const EVENT_INSERT: &str = "INSERT INTO listening_events \
    (id, trackKey, startedAt, listenedMs, durationMs, outcome, contextName, radioCross) \
    VALUES (NULLIF(?1, 0), ?2, ?3, ?4, ?5, ?6, ?7, ?8)";
const ANALYSIS_REPLACE: &str = "INSERT OR REPLACE INTO song_analysis \
    (trackKey, modelVersion, embedding, chroma, analyzedAt, embeddingNorm) \
    VALUES (?1, ?2, ?3, ?4, ?5, ?6)";
const LOUDNESS_REPLACE: &str = "INSERT OR REPLACE INTO song_loudness \
    (trackKey, version, integratedLufs, samplePeak, measuredAt) VALUES (?1, ?2, ?3, ?4, ?5)";
const TRANSITIONS_REPLACE: &str = "INSERT OR REPLACE INTO song_transitions \
    (trackKey, version, decodedMs, audioStartMs, audioEndMs, outroStartMs, introBpm, introBeatMs, \
     introBeatConfidence, outroBpm, outroBeatMs, outroBeatConfidence, energy, `key`, keyConfidence, \
     introEnergy, outroEnergy, measuredAt) \
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)";
const LANGUAGE_REPLACE: &str =
    "INSERT OR REPLACE INTO song_language (trackKey, language, source) VALUES (?1, ?2, ?3)";

// Room binds a zero autoGenerate id as NULL, so SQLite assigns the next one; restored ids are kept.
fn autogen_id(id: i64) -> Option<i64> {
    (id != 0).then_some(id)
}

fn lyrics_params(entity: &Lyrics) -> Vec<&dyn ToSql> {
    vec![
        &entity.track_key,
        &entity.synced,
        &entity.plain,
        &entity.instrumental,
        &entity.found,
        &entity.fetched_at,
        &entity.source,
    ]
}

fn event_params(entity: &ListeningEvent) -> Vec<&dyn ToSql> {
    vec![
        &entity.id,
        &entity.track_key,
        &entity.started_at,
        &entity.listened_ms,
        &entity.duration_ms,
        &entity.outcome,
        &entity.context_name,
        &entity.radio_cross,
    ]
}

fn analysis_params(entity: &SongAnalysis) -> Vec<&dyn ToSql> {
    vec![
        &entity.track_key,
        &entity.model_version,
        &entity.embedding,
        &entity.chroma,
        &entity.analyzed_at,
        &entity.embedding_norm,
    ]
}

fn loudness_params(entity: &SongLoudness) -> Vec<&dyn ToSql> {
    vec![
        &entity.track_key,
        &entity.version,
        &entity.integrated_lufs,
        &entity.sample_peak,
        &entity.measured_at,
    ]
}

fn transitions_params(entity: &SongTransitions) -> Vec<&dyn ToSql> {
    vec![
        &entity.track_key,
        &entity.version,
        &entity.decoded_ms,
        &entity.audio_start_ms,
        &entity.audio_end_ms,
        &entity.outro_start_ms,
        &entity.intro_bpm,
        &entity.intro_beat_ms,
        &entity.intro_beat_confidence,
        &entity.outro_bpm,
        &entity.outro_beat_ms,
        &entity.outro_beat_confidence,
        &entity.energy,
        &entity.key,
        &entity.key_confidence,
        &entity.intro_energy,
        &entity.outro_energy,
        &entity.measured_at,
    ]
}

fn language_params(entity: &SongLanguage) -> Vec<&dyn ToSql> {
    vec![&entity.track_key, &entity.language, &entity.source]
}

fn all<T>(
    conn: &Connection,
    sql: &str,
    params: impl Params,
    map: fn(&Row<'_>) -> rusqlite::Result<T>,
) -> Result<Vec<T>> {
    let mut statement = conn.prepare(sql)?;
    let rows = statement.query_map(params, map)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

fn one<T>(
    conn: &Connection,
    sql: &str,
    params: impl Params,
    map: fn(&Row<'_>) -> rusqlite::Result<T>,
) -> Result<Option<T>> {
    conn.query_row(sql, params, map)
        .optional()
        .map_err(Into::into)
}

fn string_row(row: &Row<'_>) -> rusqlite::Result<String> {
    row.get(0)
}

fn count(row: &Row<'_>) -> rusqlite::Result<i32> {
    row.get(0)
}

fn liked(row: &Row<'_>) -> rusqlite::Result<Liked> {
    Ok(Liked {
        track_key: row.get("trackKey")?,
        liked_at: row.get("likedAt")?,
    })
}

fn playlist(row: &Row<'_>) -> rusqlite::Result<Playlist> {
    Ok(Playlist {
        id: row.get("id")?,
        name: row.get("name")?,
        created_at: row.get("createdAt")?,
    })
}

fn playlist_track(row: &Row<'_>) -> rusqlite::Result<PlaylistTrack> {
    Ok(PlaylistTrack {
        playlist_id: row.get("playlistId")?,
        track_key: row.get("trackKey")?,
        position: row.get("position")?,
    })
}

fn history(row: &Row<'_>) -> rusqlite::Result<History> {
    Ok(History {
        track_key: row.get("trackKey")?,
        last_played_at: row.get("lastPlayedAt")?,
        play_count: row.get("playCount")?,
    })
}

fn saved_queue(row: &Row<'_>) -> rusqlite::Result<SavedQueue> {
    Ok(SavedQueue {
        queue_keys: row.get("queueKeys")?,
        index: row.get("index")?,
        position_ms: row.get("positionMs")?,
        repeat_mode: row.get("repeatMode")?,
        shuffle: row.get("shuffle")?,
        base_keys: row.get("baseKeys")?,
        context_name: row.get("contextName")?,
        radio_seed: row.get("radioSeed")?,
    })
}

fn lyrics(row: &Row<'_>) -> rusqlite::Result<Lyrics> {
    Ok(Lyrics {
        track_key: row.get("trackKey")?,
        synced: row.get("synced")?,
        plain: row.get("plain")?,
        instrumental: row.get("instrumental")?,
        found: row.get("found")?,
        fetched_at: row.get("fetchedAt")?,
        source: row.get("source")?,
    })
}

fn local_lyrics_check(row: &Row<'_>) -> rusqlite::Result<LocalLyricsCheck> {
    Ok(LocalLyricsCheck {
        track_key: row.get("trackKey")?,
        audio_modified_sec: row.get("audioModifiedSec")?,
        sidecar_modified_sec: row.get("sidecarModifiedSec")?,
    })
}

fn listening_event(row: &Row<'_>) -> rusqlite::Result<ListeningEvent> {
    Ok(ListeningEvent {
        id: row.get("id")?,
        track_key: row.get("trackKey")?,
        started_at: row.get("startedAt")?,
        listened_ms: row.get("listenedMs")?,
        duration_ms: row.get("durationMs")?,
        outcome: row.get("outcome")?,
        context_name: row.get("contextName")?,
        radio_cross: row.get("radioCross")?,
    })
}

fn song_loudness(row: &Row<'_>) -> rusqlite::Result<SongLoudness> {
    Ok(SongLoudness {
        track_key: row.get("trackKey")?,
        version: row.get("version")?,
        integrated_lufs: row.get("integratedLufs")?,
        sample_peak: row.get("samplePeak")?,
        measured_at: row.get("measuredAt")?,
    })
}

fn song_transitions(row: &Row<'_>) -> rusqlite::Result<SongTransitions> {
    Ok(SongTransitions {
        track_key: row.get("trackKey")?,
        version: row.get("version")?,
        decoded_ms: row.get("decodedMs")?,
        audio_start_ms: row.get("audioStartMs")?,
        audio_end_ms: row.get("audioEndMs")?,
        outro_start_ms: row.get("outroStartMs")?,
        intro_bpm: row.get("introBpm")?,
        intro_beat_ms: row.get("introBeatMs")?,
        intro_beat_confidence: row.get("introBeatConfidence")?,
        outro_bpm: row.get("outroBpm")?,
        outro_beat_ms: row.get("outroBeatMs")?,
        outro_beat_confidence: row.get("outroBeatConfidence")?,
        energy: row.get("energy")?,
        key: row.get("key")?,
        key_confidence: row.get("keyConfidence")?,
        intro_energy: row.get("introEnergy")?,
        outro_energy: row.get("outroEnergy")?,
        measured_at: row.get("measuredAt")?,
    })
}

fn song_language(row: &Row<'_>) -> rusqlite::Result<SongLanguage> {
    Ok(SongLanguage {
        track_key: row.get("trackKey")?,
        language: row.get("language")?,
        source: row.get("source")?,
    })
}

fn eq_setting(row: &Row<'_>) -> rusqlite::Result<EqSetting> {
    Ok(EqSetting {
        scope: row.get("scope")?,
        key: row.get("key")?,
        gains: row.get("gains")?,
        saved_at: row.get("savedAt")?,
    })
}

fn eq_preset(row: &Row<'_>) -> rusqlite::Result<EqPreset> {
    Ok(EqPreset {
        id: row.get("id")?,
        name: row.get("name")?,
        gains: row.get("gains")?,
        created_at: row.get("createdAt")?,
    })
}

fn embedding_row(row: &Row<'_>) -> rusqlite::Result<EmbeddingRow> {
    Ok(EmbeddingRow {
        track_key: row.get(0)?,
        embedding: row.get(1)?,
    })
}

fn mood_input_row(row: &Row<'_>) -> rusqlite::Result<MoodInputRow> {
    Ok(MoodInputRow {
        track_key: row.get(0)?,
        embedding: row.get(1)?,
        embedding_norm: row.get(2)?,
    })
}

fn mood_row(row: &Row<'_>) -> rusqlite::Result<MoodRow> {
    Ok(MoodRow {
        track_key: row.get(0)?,
        exact: row.get(1)?,
        scores: row.get(2)?,
    })
}

fn styles_row(row: &Row<'_>) -> rusqlite::Result<StylesRow> {
    Ok(StylesRow {
        track_key: row.get(0)?,
        top: row.get(1)?,
    })
}

fn lyrics_text_row(row: &Row<'_>) -> rusqlite::Result<LyricsTextRow> {
    Ok(LyricsTextRow {
        track_key: row.get(0)?,
        plain: row.get(1)?,
        synced: row.get(2)?,
        instrumental: row.get(3)?,
    })
}

fn outcome_count(row: &Row<'_>) -> rusqlite::Result<OutcomeCount> {
    Ok(OutcomeCount {
        track_key: row.get(0)?,
        outcome: row.get(1)?,
        total: row.get(2)?,
    })
}

fn cross_count(row: &Row<'_>) -> rusqlite::Result<CrossCount> {
    Ok(CrossCount {
        outcome: row.get(0)?,
        total: row.get(1)?,
    })
}

fn play_count(row: &Row<'_>) -> rusqlite::Result<PlayCount> {
    Ok(PlayCount {
        track_key: row.get(0)?,
        play_count: row.get(1)?,
    })
}

fn event_start(row: &Row<'_>) -> rusqlite::Result<EventStart> {
    Ok(EventStart {
        track_key: row.get(0)?,
        started_at: row.get(1)?,
    })
}

fn recent_listen(row: &Row<'_>) -> rusqlite::Result<RecentListen> {
    Ok(RecentListen {
        track_key: row.get(0)?,
        started_at: row.get(1)?,
        outcome: row.get(2)?,
    })
}

fn listen_row(row: &Row<'_>) -> rusqlite::Result<ListenRow> {
    Ok(ListenRow {
        track_key: row.get(0)?,
        started_at: row.get(1)?,
        listened_ms: row.get(2)?,
        outcome: row.get(3)?,
        context_name: row.get(4)?,
    })
}

fn flow_traits(row: &Row<'_>) -> rusqlite::Result<FlowTraits> {
    Ok(FlowTraits {
        track_key: row.get(0)?,
        intro_bpm: row.get(1)?,
        intro_beat_confidence: row.get(2)?,
        outro_bpm: row.get(3)?,
        outro_beat_confidence: row.get(4)?,
        energy: row.get(5)?,
        key: row.get(6)?,
        key_confidence: row.get(7)?,
    })
}

/// PlaylistOrder.reordered from Database.kt: keep the shown keys once, in the given order, then
/// append the keys the screen didn't show in their old order.
fn reordered(current: &[String], shown: &[String]) -> Vec<String> {
    let mut placed = Vec::new();
    for key in shown {
        if !placed.contains(key) {
            placed.push(key.clone());
        }
    }
    let mut order = placed.clone();
    for key in current {
        if !placed.contains(key) {
            order.push(key.clone());
        }
    }
    order
}
