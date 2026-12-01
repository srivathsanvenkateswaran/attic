#!/bin/bash
# Wraps the macOS app bundle in a release disk image at desktop/dist/Attic-macos-arm64.dmg.
# Usage: desktop/scripts/dmg-macos.sh   (run after bundle-macos.sh has built Attic.app)
# The image contains Attic.app and a link to /Applications so the app can be dragged there.
set -euo pipefail
script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
desktop_root=$(cd "$script_dir/.." && pwd)
cd "$desktop_root"

app=dist/Attic.app
dmg=dist/Attic-macos-arm64.dmg
if [ ! -d "$app" ]; then
  echo "missing $app; run scripts/bundle-macos.sh first" >&2
  exit 1
fi

stage=$(mktemp -d "${TMPDIR:-/tmp}/attic-dmg.XXXXXX")
trap 'rm -rf "$stage"' EXIT
cp -R "$app" "$stage/Attic.app"
ln -s /Applications "$stage/Applications"

echo "+ hdiutil create -volname Attic -format UDZO $dmg"
hdiutil create -volname Attic -format UDZO -srcfolder "$stage" -ov "$dmg" > /dev/null
echo "Built $dmg"
