#!/usr/bin/env bash
# Put the files of every package into one folder for a release, with one list of checksums, and stop if
# one is missing.
#
# usage: gather-release.sh <folder with the downloaded artifacts> <folder to make> <version>
set -euo pipefail
from=${1:?} to=${2:?} version=${3:?}
[[ ! -e "$to" ]] || { echo "::error::$to is there already" >&2; exit 1; }
mkdir -p "$to"
while IFS= read -r -d '' f; do
  name=$(basename "$f")
  [[ ! -e "$to/$name" ]] || { echo "::error::two files are called $name" >&2; exit 1; }
  cp "$f" "$to/"
done < <(find "$from" -type f -print0)

missing=0
for want in \
  linux-{x86_64,aarch64}.{tar.gz,AppImage,AppImage.zsync,deb,rpm,pkg.tar.zst,flatpak} \
  windows-x64.msi windows-x64-portable.zip macos-{x86_64,aarch64}.dmg; do
  [[ -s "$to/pubcraft-$version-$want" ]] || { echo "::error::no pubcraft-$version-$want" >&2; missing=1; }
done
for arch in x86_64 aarch64; do
  [[ -s "$to/pubcraft-cli-$version-macos-$arch.zip" ]] || { echo "::error::no pubcraft-cli-$version-macos-$arch.zip" >&2; missing=1; }
done
[[ "$missing" == 0 ]] || exit 1
(cd "$to" && sha256sum -- * > ../SHA256SUMS.txt && mv ../SHA256SUMS.txt .)
cat "$to/SHA256SUMS.txt"
