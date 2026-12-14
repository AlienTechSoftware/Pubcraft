#!/usr/bin/env bash
# Build Pubcraft.app, and from it a disk image and an archive of the command line. Adapted from NoteCraft's.
#
# Usage: packaging/macos/package.sh [--arch aarch64|x86_64|universal]
#
# The default is this Mac's own kind. The files are written to dist/macos, or to $DIST. With
# APPLE_SIGNING_IDENTITY set they are signed, and with APPLE_ID, APPLE_TEAM_ID and APPLE_APP_PASSWORD
# notarised too; otherwise the signature is ad hoc and macOS warns.
set -euo pipefail

[[ "$(uname -s)" == Darwin ]] || { echo "this needs a Mac" >&2; exit 1; }
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
HERE="$ROOT/packaging/macos"
VERSION="$(bash "$ROOT/packaging/version.sh")"
case "$(uname -m)" in arm64) NATIVE=aarch64 ;; *) NATIVE=x86_64 ;; esac
ARCH=$NATIVE
while [[ $# -gt 0 ]]; do
  case "$1" in
    --arch) ARCH="${2:?--arch needs a value}"; shift 2 ;;
    -h|--help) sed -n '2,8p' "$0"; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done
case "$ARCH" in
  aarch64|x86_64) kinds=("$ARCH") ;;
  universal) kinds=(aarch64 x86_64) ;;
  *) echo "unsupported architecture: $ARCH" >&2; exit 2 ;;
esac

TARGET="${CARGO_TARGET_DIR:-$ROOT/target}"
DIST="${DIST:-$ROOT/dist/macos}"
mkdir -p "$TARGET" "$DIST"
TARGET="$(cd "$TARGET" && pwd)"
DIST="$(cd "$DIST" && pwd)"
export MACOSX_DEPLOYMENT_TARGET=11.0

echo "==> Pubcraft $VERSION for macOS ($ARCH)"
for kind in "${kinds[@]}"; do
  rustup target add "$kind-apple-darwin"
  (cd "$ROOT" && CARGO_TARGET_DIR="$TARGET" cargo build --release --locked --target "$kind-apple-darwin" -p pubcraft -p pubcraft-cli)
done

WORK="$(mktemp -d "$TARGET/macos-package.XXXXXX")"
trap 'rm -rf -- "${WORK:?}"' EXIT
APP="$WORK/image/Pubcraft.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

for program in pubcraft pubcraft-cli; do
  slices=()
  for kind in "${kinds[@]}"; do slices+=("$TARGET/$kind-apple-darwin/release/$program"); done
  lipo -create "${slices[@]}" -output "$APP/Contents/MacOS/$program"
  chmod 755 "$APP/Contents/MacOS/$program"
done

sed -e "s|@VERSION@|${VERSION%%-*}|g" -e "s|@FULL_VERSION@|$VERSION|g" \
  -e "s|@BUILD@|$(git -C "$ROOT" rev-list --count HEAD)|g" -e "s|@COMMIT@|$(git -C "$ROOT" rev-parse HEAD)|g" \
  "$HERE/Info.plist.in" > "$APP/Contents/Info.plist"
plutil -lint "$APP/Contents/Info.plist"

ICONS="$WORK/pubcraft.iconset"
mkdir "$ICONS"
for size in 16 32 128 256 512; do
  double=$((size * 2))
  sips -z "$size" "$size" "$ROOT/assets/app-icon/pubcraft-512.png" --out "$ICONS/icon_${size}x${size}.png" >/dev/null
  sips -z "$double" "$double" "$ROOT/assets/app-icon/pubcraft-512.png" --out "$ICONS/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil --convert icns "$ICONS" --output "$APP/Contents/Resources/pubcraft.icns"
bash "$ROOT/packaging/stage-notices.sh" "$APP/Contents/Resources/notices"

identity="${APPLE_SIGNING_IDENTITY:-}"
sign() {
  if [[ -z "$identity" ]]; then
    codesign --force --timestamp=none --sign - "$1"
  elif [[ "$1" == *.dmg ]]; then
    codesign --force --timestamp --sign "$identity" "$1"
  else
    codesign --force --timestamp --options runtime --sign "$identity" "$1"
  fi
}
sign "$APP/Contents/MacOS/pubcraft-cli"
sign "$APP"
codesign --verify --strict --deep --verbose=2 "$APP"

install -m 644 "$HERE/Read Me.txt" "$WORK/image/Read Me.txt"
ln -s /Applications "$WORK/image/Applications"
DMG="$DIST/pubcraft-$VERSION-macos-$ARCH.dmg"
hdiutil create -volname "Pubcraft $VERSION" -srcfolder "$WORK/image" -ov -format UDZO "$DMG"
sign "$DMG"

CLI="$WORK/pubcraft-cli-$VERSION-macos-$ARCH"
bash "$ROOT/packaging/stage-notices.sh" "$CLI"
install -m 755 "$APP/Contents/MacOS/pubcraft-cli" "$CLI/pubcraft-cli"
ditto -c -k --keepParent "$CLI" "$DIST/pubcraft-cli-$VERSION-macos-$ARCH.zip"

if [[ -n "$identity" && -n "${APPLE_ID:-}" && -n "${APPLE_TEAM_ID:-}" && -n "${APPLE_APP_PASSWORD:-}" ]]; then
  xcrun notarytool submit "$DMG" --apple-id "$APPLE_ID" --team-id "$APPLE_TEAM_ID" --password "$APPLE_APP_PASSWORD" --wait
  xcrun stapler staple "$DMG"
else
  echo "::warning::the macOS packages are not notarised, so macOS will warn about them"
fi
echo "==> done: $DIST"
