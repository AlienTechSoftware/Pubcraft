#!/usr/bin/env bash
# Check the disk image and the command-line archive that package.sh wrote, without installing them.
# usage: packaging/macos/test.sh <aarch64|x86_64|universal>
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
ARCH="${1:?usage: test.sh <aarch64|x86_64|universal>}"
DIST="$(cd "${DIST:-$ROOT/dist/macos}" && pwd)"
VERSION="$(bash "$ROOT/packaging/version.sh")"
case "$ARCH" in aarch64) WANT="arm64" ;; x86_64) WANT="x86_64" ;; *) WANT="x86_64 arm64" ;; esac
DMG="$DIST/pubcraft-$VERSION-macos-$ARCH.dmg"
ZIP="$DIST/pubcraft-cli-$VERSION-macos-$ARCH.zip"

WORK="$(mktemp -d)"
MOUNT="$WORK/mount"
mkdir "$MOUNT"
mounted=0
finish() {
  local status=$?
  trap - EXIT
  # Never clear the folder while the image is still mounted in it.
  if [[ "$mounted" == 1 ]] && ! hdiutil detach "$MOUNT" >/dev/null; then
    echo "cannot detach $MOUNT" >&2
    exit 1
  fi
  rm -rf -- "${WORK:?}"
  exit "$status"
}
trap finish EXIT
fail() { echo "::error::$*" >&2; exit 1; }

hdiutil verify "$DMG"
hdiutil attach -readonly -nobrowse -mountpoint "$MOUNT" "$DMG" >/dev/null
mounted=1
[[ "$(readlink "$MOUNT/Applications")" == /Applications ]] || fail "the image has no link to Applications"
APP="$MOUNT/Pubcraft.app"
for f in MacOS/pubcraft MacOS/pubcraft-cli Resources/pubcraft.icns Resources/notices/ATTRIBUTION.md \
  Resources/notices/licenses/NoteCraft-MIT.txt Resources/notices/licenses/fonts/carlito-OFL.txt; do
  [[ -s "$APP/Contents/$f" ]] || fail "the app has no $f"
done
for program in pubcraft pubcraft-cli; do
  for kind in $WANT; do lipo "$APP/Contents/MacOS/$program" -verify_arch "$kind" || fail "$program is not for $kind"; done
  [[ "$("$APP/Contents/MacOS/$program" --version)" == "$program $VERSION" ]] || fail "$program is another version"
done
[[ "$(plutil -extract CFBundleIdentifier raw -o - "$APP/Contents/Info.plist")" == io.github.dwaa1660.pubcraft ]] || fail "wrong identifier"
[[ "$(plutil -extract PubcraftVersion raw -o - "$APP/Contents/Info.plist")" == "$VERSION" ]] || fail "wrong version in Info.plist"
codesign --verify --strict --deep --verbose=2 "$APP"

ditto -x -k "$ZIP" "$WORK/cli"
CLI="$WORK/cli/pubcraft-cli-$VERSION-macos-$ARCH/pubcraft-cli"
"$CLI" new newsletter "$WORK/a.pubx"
"$CLI" export "$WORK/a.pubx" "$WORK/a.pdf"
[[ "$(head -c 5 "$WORK/a.pdf")" == "%PDF-" ]] || fail "the export is not a PDF"
echo "ok: $(basename "$DMG") and $(basename "$ZIP")"
