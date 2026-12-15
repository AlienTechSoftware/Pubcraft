#!/usr/bin/env bash
# Build Pubcraft's Linux packages from one staged tree. Adapted from NoteCraft's.
#
# Usage:
#   packaging/linux/package.sh [--skip-build] [--formats "tar appimage deb rpm arch flatpak"]
#
# The default format is tar. AppImage needs appimagetool; deb, rpm and arch need nfpm; flatpak needs
# flatpak and flatpak-builder. The files are written to dist/linux, or to $DIST.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
HERE="$ROOT/packaging/linux"
VERSION="$(bash "$ROOT/packaging/version.sh")"
APP_ID=io.github.dwaa1660.pubcraft
ARCH="$(uname -m)"
case "$ARCH" in
    x86_64) NFPM_ARCH=amd64 ;;
    aarch64|arm64) ARCH=aarch64; NFPM_ARCH=arm64 ;;
    *) echo "unsupported Linux architecture: $ARCH" >&2; exit 2 ;;
esac

SKIP_BUILD=0
FORMATS="tar"
while [[ $# -gt 0 ]]; do
    case "$1" in
        --skip-build) SKIP_BUILD=1; shift ;;
        --formats) FORMATS="${2:?--formats needs a value}"; shift 2 ;;
        -h|--help) sed -n '2,8p' "$0"; exit 0 ;;
        *) echo "unknown argument: $1" >&2; exit 2 ;;
    esac
done
FORMATS="${FORMATS//,/ }"
for format in $FORMATS; do
    case "$format" in tar|appimage|deb|rpm|arch|flatpak) ;; *) echo "unknown format: $format" >&2; exit 2 ;; esac
done

TARGET="${CARGO_TARGET_DIR:-$ROOT/target}"
DIST="${DIST:-$ROOT/dist/linux}"
mkdir -p "$DIST" "$TARGET"
DIST="$(cd "$DIST" && pwd)"
TARGET="$(cd "$TARGET" && pwd)"
# A new folder each time, so nothing has to be cleared away first.
WORK="$(mktemp -d "$TARGET/linux-package.XXXXXX")"
trap 'rm -rf -- "${WORK:?}"' EXIT
STAGE="$WORK/root"
BASENAME="pubcraft-$VERSION-linux-$ARCH"

has_format() { [[ " $FORMATS " == *" $1 "* ]]; }
need_command() { command -v "$1" >/dev/null 2>&1 || { echo "required tool not found: $1" >&2; exit 1; }; }

echo "==> Pubcraft $VERSION for Linux $ARCH ($FORMATS)"
if [[ "$SKIP_BUILD" == 0 ]]; then
    (cd "$ROOT" && cargo build --release --locked -p pubcraft -p pubcraft-cli)
fi

for program in pubcraft pubcraft-cli; do
    [[ -x "$TARGET/release/$program" ]] || { echo "release program not found: $TARGET/release/$program" >&2; exit 1; }
    install -Dm755 "$TARGET/release/$program" "$STAGE/usr/bin/$program"
    # A program left over from another version must not be packed under this one's name.
    said="$("$STAGE/usr/bin/$program" --version)"
    [[ "$said" == "$program $VERSION" ]] || { echo "$program says '$said', expected version $VERSION" >&2; exit 1; }
done
install -Dm644 "$HERE/$APP_ID.desktop" "$STAGE/usr/share/applications/$APP_ID.desktop"
install -Dm644 "$HERE/$APP_ID.metainfo.xml" "$STAGE/usr/share/metainfo/$APP_ID.metainfo.xml"
install -Dm644 "$HERE/$APP_ID.mime.xml" "$STAGE/usr/share/mime/packages/$APP_ID.xml"
for size in 32 64 128 256 512; do
    install -Dm644 "$ROOT/assets/app-icon/pubcraft-$size.png" "$STAGE/usr/share/icons/hicolor/${size}x${size}/apps/$APP_ID.png"
done
bash "$ROOT/packaging/stage-notices.sh" "$STAGE/usr/share/doc/pubcraft"

if has_format tar; then
    mkdir -p "$WORK/tar"
    cp -R "$STAGE/usr" "$WORK/tar/$BASENAME"
    tar -C "$WORK/tar" --owner=0 --group=0 --numeric-owner -czf "$DIST/$BASENAME.tar.gz" "$BASENAME"
    echo "wrote $DIST/$BASENAME.tar.gz"
fi

if has_format deb || has_format rpm || has_format arch; then
    need_command nfpm
    sed -e "s|\${STAGE}|$STAGE|g" -e "s|\${VERSION}|$VERSION|g" -e "s|\${NFPM_ARCH}|$NFPM_ARCH|g" \
        "$HERE/nfpm.yaml" > "$WORK/nfpm.yaml"
    for format in deb rpm arch; do
        has_format "$format" || continue
        case "$format" in arch) packager=archlinux; ending=pkg.tar.zst ;; *) packager=$format; ending=$format ;; esac
        nfpm package -f "$WORK/nfpm.yaml" -p "$packager" -t "$DIST/$BASENAME.$ending"
        echo "wrote $DIST/$BASENAME.$ending"
    done
fi

if has_format flatpak; then
    need_command flatpak
    need_command flatpak-builder
    FLATHUB=https://dl.flathub.org/repo/flathub.flatpakrepo
    mkdir -p "$WORK/flatpak"
    cp -R "$STAGE/usr" "$WORK/flatpak/stage"
    cp "$HERE/flatpak/$APP_ID.yml" "$WORK/flatpak/"
    flatpak remote-add --user --if-not-exists flathub "$FLATHUB"
    flatpak-builder --user --install-deps-from=flathub --disable-rofiles-fuse --force-clean --default-branch=stable \
        --repo="$WORK/flatpak/repo" --state-dir="$WORK/flatpak/state" "$WORK/flatpak/build" "$WORK/flatpak/$APP_ID.yml"
    flatpak build-bundle --runtime-repo="$FLATHUB" "$WORK/flatpak/repo" "$DIST/$BASENAME.flatpak" "$APP_ID" stable
    echo "wrote $DIST/$BASENAME.flatpak"
fi

if has_format appimage; then
    need_command appimagetool
    APPDIR="$WORK/Pubcraft.AppDir"
    cp -R "$STAGE" "$APPDIR"
    install -Dm755 "$HERE/AppRun" "$APPDIR/AppRun"
    sed 's/^Exec=.*/Exec=AppRun %f/; s/^TryExec=.*/TryExec=AppRun/' "$HERE/$APP_ID.desktop" > "$APPDIR/$APP_ID.desktop"
    echo "X-AppImage-Version=$VERSION" >> "$APPDIR/$APP_ID.desktop"
    install -Dm644 "$ROOT/assets/app-icon/pubcraft-256.png" "$APPDIR/$APP_ID.png"
    # Programs that look after AppImages find the next version by what is written into this one and the
    # .zsync file published beside it. APPIMAGE_UPDATE_REPO= makes an image without.
    REPO="${APPIMAGE_UPDATE_REPO-${GITHUB_REPOSITORY:-AlienTechSoftware/pubcraft}}"
    UPDATE=()
    if [[ -n "$REPO" ]]; then
        UPDATE=(--updateinformation "gh-releases-zsync|${REPO%%/*}|${REPO#*/}|latest|pubcraft-*-linux-$ARCH.AppImage.zsync")
    fi
    # Built beside the other work, then moved: an older .zsync is never taken for this one's.
    mkdir "$WORK/appimage"
    (
        cd "$WORK/appimage"
        appimagetool ${UPDATE[@]+"${UPDATE[@]}"} "$APPDIR" "$BASENAME.AppImage"
        if [[ -n "$REPO" && ! -f "$BASENAME.AppImage.zsync" ]]; then
            need_command zsyncmake
            zsyncmake -u "$BASENAME.AppImage" -o "$BASENAME.AppImage.zsync" "$BASENAME.AppImage"
        fi
    )
    mv -f "$WORK/appimage/"* "$DIST/"
    echo "wrote $DIST/$BASENAME.AppImage"
fi
echo "==> done: $DIST"
