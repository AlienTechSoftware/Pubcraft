# Releasing

Only the owner releases.

1. Set `version` under `[workspace.package]` in `Cargo.toml`, run `cargo check` so that `Cargo.lock`
   follows, and merge that with CI green.
2. Tag the commit and push the tag:

   ```bash
   git tag v0.2.0
   ```

   ```bash
   git push origin v0.2.0
   ```

3. The Release workflow builds for Linux, Windows and macOS (ARM), runs each program once, signs where
   the files came from, and makes a **draft** release with checksums.
4. Download each archive, start it, open a publication and print or export it. Then publish the draft.

The workflow stops when the tag and the version differ. Started by hand it makes a draft called
`v0.2.0-dev.<commit>`, which is a way to try it.

The archives hold `pubcraft`, `pubcraft-cli`, the README, the attributions and the licences. They are not
signed or notarised, so Windows and macOS warn about them, and there are no installers yet.
