# Parity with Attic 1.3 for Android

Every feature the Android README lists for 1.3, where the desktop app implements it, and whether it
has been checked in the running macOS app. "Ported" means the logic and its Android tests are in the
desktop code; "Checked" means it was seen working in the app (screenshot or listening test).

Status: **ported** · **screen** (drawn, not yet wired) · **checked** · **n/a** (no desktop equivalent,
with what replaces it).

## Plays your library

| Feature | Desktop | Status |
|---|---|---|
| Home, Search and Library, with album, artist and playlist screens | `screens/home.rs`, `search.rs`, `library.rs`, `collections.rs` | screen |
| Mini player and full Now Playing tinted from the cover | player bar (`attic_kit::player_bar`), `screens/now_playing.rs`, Palette seed (`attic_kit::color::palette`) | screen |
| Shuffle, repeat, queue with drag to reorder and remove | `services/player/`, `attic_core::physical_shuffle`, `screens/queue.rs` | ported |
| Swipe a row to add it to the queue | right-click menu and the row's ⋮ menu: Play next, Add to queue (DESIGN.md: no swipe on desktop) | screen |
| Favourites and playlists | `services/user_data.rs`, `screens/collections.rs`, `screens/dialogs.rs` | ported |
| MP3, M4A, FLAC, Ogg, Opus and WAV (plus AAC, ALAC, AIFF) | `attic-audio::decode`, `attic-opus` | ported |
| Dark and light themes, or follow the system | store `theme_mode`, `attic_kit::theme` | ported |
| Two styles | n/a: desktop is Expressive only (owner's decision) | n/a |
| Large-window layouts: rail, player bar, two panes, Space, Esc, right-click menus | `shell/`, `attic_kit::navigation_rail`, `app/keys.rs` | screen |
| Haptics | n/a: no haptics on a computer | n/a |

## Finds what to play next, offline

| Feature | Desktop | Status |
|---|---|---|
| Song radio keeping ten similar songs queued | `attic_radio::radio_engine`, `services/radio.rs`, `PlayerRadioFeed` | ported |
| Instant mixes (nine tiles, daily) | `attic_radio::speed_dial`, `services/home.rs` | ported |
| Mixes from played and liked songs (k-means, daily) | `attic_radio::taste_mixes`, `services/home.rs` | ported |
| Mood mixes (seven moods, picks in Settings > Moods) | `attic_radio::mood_mixes`, `services/home.rs`, `screens/moods.rs` | ported |
| On repeat, Haven't heard in a while, Newly added | `attic_radio::home_shelves` | ported |
| Smart shuffle on playlists and Favourites | `attic_core::smart_shuffle`, `services/player/` | ported |
| Genres from tags or analysis styles, genre radio | `services/genres.rs`, `services/radio.rs` | ported |
| Language rule and one version per song | `attic_radio::radio_engine`, `attic_analysis::melody` | ported |
| Learns from skips, finishes and likes | `attic_core::listen_tracker`, store `listening_events` | ported |

## Plays it the way you set it

| Feature | Desktop | Status |
|---|---|---|
| Transitions: off, crossfade 2–12 s, smart | `attic_audio::transitions`, engine overlap | ported |
| Volume levelling from ReplayGain or measured loudness | `attic_audio::levelling`, `services/equaliser.rs` | ported |
| Ten-band equaliser, eleven presets and your own | `attic_audio::eq`, `screens/equaliser.rs` | screen |
| Per-song and per-album equaliser, pill on Now Playing | `services/equaliser.rs` (`curve_for`, `pill_for`) | ported |
| Equaliser inside the audio path, through crossfades | per-voice effect chain in `attic_audio::engine` | ported |
| Settings > Playback > Equaliser page | `screens/equaliser.rs` | screen |

## Keeps playing outside the app

| Feature | Desktop | Status |
|---|---|---|
| Background playback, lock screen and notification controls | macOS Now Playing and media keys (`attic_platform::media_controls`) | ported |
| Media buttons, pause when audio is taken | media keys; pause when the output device goes away (engine) | ported |
| Home-screen widget | menu-bar mini player (`attic_platform::tray`, `screens/mini_player.rs`) | screen |
| Android Auto | n/a: no car platform on desktop | n/a |

## Lyrics

| Feature | Desktop | Status |
|---|---|---|
| Synced lyrics, click a line to seek | `attic_core::lrc`, `screens/lyrics.rs` | screen |
| Lyrics from .lrc files and tags | `attic_library::lyrics_files`, `services/lyrics.rs` | ported |
| Download one song or the whole library from LRCLIB | `attic_lyrics::lrclib`, `services/lyrics.rs` | ported |

## Tags, library and data

| Feature | Desktop | Status |
|---|---|---|
| Title cleanup, artist folders, folder playlists, Various Artists | `attic_core::{title_cleaner, library_scope, library_builder}` | ported |
| Library from music folders (desktop has no media index) | `attic_library::{roots, scan, watch}`, `services/library.rs`, `screens/first_run.rs` | ported |
| Song analysis on device, only on mains power | `attic_analysis`, `services/analysis.rs` | ported |
| Song language corrections and language-labels.tsv import | `services/user_data.rs` | ported |
| Backup and restore in Android's format | `attic_core::backup`, `services/backup.rs`, `screens/dialogs.rs` | ported |
| Sleep timer | `attic_core::sleep_timer`, `services/player/`, `screens/dialogs.rs` | ported |
| Recap with story and shareable cards | `attic_radio::recap`, `services/recap.rs`, `screens/recap.rs` | screen |
| Open with (files from outside the library) | `attic_core::open_with`, drag and drop; Finder "Open With" still to wire | ported |
| Share a song | share dialog: save image, copy, reveal in Finder | screen |
| Open-source licences | `desktop/licences/`, `model/settings/licences.rs` | screen |
