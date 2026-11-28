# Desktop CI

`.github/workflows/desktop.yml` runs on pushes and pull requests that touch `desktop/`, the workflow
itself, or `app/src/main/assets/`. The analysis models live in the assets folder, so a change there
needs the desktop tests too. A newer push on the same ref cancels an older run.

Each runner installs stable Rust and caches Cargo builds. macOS, Windows and Ubuntu 24.04 run the
merge gate; macOS and Windows then bundle. Linux calls `desktop/scripts/build.sh test`. Windows runs
the same three commands directly in PowerShell because the bash script is not available there:

```
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --no-fail-fast
```

| Runner | Gate | Bundle script | Artifact |
| --- | --- | --- | --- |
| macos-latest (arm64) | `scripts/build.sh test` | `scripts/bundle-macos.sh release` | `attic-macos-arm64` |
| windows-latest | the three cargo commands | `scripts/bundle-windows.ps1` | `attic-windows-x64` |
| ubuntu-24.04 (tests) | `scripts/build.sh test` | none | none |
| ubuntu-24.04 (AppImage) | none | `scripts/bundle-linux.sh release` | `attic-linux-x64`, containing `Attic-<version>-x86_64.AppImage` |

The AppImage is built on Ubuntu 24.04 with `attic-app`'s `pipewire` feature on. It needs glibc 2.39
and libpipewire 1.0.5 at runtime, the versions in 24.04. Ubuntu 22.04 has libpipewire 0.3.48, which
is older than the 0.3.53 cpal requires. The Cargo cache keys separate the two Linux jobs. The
Windows job finds `VCToolsRedistDir` for the runtime DLLs and prints `dumpbin /dependents` for the
built executable.

The artifact is the bundle each script writes to `desktop/dist/`, kept for seven days. A failed gate
uploads `desktop/.build/last-test.log` as `attic-test-log-<runner>`; Windows writes the same log from
its PowerShell commands. The gate does not need a display or an audio device: the engine tests render
through the mixer directly, and
the platform tests build dialog and tray values without opening a panel or registering an icon.

## Native dependencies

`symphonia-adapter-libopus` builds libopus with CMake. The macOS and Windows images normally have
CMake; the workflow checks for it and installs it with Homebrew or Chocolatey if it is missing. On
Ubuntu one `apt-get install` adds ALSA, PipeWire, clang, Wayland headers, GTK 3, pkg-config and
CMake; `desktop/docs/LINUX.md` is the source of truth for that list. The Vulkan loader and Mesa's
lavapipe driver give egui_kittest's `.wgpu()` snapshot tests an adapter on the runner. `souvlaki` uses zbus on Linux,
so there is no libdbus development package. `tray-icon` uses its `ksni` backend there and `muda` has
no GTK feature, so neither needs GTK or libappindicator; `rfd` keeps its portal and Wayland defaults.
The GTK 3 package stays in the CI list even though no crate links GTK.

The AppImage job sets `ATTIC_DEB_MAINTAINER` so `bundle-linux.sh` can render the Debian control
template. CI builds an AppImage, not a `.deb`.

`ort` downloads its ONNX Runtime binaries through the `download-binaries` feature in
`desktop/Cargo.toml`. The workflow caches the ort download folder and leaves `ORT_LIB_LOCATION`
unset so the download stays the default. The cache key follows `Cargo.lock` and `Cargo.toml`.

## Run it locally

From `desktop/`, run `bash scripts/build.sh test` on macOS or Linux, then the bundle script for
your system with `release` for macOS. On Windows, run the three cargo commands in PowerShell and
then `pwsh scripts/bundle-windows.ps1`. Set `ATTIC_TARGET` if you want the build in a different
folder; the workflow points it at `desktop/target` so the Cargo cache covers it. Tests find the
analysis models in `../app/src/main/assets` from the crate folder, or wherever `ATTIC_ASSETS`
points.

## Needs a real machine

These are not covered by the workflow:

- Listening tests: hearing playback, gain changes, crossfades and the output device switching
  while a song plays. The offline mixer checks the samples, not what a speaker or a device change
  does.
- Media keys: on macOS and Windows the OS delivers play, pause, seek and track events through
  `souvlaki`; on Linux Attic's MPRIS service over zbus answers them. The tests only translate those
  events into commands.
- Tray: an icon has to register with the desktop — a Status Notifier host on Linux — show its menu
  and react to clicks. The tests check event mapping, not the icon in a status bar.
- Native file dialogs: the open panels for backups and covers need a session that can show a
  window.
