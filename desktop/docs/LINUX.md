# Attic on Linux

The Linux port is assembled on macOS from the same workspace as the macOS app. It has not been run on Linux yet, so the package lists below are the ones to verify on a real machine. The macOS merge gate stays green with the Linux dependency choices.

The AppImage is built on Ubuntu 24.04 with the `pipewire` feature on. It needs glibc 2.39 and libpipewire 1.0.5 or newer at runtime.

## Cargo features

| Crate | Choice | Effect on Linux |
| --- | --- | --- |
| `zbus` 5 | Linux dependency of `attic-platform` | Attic runs its own MPRIS service: live `Position`, `Seeked`, per-song `mpris:trackid`, cover art from the cache. Pure Rust, so no libdbus headers are needed. souvlaki stays on macOS and Windows. |
| `rfd` 0.18 | left at its defaults, `xdg-portal` and `wayland` | File dialogs go through the XDG Desktop Portal, not GTK. No `gtk3` or `gtk4` feature is enabled. This version of `rfd` declares the portal D-Bus calls itself, loads libdbus at runtime and falls back to Zenity. A portal backend and Zenity are still needed at runtime. |
| `tray-icon` 0.27, `muda` 0.22 | `ksni` on Linux; default features off in the workspace | tray-icon registers a Status Notifier Item over the session D-Bus on a worker thread. Neither crate needs GTK 3 or libappindicator; muda has no GTK feature on Linux and the app draws the mini player itself. An activate event arrives as a left click and toggles the mini player. A desktop panel with a Status Notifier host is needed for the icon to show. |
| `eframe` 0.37, `winit` 0.30 | defaults: `wgpu`, `x11`, `wayland` | winit loads X11 and Wayland libraries at runtime. wgpu needs a Vulkan loader and driver, or Mesa. Checking `attic-platform` on its own makes `rfd` ask pkg-config for `wayland-client`; a full app build also enables winit's `wayland-dlopen` and skips that probe. |
| `attic-audio` / `cpal` 0.18 | `pipewire` feature on by default, ALSA still built | cpal prefers PipeWire and falls back to ALSA. PipeWire follows the default sink and reports route changes, so unplugging headphones pauses playback. The feature turns on cpal's `v0_3_53` bindings, which need libpipewire 0.3.53 or newer, `libpipewire-0.3-dev` and `clang` at build time. `alsa-sys` still asks pkg-config for ALSA; install `pipewire-alsa` to give the ALSA fallback a device. |
| `rusqlite` (bundled), the Opus build | build tools | Bundled SQLite and libopus compile C and need a compiler, `cmake` and `pkg-config`. |

For an older system that has libpipewire below 0.3.53, build without the feature:

```sh
cargo build -p attic-app --release --no-default-features
```

`pipewire` is the only default feature of `attic-app`, so `--no-default-features` turns it off. Add
`--features pipewire` to the same command to bring it back. `cargo check -p attic-audio
--no-default-features` checks the audio crate on its own with PipeWire off. That build outputs
through ALSA, or through `pipewire-alsa` when PipeWire is running; unplug-to-pause through PipeWire
does not work in it.

## Build packages

Ubuntu 24.04:

```sh
sudo apt update
sudo apt install build-essential cmake pkg-config clang \
  libasound2-dev libpipewire-0.3-dev libwayland-dev
```

The Wayland headers serve winit and `rfd`, ALSA serves cpal's fallback, and PipeWire plus clang serve cpal's PipeWire bindings. No GTK 3 or appindicator development package is needed: `rfd` uses the XDG portal and the tray uses KSNI over D-Bus.

Fedora 40:

```sh
sudo dnf install gcc gcc-c++ cmake pkgconf-pkg-config clang \
  alsa-lib-devel pipewire-devel wayland-devel
```

## Runtime packages

Ubuntu 24.04:

```sh
sudo apt install libasound2t64 libx11-6 libxcursor1 libxi6 libxrandr2 \
  libxkbcommon0 libxkbcommon-x11-0 libwayland-client0 \
  libvulkan1 fontconfig pipewire zenity \
  xdg-desktop-portal xdg-desktop-portal-gtk xdg-desktop-portal-gnome
```

Fedora 40:

```sh
sudo dnf install alsa-lib libX11 libXcursor libXi libXrandr libxkbcommon \
  libxkbcommon-x11 wayland-libs-client vulkan-loader fontconfig \
  pipewire zenity \
  xdg-desktop-portal xdg-desktop-portal-gtk xdg-desktop-portal-gnome
```

PulseAudio works in place of PipeWire for sound; with ALSA alone, add `pipewire-alsa` to give the fallback a device. KDE systems can use `xdg-desktop-portal-kde` instead of the GNOME portal backend. A software Vulkan driver such as `mesa-vulkan-drivers` is enough when there is no GPU.

The tray needs a Status Notifier host in the desktop panel. KDE Plasma has one built in. On GNOME install `gnome-shell-extension-appindicator` (or the same extension from GNOME Extensions); without a host there is no tray icon and no tray mini player. Other compositors need a panel that hosts Status Notifier Items, such as a recent Waybar.

## Fonts

eframe 0.37 has `system_fonts` in its default features; this workspace keeps the defaults on. Its
`SystemFontProvider` asks fontconfig for a face when a title contains a character the bundled Google
Sans Flex files lack. Install the scripts Attic's library can show:

```sh
sudo apt install fonts-noto-core fonts-noto-cjk fonts-noto-color-emoji
```

Fedora: `google-noto-sans-fonts google-noto-sans-cjk-fonts google-noto-color-emoji-fonts`. Without
these, the system provider can only fall back to whatever else is installed. The Debian metadata
below lists the same packages in `Recommends`, so they arrive with the package but can be removed.

macOS loads Apple Color Emoji from a fixed path, but its glyphs are bitmaps and epaint's
`color_fonts` feature is off here, so emoji do not render in colour on macOS today.

## X11 and Wayland

winit picks Wayland when `WAYLAND_DISPLAY` is set and X11 otherwise. Starting Attic with `WAYLAND_DISPLAY` unset forces X11. Both backends get a system title bar, keep the rail's mark as the button that opens the application menu, and use MPRIS over D-Bus for media keys and the system Now Playing panel.

The tray uses the same Status Notifier Item on X11 and Wayland; what differs is whether the panel hosts one. See the runtime packages above.

Dialogs work on both display servers through the portal. The wlroots portal backend does not implement the file chooser interface that `rfd` uses, so a GNOME, KDE or GTK portal backend has to be present. Zenity shows message dialogs and covers file dialogs when the portal is unavailable.

### What Wayland cannot do yet

winit 0.30 has no implementation of `focus_window` on Wayland, so `ViewportCommand::Focus` does nothing there. A click on the tray icon or a media key cannot raise Attic's window. Click the app's window or its icon in the dock or taskbar instead; there the compositor handles focus. Adding a window to the front needs `xdg_activation_v1`, which winit 0.30 does not expose through eframe.

winit 0.30 also has no drag and drop on Wayland. Dropping a folder or audio file onto Attic's window does nothing. Use **Add Music Folder…** (Ctrl+O, or the application menu from the rail's mark) for folders, and open audio files from the file manager or the command line. Drag and drop works on X11.

The mini player uses the tray icon's reported rect when it has one. GNOME needs a Status Notifier host before the icon appears, and the host does not always report a rect. With no rect the pop-over goes to the top-end corner of the primary monitor's work area, clear of GNOME Shell's top bar and any dash; on KDE and Windows, where the panel is at the bottom, it goes to the bottom-end corner. eframe exposes the current monitor's size but not its position or the panel's insets, so Attic queries winit for monitor positions and takes the panel thickness from the tray rect. A GNOME panel with no reported rect uses a 48-point inset.

Wayland does not give the mini player's pop-over keyboard focus, so Esc cannot close it. Click the tray icon again or click elsewhere to dismiss it. On X11 the pop-over takes focus and Esc closes it.

## Build and bundle

From the repository root:

```sh
desktop/scripts/bundle-linux.sh release
```

The script builds `attic-app`, fills `desktop/dist/Attic.AppDir` with `usr/bin/attic`, the analysis models and mood files in `usr/share/attic/assets`, the desktop file, the hicolor icons, the metainfo and the licences, and writes `AppRun`. When `appimagetool` is on PATH it also writes `desktop/dist/Attic-<version>-<arch>.AppImage`; `APPIMAGETOOL=/path/to/appimagetool` works too. `ATTIC_TARGET` selects the Cargo target folder, as it does for the macOS bundle script. CI downloads a pinned `appimagetool`, verifies its checksum and uploads the AppImage as `attic-linux-x64`.

`desktop/crates/attic-analysis/src/effnet.rs` looks in `<exe>/../share/attic/assets`, which is where the AppDir and the `.deb` put the models, after `ATTIC_ASSETS` and the macOS `<exe>/../Resources/assets` path. Setting `ATTIC_ASSETS` in `AppRun` is therefore redundant, and `AppRun` just runs the bundled binary.

## Debian package

`cargo-deb` is not a workspace dependency. Install it outside the workspace and add metadata to `desktop/crates/attic-app/Cargo.toml`:

```toml
[package.metadata.deb]
maintainer = "@MAINTAINER@"
copyright = "2026 Attic contributors"
license-file = ["../../../LICENSE", "4"]
extended-description = "Attic plays the music files on your computer: no account, no streaming, no ads."
section = "sound"
priority = "optional"
depends = "$auto, libasound2, libpipewire-0.3-0, xdg-desktop-portal, zenity"
recommends = "fonts-noto-core, fonts-noto-cjk, fonts-noto-color-emoji"
assets = [
  ["../../target/release/attic", "usr/bin/attic", "755"],
  ["../../packaging/linux/attic.desktop", "usr/share/applications/attic.desktop", "644"],
  ["../../packaging/linux/app.attic.desktop.metainfo.xml", "usr/share/metainfo/app.attic.desktop.metainfo.xml", "644"],
  ["../../packaging/linux/icons/hicolor/48x48/apps/attic.png", "usr/share/icons/hicolor/48x48/apps/attic.png", "644"],
  ["../../packaging/linux/icons/hicolor/64x64/apps/attic.png", "usr/share/icons/hicolor/64x64/apps/attic.png", "644"],
  ["../../packaging/linux/icons/hicolor/128x128/apps/attic.png", "usr/share/icons/hicolor/128x128/apps/attic.png", "644"],
  ["../../packaging/linux/icons/hicolor/256x256/apps/attic.png", "usr/share/icons/hicolor/256x256/apps/attic.png", "644"],
  ["../../packaging/linux/icons/hicolor/512x512/apps/attic.png", "usr/share/icons/hicolor/512x512/apps/attic.png", "644"],
  ["../../../app/src/main/assets/discogs-effnet-bsdynamic-1.onnx", "usr/share/attic/assets/discogs-effnet-bsdynamic-1.onnx", "644"],
  ["../../../app/src/main/assets/discogs-effnet-bsdynamic-1.json", "usr/share/attic/assets/discogs-effnet-bsdynamic-1.json", "644"],
  ["../../../app/src/main/assets/moods", "usr/share/attic/assets/moods", "644"],
]
```

`desktop/scripts/bundle-linux.sh` renders `desktop/packaging/linux/debian-control` into `desktop/dist/debian/control`, replacing `@MAINTAINER@` with the value of `ATTIC_DEB_MAINTAINER`. Without that variable the script uses `git config user.name` and `git config user.email`; when neither gives a value it stops with an error. Use the same value for the `maintainer` field above if you build with `cargo deb`. CI builds an AppImage and does not build a `.deb`.

The asset paths are relative to `desktop/crates/attic-app` and assume Cargo's normal workspace target folder, `desktop/target`. Run `cargo deb -p attic-app` from `desktop/` on the Linux machine. The binary links ALSA and, with the `pipewire` feature, PipeWire. winit loads Wayland and X11 at run time, so those stay out of `depends`. The `depends` and `recommends` lines use Debian package names; Ubuntu 24.04 ships t64 variants. `desktop/packaging/linux/debian-control` carries the same values. Change the names for Fedora or another distribution.

## What has not been verified here

`rustup target add x86_64-unknown-linux-gnu` succeeded. `cargo check -p attic-platform --target x86_64-unknown-linux-gnu` stopped in `wayland-sys` because pkg-config refuses to probe a foreign target without a sysroot. With `PKG_CONFIG_ALLOW_CROSS=1` the next stop was `gdk-sys`, pulled in by the old libappindicator tray; the tray now uses ksni and `rfd` uses the portal, so neither pulls GTK. That cross-build has not been retried. No system packages were installed on the Mac and the cross-build target folder was removed. A Linux machine still has to run the full workspace build, the AppDir script, the AppImage and the .deb, and check tray visibility, dialogs, media keys and audio on X11 and Wayland.
