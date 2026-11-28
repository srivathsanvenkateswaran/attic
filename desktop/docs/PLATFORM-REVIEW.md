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
| Now Playing and media keys | MPNowPlayingInfoCenter (souvlaki) | SMTC (souvlaki, needs the HWND) | Attic's MPRIS service on zbus: live Position, Seeked, per-song trackid |
| Menu-bar or tray mini player | status item, template icon | tray icon, coloured 32 px | Status Notifier Item over D-Bus (ksni), 18 px |
| Audio output | CoreAudio (cpal) | WASAPI shared mode (cpal) | PipeWire first, ALSA fallback (cpal's `pipewire` feature) |
| Power for analysis | `pmset -g batt` | GetSystemPowerStatus | /sys/class/power_supply |
| Background priority | QoS utility | THREAD_MODE_BACKGROUND_BEGIN | nice 10 |
| App data | `~/Library/Application Support/app.attic.Attic` | `%APPDATA%\attic\Attic\data` | `$XDG_DATA_HOME/attic`, usually `~/.local/share/attic` |
| Cache | `~/Library/Caches/app.attic.Attic` | `%LOCALAPPDATA%\attic\Attic\cache` | `$XDG_CACHE_HOME/attic`, usually `~/.cache/attic` |
| Opening files from other apps | Apple Event (kAEOpenDocuments) | command line, single instance | command line, single instance |
| Packaging | Attic.app, ad-hoc signed | zip and Inno Setup installer | AppDir and AppImage; .deb control template |

`ProjectDirs::from("app", "attic", "Attic")` joins the qualifier, organisation and app on macOS, uses the organisation and app on Windows, and only the lowercased app name on Linux. With `ATTIC_HOME` set, all three systems use `$ATTIC_HOME/data`, `$ATTIC_HOME/cache` and `$ATTIC_HOME/config`.

## Findings so far

| # | Finding | Systems | State |
|---|---|---|---|
| W1 | Fallback fonts for Tamil, Devanagari, CJK, symbols and emoji were loaded only from macOS paths (`attic-kit/src/theme.rs`) | Windows, Linux | Windows now loads Nirmala UI, Yu Gothic/Meiryo, Microsoft YaHei, Malgun Gothic and the Segoe UI symbol and emoji faces from `%WINDIR%\Fonts`, skipping missing files. Linux needs no fixed table: eframe 0.37 has `system_fonts` in its default features and the workspace does not disable defaults, so its `SystemFontProvider` asks fontconfig for missing scripts. Install the Noto packages in `docs/LINUX.md`. Needs a machine to confirm the faces cover every title. |
| W2 | The folder-permission message has only macOS wording (`desktop_empty_folder_denied_body_macos`) | Windows, Linux | fixed: `shell.rs` picks `desktop_empty_folder_denied_body` off macOS, while macOS keeps the System Settings wording. Needs a machine to check the text. |
| W3 | "Show in folder" needs a per-system command: `open -R`, `explorer /select,`, the FileManager1 D-Bus call or `xdg-open` on the parent | all | `attic_platform::reveal` now runs on a worker thread on every system. Windows selects through `SHOpenFolderAndSelectItems` on a `dunce::simplified` path, so `\\?\` prefixes, spaces and commas work; Linux uses FileManager1 with an `xdg-open` fallback. Worker failures are logged and reach the snackbar through `try_take_error`; needs a real machine to check each file manager's selection |
| W4 | The tray icon on Linux needs `gtk::init` and a GTK main loop on its own thread; winit runs none | Linux | Dropped GTK and libappindicator. `tray-icon` uses its KSNI backend on Linux, whose D-Bus service runs on a worker thread and sends a left click on activate; muda has no GTK feature there and the kit draws the menu. Tray creation catches errors and panics on every system, so a missing service leaves no tray instead of crashing. Needs a real Linux desktop to confirm the icon and click |
| W5 | The app menu from the rail's mark should be drawn with the kit's menu: muda's popup needs a GTK window on Linux | Windows, Linux | `app/app_menu.rs` draws the same item table as the native menu with `attic_kit::foundation::menu`, flattened Repeat children and wheel paging; no GTK popup; needs a real machine to check placement and shortcuts |
| W6 | The output stream asks for a fixed 256-frame buffer with no fallback; WASAPI shared mode can refuse it and ALSA tends to drop out at 5 ms | Windows, Linux | done: `attic-audio` tries the host's default size and a larger fixed size on Linux, and a fixed size then the default on Windows; xruns are ignored and logged at most every two seconds |
| W7 | Unplugging headphones kept playing on the speakers; Android pauses | all | done on macOS; on Windows WASAPI reports a route change as StreamInvalidated or DeviceNotAvailable, and on Linux cpal's PipeWire backend reports DeviceChanged or DeviceNotAvailable. Both take the reroute path, which keeps playing while the old device is listed and pauses when it is gone. Needs a real Windows and Linux machine to confirm. |
| W8 | Files opened from other apps never reached the app | all | wired in `main` and pumped each frame; bundle checked with `open -a` on macOS: first launch and an already-running app both received the fixture path after re-registering the Apple Event handler at `NSApplicationWillFinishLaunching`; the descriptor list is 1-based. The primary now acknowledges each forwarded request and the forwarder waits up to two seconds for it; a pathless launch sends an explicit show request that restores and focuses the window. Windows also treats `PermissionDenied` as a name conflict and retries forwarding before giving up, calls `AllowSetForegroundWindow`, and uses a stable FNV-1a socket hash. `main` uses `args_os`, and Linux puts the socket under `ATTIC_HOME` so screenshot runs stay separate. Windows and Linux still need a real machine to check file associations and the foreground handoff |

Emoji do not render in colour on macOS today. Apple Color Emoji stores its glyphs as bitmaps and
epaint's `color_fonts` feature is off in this workspace, so loading the face does not give egui
anything it can paint. Enabling that feature needs a separate check of glyph rendering.

## To review in the Windows and Linux round

- Every `cfg(target_os)` branch in the workspace (`grep -rn 'cfg(.*target_os' desktop/crates`), against the table above.
- The keyboard table in `attic-app/src/app/keys.rs`: Ctrl where macOS uses ⌘, and no shortcut that Windows or a Linux desktop reserves (Alt+F4, Super).
- File dialogs (rfd): the XDG portal on Linux, called off the UI thread.
- Paths: long paths and non-ASCII folder names on Windows, symlinked music folders on Linux.
- The CI workflow `.github/workflows/desktop.yml` against `desktop/docs/LINUX.md` and the Windows bundle script.
- The licence bundle on each system.

## DirectML and the Windows ONNX Runtime

`ort` 2.0.0-rc.15 has `download-binaries` on in `desktop/Cargo.toml`. In
`ort-sys/build/download/dist.tsv`, the only x86_64 Windows artifact with no GPU toolkit is
`x86_64-pc-windows-msvc+directml.tar.lzma2`; there is no plain CPU artifact for that target.
`ort-sys/build/static_link/mod.rs` links `dxguid`, `DXCORE`, `DXGI`, `D3D12` and `DirectML` for every
pyke Windows build. `DXCORE` is present from Windows 10 version 2004, so `Attic.iss` sets
`MinVersion=10.0.19041`.

Decision to confirm on a Windows machine: keep the pyke DirectML build and ship `DirectML.dll` with
its licence when `dumpbin /dependents` lists it. The Windows CI job now prints the import list from
the built executable. Check it on a real machine and copy the DLL from the downloaded ORT archive
beside `attic.exe`, in both the zip and the installer, with the licence note from that archive. If
the import is absent, ship nothing extra. Switching to a CPU-only build is the alternative, but it
needs an ORT source that this workspace does not download, and there is no Windows machine here to
verify a locally built library.

## Before release

- Remove `desktop/.cargo/config.toml`. It pins a target folder on the build Mac so parallel agents
  share one directory; it holds a machine path and must not ship in a release. Set `ATTIC_TARGET`
  on that machine if a different folder is still needed.

## Needs a real machine

Listening tests (gapless joins, crossfades, the equaliser), media keys and the system media panel,
the tray, file associations and "Open with", the installers, HiDPI scaling, and
analysis speed under each system's background priority.

The first window size uses the monitor size from winit 0.30 minus 32 points of vertical reserve:
that version has no `work_area()` API. Check on each system that the reserve matches the taskbar or
dock, and that a window restored from a second monitor appears on a connected one.
