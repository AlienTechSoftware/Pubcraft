#!/usr/bin/env bash
# Copy the texts that travel with every copy of Pubcraft into one folder: the README, what was made by
# others, the licences in licenses/, and those of the bundled fonts, which ask for it.
# packaging/windows/package.ps1 does the same for Windows; keep the two alike.
#
# usage: packaging/stage-notices.sh <destination folder>
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEST="${1:?usage: stage-notices.sh <destination folder>}"

mkdir -p "$DEST/licenses/fonts"
install -m 644 "$ROOT/README.md" "$ROOT/ATTRIBUTION.md" "$DEST/"
install -m 644 "$ROOT"/licenses/*.txt "$DEST/licenses/"
# Pubcraft's own, once it has one.
for own in "$ROOT"/LICENSE*; do
    if [[ -f "$own" ]]; then install -m 644 "$own" "$DEST/"; fi
done
count=0
for text in "$ROOT"/crates/fonts/assets/*/OFL.txt; do
    family="$(basename "$(dirname "$text")")"
    install -m 644 "$text" "$DEST/licenses/fonts/$family-OFL.txt"
    count=$((count + 1))
done
families=$(find "$ROOT/crates/fonts/assets" -mindepth 1 -maxdepth 1 -type d | wc -l)
[[ "$count" -gt 0 && "$count" -eq "$families" ]] || { echo "$count font licences for $families bundled families" >&2; exit 1; }
