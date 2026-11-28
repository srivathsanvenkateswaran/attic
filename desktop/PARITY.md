# Parity with Attic 1.3 for Android

Every feature the Android README lists for 1.3, where the desktop app implements it, and how far it
has been checked on macOS.

Status:

- **checked**: seen working in the running macOS app. The final pass on 28 November 2026 ran every
  screen of a debug build against the test music in `crates/attic-library/tests/fixtures`, on a
  fresh data folder and again on a second launch with the same data; the release `Attic.app` was
  also launched, and a file was opened into it with `open -a`.
- **ported**: the logic is in the desktop code with its tests, and the screen that reaches it was
  checked, but the behaviour itself needs real music or real hardware to see (listening tests,
  media keys, a device being unplugged, analysis over a real library).
- **n/a**: no desktop equivalent; the row says what replaces it.

Windows and Linux share all of this code, but neither has run on a real machine yet;
[docs/PLATFORM-REVIEW.md](docs/PLATFORM-REVIEW.md) lists what still needs one.

## Plays your library

| Feature | Desktop | Status |
|---|---|---|
| Home, Search and Library, with album, artist and playlist screens | `screens/home.rs`, `search.rs`, `library.rs`, `collections/` | checked |
| Mini player and full Now Playing tinted from the cover | player bar (`attic_kit::player_bar`), `screens/now_playing.rs`, Palette seed (`attic_kit::color::palette`) | checked; the tint is covered by the palette tests, since the test music has no cover art |
| Shuffle, repeat, queue with drag to reorder and remove | `services/player/`, `attic_core::physical_shuffle`, `screens/queue.rs` | checked |
| Swipe a row to add it to the queue | right-click menu and the row's ⋮ menu: Play next, Add to queue (no swipe on desktop) | checked |
| Favourites and playlists | `services/user_data.rs`, `screens/collections/`, `screens/dialogs.rs` | checked |
| MP3, M4A, FLAC, Ogg, Opus and WAV (plus AAC, ALAC, AIFF) | `attic-audio::decode`, `attic-opus` | ported; decoder tests cover every format |
| Dark and light themes, or follow the system | store `theme_mode`, `attic_kit::theme` | checked |
| Two styles | n/a: desktop is Expressive only (owner's decision) | n/a |
| Large-window layouts: rail, player bar, two panes, Space, Esc, right-click menus | `shell/`, `attic_kit::navigation_rail`, `app/keys.rs` | checked |
| Haptics | n/a: no haptics on a computer | n/a |

## Finds what to play next, offline

| Feature | Desktop | Status |
|---|---|---|
| Song radio keeping ten similar songs queued | `attic_radio::radio_engine`, `services/radio.rs`, `PlayerRadioFeed` | ported; an end-to-end test keeps the queue filled from analysed songs |
| Instant mixes (nine tiles, daily) | `attic_radio::speed_dial`, `services/home.rs` | checked |
| Mixes from played and liked songs (k-means, daily) | `attic_radio::taste_mixes`, `services/home.rs` | ported; needs a listening history larger than the test music |
| Mood mixes (seven moods, picks in Settings > Moods) | `attic_radio::mood_mixes`, `services/home.rs`, `screens/moods.rs` | ported; the mood page and the picks were checked, a mix needs at least eight analysed songs |
| On repeat, Haven't heard in a while, Newly added | `attic_radio::home_shelves` | checked |
| Smart shuffle on playlists and Favourites | `attic_core::smart_shuffle`, `services/player/` | ported |
| Genres from tags or analysis styles, genre radio | `services/genres.rs`, `services/radio.rs` | checked (genre page); genre and mood radio ported |
| Language rule and one version per song | `attic_radio::radio_engine`, `attic_analysis::melody` | ported |
| Learns from skips, finishes and likes | `attic_core::listen_tracker`, store `listening_events` | ported |

## Plays it the way you set it

| Feature | Desktop | Status |
|---|---|---|
| Transitions: off, crossfade 2–12 s, smart | `attic_audio::transitions`, engine overlap | ported; needs a listening test |
| Volume levelling from ReplayGain or measured loudness | `attic_audio::levelling`, `services/equaliser.rs` | ported |
| Ten-band equaliser, eleven presets and your own | `attic_audio::eq`, `screens/equaliser.rs` | checked |
| Per-song and per-album equaliser, pill on Now Playing | `services/equaliser.rs` (`curve_for`, `pill_for`), song menu Equaliser row | checked |
| Equaliser inside the audio path, through crossfades | per-voice effect chain in `attic_audio::engine` | ported; needs a listening test |
| Settings > Playback > Equaliser page | `screens/equaliser.rs` | checked |

## Keeps playing outside the app

| Feature | Desktop | Status |
|---|---|---|
| Background playback, lock screen and notification controls | macOS Now Playing and media keys (`attic_platform::media_controls`) | ported; needs the media keys pressed on a Mac |
| Media buttons, pause when audio is taken | media keys; pause when the output device goes away (engine) | ported; needs headphones unplugged |
| Home-screen widget | menu-bar mini player (`attic_platform::tray`, `screens/mini_player.rs`) | checked |
| Android Auto | n/a: no car platform on desktop | n/a |

## Lyrics

| Feature | Desktop | Status |
|---|---|---|
| Synced lyrics, click a line to seek | `attic_core::lrc`, `screens/lyrics.rs` | checked (the lyrics view and its download prompt); line sync and seeking are covered by tests |
| Lyrics from .lrc files and tags | `attic_library::lyrics_files`, `services/lyrics.rs` | ported |
| Download one song or the whole library from LRCLIB | `attic_lyrics::lrclib`, `services/lyrics.rs` | ported; tests use a local stub of LRCLIB |

## Tags, library and data

| Feature | Desktop | Status |
|---|---|---|
| Title cleanup, artist folders, folder playlists, Various Artists | `attic_core::{title_cleaner, library_scope, library_builder}` | checked (folder playlist page); the rules are covered by the ported Android tests |
| Library from music folders (desktop has no media index) | `attic_library::{roots, scan, watch}`, `services/library.rs`, `screens/first_run.rs` | checked |
| Song analysis on device, only on mains power | `attic_analysis`, `services/analysis.rs` | ported; an end-to-end test analyses a fixture song |
| Song language corrections and language-labels.tsv import | `services/user_data.rs` | checked (language picker); the import is covered by tests |
| Backup and restore in Android's format | `attic_core::backup`, `services/backup.rs`, `screens/dialogs.rs` | checked (confirm and result dialogs); a headless test saves and restores into a fresh store |
| Sleep timer | `attic_core::sleep_timer`, `services/player/`, `screens/dialogs.rs` | checked |
| Recap with story and shareable cards | `attic_radio::recap`, `services/recap.rs`, `screens/recap/` | checked (page, story and a saved 1080×1920 card, on first and second launch) |
| Open with (files from outside the library) | `attic_core::open_with`, `attic_platform::open_files`, drag and drop | checked (`open -a` into the bundle, while closed and while running) |
| Share a song | share dialog: Show in Finder, copy file, save a copy | checked |
| Open-source licences | `desktop/licences/`, `model/settings/licences.rs` | checked |
