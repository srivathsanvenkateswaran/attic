#!/bin/bash
# Builds Attic and assembles a locally runnable macOS app bundle in desktop/dist/Attic.app.
# Usage: desktop/scripts/bundle-macos.sh [debug|release]   (default: release)
# ATTIC_TARGET chooses the Cargo target folder; ATTIC_BUILD_NUMBER overrides CFBundleVersion.
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_TARGET_DIR="${ATTIC_TARGET:-$HOME/.cache/attic-desktop-target}"
export CARGO_TERM_COLOR=never
# The prebuilt ONNX Runtime objects that ort downloads have LC_BUILD_VERSION minos 13.4.
# Link every object at that minimum so rustc and cc agree with the archive and the app.
export MACOSX_DEPLOYMENT_TARGET=13.4

mode="${1:-release}"
case "$mode" in
  debug|release) ;;
  *) echo "usage: $0 [debug|release]" >&2; exit 2 ;;
esac
profile_flag=()
[ "$mode" = release ] && profile_flag=(--release)

version=$(awk '/^\[workspace.package\]/{inside=1; next} /^\[/{inside=0} inside && /^version[[:space:]]*=/{split($0, parts, "\""); print parts[2]; exit}' Cargo.toml)
build="${ATTIC_BUILD_NUMBER:-1}"
case "$build" in
  ''|*[!0-9]*) echo "ATTIC_BUILD_NUMBER must be a number" >&2; exit 2 ;;
esac
if [ -z "$version" ]; then
  echo "could not read the workspace version from Cargo.toml" >&2
  exit 1
fi

echo "+ cargo build -p attic-app ${profile_flag[@]+"${profile_flag[@]}"}"
cargo build -p attic-app ${profile_flag[@]+"${profile_flag[@]}"}

binary="$CARGO_TARGET_DIR/$mode/attic"
if [ ! -f "$binary" ]; then
  echo "missing binary: $binary" >&2
  exit 1
fi

app=dist/Attic.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/assets" "$app/Contents/Frameworks"
cp "$binary" "$app/Contents/MacOS/attic"
cp packaging/macos/Attic.icns "$app/Contents/Resources/Attic.icns"
cp ../app/src/main/assets/discogs-effnet-bsdynamic-1.onnx "$app/Contents/Resources/assets/"
cp ../app/src/main/assets/discogs-effnet-bsdynamic-1.json "$app/Contents/Resources/assets/"
cp -R ../app/src/main/assets/moods "$app/Contents/Resources/assets/moods"
cp -R licences "$app/Contents/Resources/licences"
sed -e "s/__VERSION__/$version/" -e "s/__BUILD__/$build/" \
  packaging/macos/Info.plist.template > "$app/Contents/Info.plist"

# ort's prebuilt binaries are usually static archives on macOS. Check the linked binary rather
# than assuming: a dylib has to travel with the app and carry a bundle-relative load path.
dylibs=$(otool -L "$app/Contents/MacOS/attic" | awk '/onnxruntime/ && /\.dylib/ {print $1}')
if [ -n "$dylibs" ]; then
  while IFS= read -r lib; do
    [ -n "$lib" ] || continue
    name=${lib##*/}
    src=$(find "$HOME/Library/Caches/ort.pyke.io" -type f -name "$name" -print -quit 2>/dev/null)
    if [ -z "$src" ]; then
      echo "ONNX Runtime dylib $name is linked but was not found in the ort cache" >&2
      exit 1
    fi
    cp "$src" "$app/Contents/Frameworks/$name"
    chmod u+w "$app/Contents/MacOS/attic"
    install_name_tool -change "$lib" "@executable_path/../Frameworks/$name" "$app/Contents/MacOS/attic"
    echo "Bundled $name in Contents/Frameworks with a bundle-relative load path"
  done <<< "$dylibs"
else
  echo "ONNX Runtime is linked statically; no dylib to bundle"
fi

codesign --force --deep --sign - "$app"
echo "Built $app ($version, build $build)"
