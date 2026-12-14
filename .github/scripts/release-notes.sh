#!/usr/bin/env bash
# Print what stands above the list of changes in a release.
# usage: release-notes.sh <owner/repository> <first line>
set -euo pipefail
repo=${1:?} first=${2:?}
cat <<EOF
**$first** Pubcraft is not finished: keep a copy of every publication you care about. What is missing is in [docs/gaps.md](https://github.com/$repo/blob/main/docs/gaps.md).

| For | Take |
|---|---|
| Windows | \`windows-x64.msi\`, or \`windows-x64-portable.zip\` to run without installing |
| macOS | \`macos-aarch64.dmg\` for Apple silicon, \`macos-x86_64.dmg\` for Intel |
| Debian, Ubuntu, Mint | \`.deb\` |
| Fedora, openSUSE | \`.rpm\` |
| Arch | \`.pkg.tar.zst\` |
| Any Linux | \`.AppImage\`, \`.flatpak\` or \`.tar.gz\` |

The files may be unsigned. Windows may say it protected your PC: choose More info, then Run anyway. macOS may refuse to open the app: allow it in System Settings, Privacy & Security.

Check a download against \`SHA256SUMS.txt\`, or where it was built with \`gh attestation verify <file> --repo $repo\`.
EOF
