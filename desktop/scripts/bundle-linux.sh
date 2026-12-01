#!/bin/bash
# Builds Attic for Linux and assembles dist/Attic.AppDir, ready for appimagetool.
# Usage: desktop/scripts/bundle-linux.sh [debug|release]   (default: release)
# ATTIC_TARGET chooses the Cargo target folder; APPIMAGETOOL can name a tool outside PATH.
set -euo pipefail
script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
desktop_root=$(cd "$script_dir/.." && pwd)
repo_root=$(cd "$script_dir/../.." && pwd)
cd "$desktop_root"
export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_TARGET_DIR="${ATTIC_TARGET:-$HOME/.cache/attic-desktop-target}"
export CARGO_TERM_COLOR=never

mode="${1:-release}"
case "$mode" in
  debug|release) ;;
  *) echo "usage: $0 [debug|release]" >&2; exit 2 ;;
esac
profile_flag=()
[ "$mode" = release ] && profile_flag=(--release)

version=$(awk '/^\[workspace.package\]/{inside=1; next} /^\[/{inside=0} inside && /^version[[:space:]]*=/{split($0, parts, "\""); print parts[2]; exit}' "$desktop_root/Cargo.toml")
if [ -z "$version" ]; then
  echo "could not read the workspace version from Cargo.toml" >&2
  exit 1
fi

# The Debian control file carries a placeholder: fill it from the build environment or the local
# git identity before anything is packaged.
maintainer="${ATTIC_DEB_MAINTAINER:-}"
if [ -z "$maintainer" ]; then
  git_name=$(git config user.name 2>/dev/null || true)
  git_email=$(git config user.email 2>/dev/null || true)
  if [ -n "$git_name" ] && [ -n "$git_email" ]; then
    maintainer="$git_name <$git_email>"
  fi
fi
if [ -z "$maintainer" ]; then
  echo "no Debian maintainer: set ATTIC_DEB_MAINTAINER or git user.name and git user.email" >&2
  exit 1
fi
control=$(<"$desktop_root/packaging/linux/debian-control")
mkdir -p dist/debian
printf '%s\n' "${control//@MAINTAINER@/$maintainer}" > dist/debian/control

echo "+ cargo build -p attic-app ${profile_flag[*]}"
cargo build -p attic-app "${profile_flag[@]}"

binary="$CARGO_TARGET_DIR/$mode/attic"
if [ ! -f "$binary" ]; then
  echo "missing binary: $binary" >&2
  exit 1
fi

appdir=dist/Attic.AppDir
rm -rf "$appdir"
mkdir -p "$appdir/usr/bin" \
  "$appdir/usr/share/applications" \
  "$appdir/usr/share/metainfo" \
  "$appdir/usr/share/attic/assets" \
  "$appdir/usr/share/attic/licences" \
  "$appdir/usr/share/doc/attic" \
  "$appdir/usr/share/icons/hicolor"

cp "$binary" "$appdir/usr/bin/attic"
cp "$repo_root/app/src/main/assets/discogs-effnet-bsdynamic-1.onnx" "$appdir/usr/share/attic/assets/"
cp "$repo_root/app/src/main/assets/discogs-effnet-bsdynamic-1.json" "$appdir/usr/share/attic/assets/"
cp -R "$repo_root/app/src/main/assets/moods" "$appdir/usr/share/attic/assets/moods"
cp -R "$desktop_root/licences/." "$appdir/usr/share/attic/licences/"
cp "$desktop_root/packaging/linux/attic.desktop" "$appdir/usr/share/applications/attic.desktop"
cp "$desktop_root/packaging/linux/app.attic.desktop.metainfo.xml" "$appdir/usr/share/metainfo/"
cp -R "$desktop_root/packaging/linux/icons/hicolor/." "$appdir/usr/share/icons/hicolor/"
cp "$repo_root/LICENSE" "$appdir/usr/share/doc/attic/LICENSE"
cp "$repo_root"/third_party/*.txt "$appdir/usr/share/doc/attic/"

# attic-analysis finds the models at <exe>/../share/attic/assets, so AppRun only has to start the
# bundled binary. The installed .desktop file keeps Exec=attic %F.
cat > "$appdir/AppRun" <<'APP_RUN'
#!/bin/sh
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
exec "$here/usr/bin/attic" "$@"
APP_RUN
chmod +x "$appdir/AppRun"
sed 's|^Exec=.*|Exec=AppRun %F|' "$desktop_root/packaging/linux/attic.desktop" > "$appdir/attic.desktop"
cp "$desktop_root/packaging/linux/icons/hicolor/512x512/apps/attic.png" "$appdir/attic.png"
ln -sf usr/share/icons/hicolor/512x512/apps/attic.png "$appdir/.DirIcon"

tool="${APPIMAGETOOL:-appimagetool}"
if command -v "$tool" >/dev/null 2>&1; then
  image="dist/Attic-$version-$(uname -m).AppImage"
  echo "+ $tool $appdir $image"
  ARCH="$(uname -m)" "$tool" "$appdir" "$image"
  echo "Built $image"
else
  echo "appimagetool is not on PATH; the AppDir is ready at $appdir"
fi
echo "Built $appdir ($version)"
