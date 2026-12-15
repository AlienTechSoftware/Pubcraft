# Releasing

There are two ways. Both build the same packages with `.github/workflows/packaging.yml`.

## Every night, by itself

`nightly-release.yml` runs at 07:00 UTC. When something was merged to `main` since the last release and
`main`'s CI is green, it takes the next version, tests and packages it, and **publishes** the release. No
one has to do anything, and no one looks it over first.

The commit it tags is `main` with the new version in `Cargo.toml`. That commit is not on `main`; nothing
is ever pushed there. If a step fails, nothing is published and the next night tries again.

- Now: **Actions > Nightly release > Run workflow**. *force* releases though nothing changed.
- Never: **Actions > Nightly release > ... > Disable workflow**.

The last part of the version goes up by one each time. To start a new one, such as 0.3.0, merge
`cargo xtask version 0.3.0`.

## When the owner asks for one

1. Set the version, and merge that with CI green:

   ```bash
   cargo xtask version 0.3.0
   ```

2. Tag the commit and push the tag:

   ```bash
   git tag v0.3.0
   ```

   ```bash
   git push origin v0.3.0
   ```

3. `release.yml` builds everything and makes a **draft**. Download, start, open and print. Then publish it.

It stops when the tag and the version differ.

## What is made

| System | Files |
|---|---|
| Linux, x86-64 and ARM | `.deb`, `.rpm`, Arch package, AppImage, Flatpak, `.tar.gz` |
| Windows, x86-64 | `.msi`, portable `.zip` |
| macOS, Apple silicon and Intel | `.dmg`, and a `.zip` with the command line |

Each is installed or unpacked and started once before it counts. With them come `SHA256SUMS.txt` and an
attestation that says which commit and workflow made them.

To try the packages without releasing: **Actions > Packaging > Run workflow**.

## Windows desktop smoke check

The published [v0.1.1 Windows x64 portable ZIP](https://github.com/AlienTechSoftware/pubcraft/releases/tag/v0.1.1)
was unpacked and launched on Windows 11 26H2, build 26300. In the app, the check drew a text box in
a blank publication, entered a short label, saved it through the Windows **Save As** dialog, and
reopened the saved `.pubx` through **Open**. The label remained visible. **File > Export > PDF**
produced a PDF through the Windows save dialog.

This check covers the portable package. The MSI and physical printing remain separate checks.

## Signing

Without these secrets everything is built, unsigned, and Windows and macOS warn about it.

| Secret | For |
|---|---|
| `WINDOWS_CERTIFICATE`, `WINDOWS_CERTIFICATE_PASSWORD` | Signing the Windows program and installer: a `.pfx` in base64 |
| `APPLE_DEVELOPER_ID_P12`, `APPLE_DEVELOPER_ID_P12_PASSWORD`, `APPLE_SIGNING_IDENTITY` | Signing the Mac program: a `.p12` in base64 |
| `APPLE_TEAM_ID`, `APPLE_ID`, `APPLE_APP_PASSWORD` | Having Apple notarise it |
| `LINUX_GPG_PRIVATE_KEY`, `LINUX_GPG_PASSPHRASE` | Signing the checksums |
