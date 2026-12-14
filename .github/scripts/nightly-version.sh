#!/usr/bin/env bash
# Choose a nightly's version. Reads the tags of published releases from standard input, and takes the
# version in Cargo.toml. Prints the last release ("none" without one), the version to release, and
# whether Cargo.toml has to be changed for it. Adapted from NoteCraft's: there the nightly writes its
# version to main; here main keeps the version its owner gave it, and a higher one there is used.
set -euo pipefail

workspace=${1:?usage: nightly-version.sh <version in Cargo.toml> < published tags}
number='(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)'
base=${workspace%%-*}
if [[ ! $base =~ ^$number$ ]]; then
  printf 'Cannot choose a nightly version from workspace version %s\n' "$workspace" >&2
  exit 1
fi
order() { sort -t. -k1,1n -k2,2n -k3,3n | tail -n 1; }

last=$(sed -nE "s/^v($number)$/\1/p" | order)
version=$base
if [[ -n $last && $(printf '%s\n%s\n' "$last" "$base" | order) == "$last" ]]; then
  IFS=. read -r major minor patch <<<"$last"
  version="$major.$minor.$((patch + 1))"
fi
change=true
if [[ "$workspace" == "$version" ]]; then change=false; fi
printf '%s %s %s\n' "${last:-none}" "$version" "$change"
