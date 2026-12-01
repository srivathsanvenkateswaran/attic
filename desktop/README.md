# Attic for desktop

Attic for desktop plays the music files on your computer, the way Attic for Android plays the ones
on your phone: no account, no streaming, no ads, and it works offline. It is written in Rust with
egui and has the features of Attic 1.3 for Android, except the ones that need a phone or a car,
drawn in the Expressive style for a mouse, a keyboard and a large window.

The macOS app is the one that has been built and run: as a release `Attic.app`, against a test
music library, with a screenshot of every screen, and used by hand on an Apple silicon Mac. The
Windows and Linux builds pass the full test suite in CI, and CI builds their installers, but they
haven't been run on a real machine yet. The latest GitHub Release has a download for every system
([Install](#install)), or you can build it yourself ([Build and run](#build-and-run)).

## Install

Download the file for your system from the latest GitHub Release. These links always reach the
newest one:

| System | Download | Needs |
|---|---|---|
| macOS | [Attic-macos-arm64.dmg](https://github.com/srivathsanvenkateswaran/attic/releases/latest/download/Attic-macos-arm64.dmg) | Apple silicon, macOS 13.4 or later |
| Windows | [Attic-windows-x64-setup.exe](https://github.com/srivathsanvenkateswaran/attic/releases/latest/download/Attic-windows-x64-setup.exe) (installer) or [Attic-windows-x64.zip](https://github.com/srivathsanvenkateswaran/attic/releases/latest/download/Attic-windows-x64.zip) (portable) | x64, Windows 10 version 2004 (19041) or later |
| Linux | [Attic-linux-x86_64.AppImage](https://github.com/srivathsanvenkateswaran/attic/releases/latest/download/Attic-linux-x86_64.AppImage) | x86_64, glibc 2.39 or later |

[Attic-desktop-SHA256SUMS.txt](https://github.com/srivathsanvenkateswaran/attic/releases/latest/download/Attic-desktop-SHA256SUMS.txt) has the SHA-256 checksum of
each file.

**macOS.** Open the disk image and drag Attic to Applications. The app is signed ad-hoc and not
notarised, so macOS blocks it the first time you open it. On macOS 15 and later, open System
Settings > Privacy & Security after that first try and click Open Anyway. On macOS 13 and 14 you
can also Control-click Attic and choose Open.

**Windows.** The installer needs no administrator rights. It installs Attic for your account under
`%LOCALAPPDATA%\Programs\Attic`, adds a Start menu entry, and adds Attic to "Open with" for audio
files without making it the default player. The zip is a portable folder: unzip it and run
`attic.exe`. Attic is not code-signed, so SmartScreen may warn you; click "More info", then "Run
anyway".

**Linux.** The AppImage is built on Ubuntu 24.04. Make it executable and run it:

```
chmod +x Attic-linux-x86_64.AppImage
./Attic-linux-x86_64.AppImage
```

The tray icon and its mini player need a Status Notifier host in the panel.
[docs/LINUX.md](docs/LINUX.md) says what each desktop needs.

On first launch, add your music folders. Nothing leaves the computer except lyrics lookups
([Privacy](#privacy)).

Only the macOS app has been used by a person so far. The Windows and Linux downloads pass the test
suite and are built in CI, but nobody has run them on a real machine yet, so
[reports from those systems](https://github.com/srivathsanvenkateswaran/attic/issues) are welcome.

## What it does

[PARITY.md](PARITY.md) lists every Attic 1.3 feature and where the desktop app implements it.

**Plays your library**
- Home, Search and Library, with album, artist and playlist pages, in a window with a navigation
  rail at the side and a player bar along the bottom
- Now Playing tinted from the cover art, beside the queue or the lyrics
- Shuffle, repeat, and a queue you reorder by dragging
- Favourites and your own playlists, stored on the computer
- MP3, M4A, AAC, ALAC, FLAC, Ogg, Opus, WAV and AIFF files
- Dark and light themes, or follow the system
- One style, Expressive. Comfort and the style picker are Android only
- A right click on a song, or its ⋮ button, opens its menu: Play next, Add to queue and the rest.
  There is no swipe to queue on desktop

**Finds what to play next, offline**
- Song radio, which keeps ten similar songs in the queue
- Instant mixes, Mixes and Mood mixes on Home, changing daily, with your mood, genre and language
  picks in Settings > Moods
- "On repeat", "Haven't heard in a while" and "Newly added" shelves
- Smart shuffle on playlists and Favourites
- Genres from your files' tags or from song analysis, and radio from any genre
- Radio stays in the language you're listening to and plays one version of a song
- Learns from skips, finishes and likes in a listening log kept on the computer

**Plays it the way you set it**
- Transitions: off, a crossfade of 2 to 12 seconds, or Smart
- Volume levelling from ReplayGain tags or the loudness measured during analysis
- The ten-band equaliser with eleven presets and your own, and a setting of its own for any song
  or album

**Keeps playing outside the window**
- On macOS, a mini player in the menu bar with the current song, controls and five recent albums.
  On Windows and Linux it opens from a tray icon
- The keyboard's media keys, headset buttons and the system's Now Playing controls work whether or
  not the window has focus
- Playback pauses when the headphones or speaker it is playing on goes away
- On macOS, closing the window leaves the music playing; the Dock icon brings it back

**Shows lyrics, then keeps them**
- Synced lyrics highlight the current line, and clicking a line jumps to it
- Reads `.lrc` files beside your songs and lyrics in their tags, with no network
- Downloads the rest from [LRCLIB](https://lrclib.net), one song or the whole library, when you
  ask

**Your library and your data**
- Music comes from folders you add. A computer has no media index like Android's, so Attic scans
  the folders itself and watches them for new and removed files
- The same tag cleanup as on Android: titles from YouTube downloads, one artist page for every
  spelling of a name, folder playlists, and Various Artists credited to the real performers
- Song analysis runs on the computer, at low priority, and only while it is on mains power. A
  laptop on battery waits for the charger unless you start analysis by hand
- Backup files move between Android and desktop both ways: a file made on a phone restores on a
  computer, and the other way. A song matches by its path from the music folder down, so
  `Music/Hindi/Kabira.mp3` on the phone is the same song as `Hindi/Kabira.mp3` inside a folder
  named `Music` on the computer. The format is in [docs/backup.md](../docs/backup.md)
- Sleep timer, the Recap with its shareable cards, and song language corrections
- Drop audio files on the window to play them, or a folder to add it to the library

## Keyboard shortcuts

On Windows and Linux, Ctrl replaces ⌘ and Alt replaces ⌥.

| Shortcut | Action |
|---|---|
| Space | Play or pause |
| ⌘→ / ⌘← | Next / previous |
| ⇧⌘→ / ⇧⌘← | Seek forward / back 10 seconds |
| ⌘↑ / ⌘↓ | Volume up / down |
| ⌥⌘↓ (Ctrl+Shift+M on Windows and Linux) | Mute |
| ⌘S / ⌘R / ⌘L | Shuffle / repeat / add to Favourites |
| ⌘1 / ⌘2 / ⌘3 | Home / Search / Library |
| ⌘F | Search |
| ⌘, | Settings |
| ⌘O | Add music folder |
| ⌥⌘R | Rescan library |
| ⌘N | New playlist |
| ⌘[ | Back |
| ⇧⌘P / ⇧⌘U / ⇧⌘L | Now Playing / queue / lyrics |
| ⇧⌘E / ⇧⌘T | Equaliser / sleep timer |
| Esc | Close the topmost menu, dialog or overlay |
| ⌘+ / ⌘− / ⌘0 | Zoom in / out / back to 100% |
| ⌃⌘F (F11 on Windows and Linux) | Full screen |

The full table, with list navigation and reordering keys, is under Input › Keyboard in
[DESIGN.md](DESIGN.md).

## Privacy

The desktop app keeps the Android app's rule: nothing leaves the computer except lyrics lookups.
When you download lyrics, Attic sends the song's title, artist, album and length to lrclib.net,
with the app's version and homepage in the User-Agent. Playback, song analysis and mood scoring
never touch the network, and ONNX Runtime's usage reporting is turned off.
[PRIVACY.md](../PRIVACY.md) is the full policy.

## System requirements

| System | Needs | State |
|---|---|---|
| macOS | 13.4 or later, the minimum of the bundled ONNX Runtime. The download is for Apple silicon | Built and used by hand on an Apple silicon Mac. The app is signed ad-hoc and not notarised |
| Windows | Windows 10 version 2004 (19041) or later, x64 | Passes the test suite and builds its installer in CI; not yet run on a Windows machine |
| Linux | x86_64. The AppImage is built on Ubuntu 24.04, for glibc 2.39 and later | Passes the test suite and builds its AppImage in CI; not yet run on a Linux machine |

## Build and run

Attic Desktop needs Rust 1.90+. The desktop workspace lives in `desktop/`, and the analysis models
come from `app/src/main/assets/`, so build from a full checkout of the repository.

### macOS

```
desktop/scripts/build.sh test
desktop/scripts/bundle-macos.sh
```

The first command is the merge gate: formatting, Clippy and all workspace tests. The second builds
a release app and signs it ad-hoc; the app lands in `desktop/dist/Attic.app`. Pass `debug` to the
bundle script for a debug build, or set `ATTIC_TARGET` to use a different Cargo target folder.
`ATTIC_BUILD_NUMBER` sets the bundle's build number.

`build.sh` also takes `check`, `build` and `run`. Its full log goes to `desktop/.build/`.

The app is signed ad-hoc and not notarised, like the one in the release disk image. On any Mac
other than the one that built it, Gatekeeper blocks the first open; [Install](#install) has the
steps to allow it.

The first time Attic reads a music folder, macOS may ask whether it can. If you said no, allow it
in System Settings > Privacy & Security > Files and Folders.

### Windows

Build on Windows with the MSVC toolchain, Rust 1.90+ and PowerShell. Run the script from a Visual
Studio Developer PowerShell, or set `VCToolsRedistDir` to the VC Redist folder first:

```
desktop\scripts\bundle-windows.ps1
```

This builds `attic.exe` in release mode, copies `vcruntime140.dll`, `vcruntime140_1.dll` and
`msvcp140.dll` from `$env:VCToolsRedistDir\x64\Microsoft.VC143.CRT`, along with the analysis models
and the licence notices, into `desktop\dist\Attic`, and zips that folder as
`desktop\dist\Attic-windows-x64.zip`. Set `ATTIC_TARGET` to use a different Cargo target folder.
The models sit in `assets` beside the executable; `ATTIC_ASSETS` can point somewhere else.
`licences\vcruntime-NOTICE.txt` covers the three Microsoft DLLs.

`packaging\windows\Attic.iss` is the Inno Setup 6 installer script. After bundling, run
`ISCC desktop\packaging\windows\Attic.iss`. It installs under `%LOCALAPPDATA%\Programs\Attic`, adds
a Start menu entry, and registers the audio types in `OpenWithProgids`, so Attic appears in "Open
with" without becoming the default player. The installer needs Windows 10 version 2004 (19041) or
later: the Windows ONNX Runtime build links DXCORE.

The tray popover opens above the tray, and the app menu opens from the mark at the top of the rail;
Windows has no native menu bar. `packaging\windows\make_icon.py` rebuilds the executable icon and
the coloured tray icon from the macOS 1024 px PNG with Pillow.

Closing the window with the close button, Alt+F4 or Ctrl+W hides Attic in the tray and keeps the
music playing. Use Open or a left click on the tray icon to bring the window back; Quit in the app
menu or Ctrl+Q ends the app, and closing quits if no tray icon could be created.

### Linux

```
desktop/scripts/build.sh test
desktop/scripts/bundle-linux.sh release
```

The bundle script fills `desktop/dist/Attic.AppDir` with the app, the analysis models, the desktop
file, the icons, the metainfo and the licences. When `appimagetool` is on PATH, or named by
`APPIMAGETOOL`, it also writes `desktop/dist/Attic-<version>-<arch>.AppImage`. The build and
runtime packages for Ubuntu and Fedora, the tray on GNOME and KDE, X11 and Wayland, and the Debian
package are in [docs/LINUX.md](docs/LINUX.md). On Linux, as on Windows, the app menu opens from the
mark at the top of the rail.

Closing the window hides Attic in the tray while the music keeps playing; Open or a left click on
the tray icon brings it back, and Quit or Ctrl+Q ends the app. Without a Status Notifier host the
tray icon may be missing, in which case closing the window quits.

### Running outside the bundle

Set `ATTIC_HOME` to keep the database, cache and settings outside the system folders:

```
ATTIC_HOME=/tmp/attic-data open desktop/dist/Attic.app
```

`ATTIC_ASSETS` points at a folder with the analysis models when running the binary outside the
bundle; inside the bundle they are found in `Contents/Resources/assets`, and on Linux in
`usr/share/attic/assets` beside `usr/bin`.

[docs/CI.md](docs/CI.md) describes the GitHub Actions workflow that runs the gate on macOS, Windows
and Ubuntu and bundles each system.

## Where your data lives

| | Database and log | Cache |
|---|---|---|
| macOS | `~/Library/Application Support/app.attic.Attic` | `~/Library/Caches/app.attic.Attic` |
| Windows | `%APPDATA%\attic\Attic\data` | `%LOCALAPPDATA%\attic\Attic\cache` |
| Linux | `$XDG_DATA_HOME/attic`, usually `~/.local/share/attic` | `$XDG_CACHE_HOME/attic`, usually `~/.cache/attic` |

The database is `attic.db`. With `ATTIC_HOME` set, the folders are `$ATTIC_HOME/data`,
`$ATTIC_HOME/cache` and `$ATTIC_HOME/config`. Your music files are never changed.

Release builds write a rotating log to `attic.log` in the data folder. The file is capped at 1 MiB
and keeps one previous copy as `attic.log.1`. Debug builds log to the terminal.

Language labels can be supplied in `language-labels.tsv` in the data folder beside `attic.db`, one
`path<TAB>language` pair per line. Android reads the same file name from its external files folder.
The file is imported at launch; corrections made in the app are kept.

## Not tested yet

- Windows and Linux haven't been run on a real machine. They share every crate with macOS, but the
  parts each system does its own way have only been reviewed in code: audio output, media keys and
  the system media panel, the tray, file dialogs, "Open with", the installers, fonts for non-Latin
  titles, and HiDPI scaling. [docs/PLATFORM-REVIEW.md](docs/PLATFORM-REVIEW.md) lists what differs
  per system and what still needs a machine.
- On Linux under Wayland, a tray click or a media key can't bring the window forward, and dropping
  files on the window does nothing ([docs/LINUX.md](docs/LINUX.md)).
- Emoji in titles don't render in colour on macOS.

## Reporting a problem

Open an issue at
[github.com/srivathsanvenkateswaran/attic/issues](https://github.com/srivathsanvenkateswaran/attic/issues)
and say which system and version you ran it on. Reports from Windows and Linux help most right now.
A release build's `attic.log`, from the data folder above, shows what the app was doing. It can
contain the paths of your music files, so read it before you attach it. For a security problem, follow
[SECURITY.md](../SECURITY.md) instead of filing a public issue.
