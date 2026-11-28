# Build and run

Attic Desktop needs Rust 1.90+ and macOS 13.4+, the minimum of the bundled ONNX Runtime. The desktop workspace lives in `desktop/`.

```
desktop/scripts/build.sh test
desktop/scripts/bundle-macos.sh
```

The first command is the merge gate: formatting, Clippy and all workspace tests. The second builds
a release app and signs it ad-hoc; the app lands in `desktop/dist/Attic.app`. Pass `debug` to the
bundle script for a debug build, or set `ATTIC_TARGET` to use a different Cargo target folder.

Set `ATTIC_HOME` to keep the database, cache and settings outside the system folders:

```
ATTIC_HOME=/tmp/attic-data open desktop/dist/Attic.app
```

`ATTIC_ASSETS` points at a folder with the analysis models when running the binary outside the
bundle; inside the bundle they are found in `Contents/Resources/assets`.

Release builds write a rotating log to `attic.log` in the app data folder: macOS
`~/Library/Application Support/Attic/data`, Windows `%APPDATA%\attic\Attic\data`, Linux
`$XDG_DATA_HOME/attic/data`. With `ATTIC_HOME` it lands in `$ATTIC_HOME/data`. The file is capped
at 1 MiB and keeps one previous copy as `attic.log.1`. Debug builds log to the terminal.

Language labels can be supplied in `language-labels.tsv` in the data folder beside `attic.db`, one
`path<TAB>language` pair per line. Android reads the same file name from its external files folder.
The file is imported at launch; corrections made in the app are kept.

## Windows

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
later: the Windows ONNX Runtime build links DXCORE. `desktop/docs/PLATFORM-REVIEW.md` records what
still has to be checked on a Windows machine.

The tray popover opens above the tray, and the app menu opens from the mark at the top of the rail;
Windows has no native menu bar. `packaging\windows\make_icon.py` rebuilds the executable icon and
the coloured tray icon from the macOS 1024 px PNG with Pillow.
