# Build and run

Attic Desktop needs Rust 1.90+ and macOS 13+. The desktop workspace lives in `desktop/`.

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
