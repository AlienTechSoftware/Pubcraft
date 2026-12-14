#!/usr/bin/env bash
# Check the Linux packages in a folder: what is in them, and that the programs in them work.
#
# usage: packaging/linux/test.sh [folder, dist/linux if left out]
#
# Looks at every package it finds there and has the tools for; a folder without any is a failure.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
DIST="$(cd "${1:-$ROOT/dist/linux}" && pwd)"
VERSION="$(bash "$ROOT/packaging/version.sh")"
APP_ID=io.github.dwaa1660.pubcraft
WORK="$(mktemp -d)"
trap 'rm -rf -- "${WORK:?}"' EXIT
checked=0

fail() { echo "::error::$*" >&2; exit 1; }

# What every package installs, below /usr.
FILES=(bin/pubcraft bin/pubcraft-cli
    "share/applications/$APP_ID.desktop" "share/metainfo/$APP_ID.metainfo.xml" "share/mime/packages/$APP_ID.xml"
    "share/icons/hicolor/256x256/apps/$APP_ID.png"
    share/doc/pubcraft/ATTRIBUTION.md share/doc/pubcraft/licenses/NoteCraft-MIT.txt
    share/doc/pubcraft/licenses/fonts/carlito-OFL.txt)

# holds <list of files> <prefix> <package name>
holds() {
    local f
    sed 's|^\./||; s|^/||' "$1" > "$WORK/names"
    for f in "${FILES[@]}"; do
        grep -Fxq "$2$f" "$WORK/names" || fail "$3 has no $2$f"
    done
}

# works <folder with the programs> <package name>: they start, and one publication becomes a PDF.
works() {
    local cli="$1/pubcraft-cli" d
    d="$(mktemp -d "$WORK/run.XXXX")"
    [[ "$("$1/pubcraft" --version)" == "pubcraft $VERSION" ]] || fail "$2: wrong version of pubcraft"
    [[ "$("$cli" --version)" == "pubcraft-cli $VERSION" ]] || fail "$2: wrong version of pubcraft-cli"
    "$cli" new newsletter "$d/a.pubx"
    "$cli" export "$d/a.pubx" "$d/a.pdf"
    [[ "$(head -c 5 "$d/a.pdf")" == "%PDF-" ]] || fail "$2: the export is not a PDF"
    printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"0"}}}' \
        | "$cli" mcp > "$d/mcp"
    grep -Fq '"protocolVersion":"2025-06-18"' "$d/mcp" || fail "$2: the MCP server does not answer"
}

for f in "$DIST"/*; do
    name="$(basename "$f")"
    list="$WORK/list"
    case "$name" in
        *.tar.gz)
            base="${name%.tar.gz}"
            tar -tzf "$f" > "$list"
            ! grep -v "^$base/" "$list" || fail "$name has files outside $base/"
            holds "$list" "$base/" "$name"
            mkdir "$WORK/tar" && tar -xzf "$f" -C "$WORK/tar"
            works "$WORK/tar/$base/bin" "$name" ;;
        *.deb)
            command -v dpkg-deb >/dev/null || continue
            dpkg-deb --fsys-tarfile "$f" | tar -t > "$list"
            holds "$list" usr/ "$name"
            [[ "$(dpkg-deb -f "$f" Package)" == pubcraft && "$(dpkg-deb -f "$f" Version)" == "$VERSION"* ]] || fail "$name: wrong name or version"
            mkdir "$WORK/deb" && dpkg-deb -x "$f" "$WORK/deb"
            works "$WORK/deb/usr/bin" "$name" ;;
        *.rpm)
            command -v rpm >/dev/null || continue
            rpm -qlp "$f" > "$list"
            holds "$list" usr/ "$name" ;;
        *.pkg.tar.zst)
            command -v zstd >/dev/null || continue
            tar --zstd -tf "$f" > "$list"
            holds "$list" usr/ "$name"
            mkdir "$WORK/arch" && tar --zstd -xf "$f" -C "$WORK/arch"
            works "$WORK/arch/usr/bin" "$name" ;;
        *.AppImage)
            chmod +x "$f"
            (cd "$WORK" && "$f" --appimage-extract >/dev/null)
            (cd "$WORK/squashfs-root/usr" && find . -type f) > "$list"
            holds "$list" "" "$name"
            works "$WORK/squashfs-root/usr/bin" "$name"
            [[ "$("$WORK/squashfs-root/AppRun" --version)" == "pubcraft $VERSION" ]] || fail "$name: AppRun does not start the window's program"
            [[ "$("$WORK/squashfs-root/AppRun" --cli --version)" == "pubcraft-cli $VERSION" ]] || fail "$name: AppRun --cli does not start the command line" ;;
        *.flatpak)
            # Installed for this user only for the check, unless it is there already.
            command -v flatpak >/dev/null || continue
            if flatpak info --user "$APP_ID" >/dev/null 2>&1; then echo "$APP_ID is installed here: $name not checked"; continue; fi
            flatpak install --user -y --noninteractive "$f"
            said="$(flatpak run --command=pubcraft "$APP_ID" --version || true)"
            cli="$(flatpak run --command=pubcraft-cli "$APP_ID" --version || true)"
            flatpak uninstall --user -y --noninteractive "$APP_ID" >/dev/null
            [[ "$said" == "pubcraft $VERSION" && "$cli" == "pubcraft-cli $VERSION" ]] || fail "$name: says '$said' and '$cli'" ;;
        *) continue ;;
    esac
    echo "ok: $name"
    checked=$((checked + 1))
done
[[ "$checked" -gt 0 ]] || fail "no package to check in $DIST"
