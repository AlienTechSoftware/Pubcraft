#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"

assert_plan() {
  local expected=$1 workspace=$2 published=$3 actual
  actual=$(bash nightly-version.sh "$workspace" <<<"$published")
  if [[ "$actual" != "$expected" ]]; then
    printf 'Expected %s for workspace %s, got %s\n' "$expected" "$workspace" "$actual" >&2
    return 1
  fi
}

# The first release is the version in Cargo.toml.
assert_plan 'none 0.1.0 false' 0.1.0 ''
# Every night after that counts up, though Cargo.toml stays as it was.
assert_plan '0.1.0 0.1.1 true' 0.1.0 'v0.1.0'
assert_plan '0.1.7 0.1.8 true' 0.1.0 $'v0.1.7\nv0.1.0'
# A higher version in Cargo.toml is the next one.
assert_plan '0.1.7 0.2.0 false' 0.2.0 'v0.1.7'
# Numbers are compared as numbers, in whatever order the releases come.
assert_plan '0.10.9 0.10.10 true' 0.9.99 $'v0.10.9\nv0.9.99\nv0.10.8'
# Pre-releases and other tags do not count.
assert_plan 'none 0.0.9 true' 0.0.9-rc.1 $'nothing\nv0.0.9-rc.1'
if bash nightly-version.sh nonsense </dev/null 2>/dev/null; then
  echo 'A version that is none was accepted' >&2
  exit 1
fi
echo 'Nightly version selection passed.'
