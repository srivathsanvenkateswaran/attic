# Windows and Linux review

The macOS build is the one that runs and is checked on a Mac. Windows and Linux share every crate
with it, so most of Attic is the same code on all three. This page lists what differs per system,
what a code review has found so far, and what still needs a real machine. It is the plan for the
Windows and Linux round, which starts when macOS is done.

## What differs per system

| Area | macOS | Windows | Linux |
|---|---|---|---|
| Window chrome | transparent title bar, 28 pt title strip | system title bar, title strip 0 tall | system title bar, title strip 0 tall |
| App menu | menu bar (muda `init_for_nsapp`) | opened from the rail's mark | opened from the rail's mark |
| Now Playing and media keys | MPNowPlayingInfoCenter (souvlaki) | SMTC (souvlaki, needs the HWND) | MPRIS over D-Bus (souvlaki, zbus) |
| Menu-bar or tray mini player | status item, template icon | tray icon, coloured 32 px | AppIndicator, GTK 3 |
| Audio output | CoreAudio (cpal) | WASAPI shared mode (cpal) | ALSA, PulseAudio or PipeWire through ALSA (cpal) |
| Power for analysis | `pmset -g batt` | GetSystemPowerStatus | /sys/class/power_supply |
| Background priority | QoS utility | THREAD_MODE_BACKGROUND_BEGIN | nice 10 |
| App data | ~/Library/Application Support/Attic | %APPDATA%\attic\Attic | $XDG_DATA_HOME/attic |
| Opening files from other apps | Apple Event (kAEOpenDocuments) | command line, single instance | command line, single instance |
| Packaging | Attic.app, ad-hoc signed | zip and Inno Setup installer | AppDir, AppImage, .deb notes |

## Findings so far

| # | Finding | Systems | State |
|---|---|---|---|
| W1 | Fallback fonts for Tamil, Devanagari, CJK, symbols and emoji are loaded only from macOS paths (`attic-kit/src/theme.rs`); egui has no system font fallback, so those titles render as boxes | Windows, Linux | open |
| W2 | The folder-permission message has only macOS wording (`desktop_empty_folder_denied_body_macos`) | Windows, Linux | open |
| W3 | "Show in folder" needs a per-system command: `open -R`, `explorer /select,`, the FileManager1 D-Bus call or `xdg-open` on the parent | all | `attic_platform::reveal` now runs on a worker thread on every system. Windows selects through `SHOpenFolderAndSelectItems` on a `dunce::simplified` path, so `\\?\` prefixes, spaces and commas work; Linux uses FileManager1 with an `xdg-open` fallback. Worker failures are logged and reach the snackbar through `try_take_error`; needs a real machine to check each file manager's selection |
| W4 | The tray icon on Linux needs `gtk::init` and a GTK main loop on its own thread; winit runs none | Linux | Dropped GTK and libappindicator. `tray-icon` uses its KSNI backend on Linux, whose D-Bus service runs on a worker thread and sends a left click on activate; muda has no GTK feature there and the kit draws the menu. Tray creation catches errors and panics on every system, so a missing service leaves no tray instead of crashing. Needs a real Linux desktop to confirm the icon and click |
| W5 | The app menu from the rail's mark should be drawn with the kit's menu: muda's popup needs a GTK window on Linux | Windows, Linux | `app/app_menu.rs` draws the same item table as the native menu with `attic_kit::foundation::menu`, flattened Repeat children and wheel paging; no GTK popup; needs a real machine to check placement and shortcuts |
| W6 | The output stream asks for a fixed 256-frame buffer with no fallback; WASAPI shared mode can refuse it and ALSA tends to drop out at 5 ms | Windows, Linux | fixing (audio task) |
| W7 | Unplugging headphones kept playing on the speakers; Android pauses | all | fixing (audio task) |
| W8 | Files opened from other apps never reached the app | all | wired in `main` and pumped each frame; bundle checked with `open -a` on macOS: first launch and an already-running app both received the fixture path after re-registering the Apple Event handler at `NSApplicationWillFinishLaunching`; the descriptor list is 1-based. The primary now acknowledges each forwarded request and the forwarder waits up to two seconds for it; a pathless launch sends an explicit show request that restores and focuses the window. Windows also treats `PermissionDenied` as a name conflict and retries forwarding before giving up, calls `AllowSetForegroundWindow`, and uses a stable FNV-1a socket hash. `main` uses `args_os`, and Linux includes `ATTIC_HOME` in the socket name so screenshot runs stay separate. Windows and Linux still need a real machine to check file associations and the foreground handoff |

## To review in the Windows and Linux round

- Every `cfg(target_os)` branch in the workspace (`grep -rn 'cfg(.*target_os' desktop/crates`), against the table above.
- The keyboard table in `attic-app/src/app/keys.rs`: Ctrl where macOS uses ⌘, and no shortcut that Windows or a Linux desktop reserves (Alt+F4, Super).
- File dialogs (rfd): the XDG portal on Linux, called off the UI thread.
- Paths: long paths and non-ASCII folder names on Windows, symlinked music folders on Linux.
- The CI workflow `.github/workflows/desktop.yml` against `desktop/docs/LINUX.md` and the Windows bundle script.
- The licence bundle on each system.

## Needs a real machine

Listening tests (gapless joins, crossfades, the equaliser), media keys and the system media panel,
the tray or AppIndicator, file associations and "Open with", the installers, HiDPI scaling, and
analysis speed under each system's background priority.
