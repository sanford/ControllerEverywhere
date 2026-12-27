# Making a release

1. Set `version` in `Cargo.toml`, run `cargo check` so `Cargo.lock` follows, and commit. Leave `[skip ci]` out of that commit's message, or GitHub skips the release too.
2. Tag it and push: `git tag v0.1.0 && git push origin main v0.1.0`.
3. The Release workflow builds and tests the Windows program, then waits. Approve the `release` environment on the run's page, and it's signed, and its installer, `ControllerEverywhere-Setup.exe`, is put in a draft release with the package that running copies update from.
4. On the Mac with the certificate, once the draft is there: `scripts/release-mac.sh v0.1.0`. It signs and notarizes the app and `ControllerEverywhere.dmg`, and adds the DMG, the Mac's package and `updates.json` to the draft.
5. Install from both downloads, uninstall, edit the notes, and publish the draft. **Every running copy updates to it within hours**, so this is the step to be sure about. A release marked as a pre-release isn't offered to them.
6. `scripts/release-tap.sh v0.1.0` puts it in the Homebrew tap.

## Updates

A running copy reads `updates.json` from the newest release, soon after it starts and every few hours. It takes only a package whose programs are signed by Awesome Machinery and say they're the newer version, waits until the controller hasn't been used for five minutes, and has Velopack's updater put it in place. If the new version doesn't keep running for half a minute, the old one is put back and that version isn't tried again. What happened is in `update.log`, in the app's folder. `crates/app/src/update.rs` has the details.

To take a release back, publish a newer version. Nobody is moved to an older one.

`scripts/try-update-mac.sh` has a debug build do all of it for real. CI does the same on Windows.

## Signing

Both are signed by **Awesome Machinery, LLC**.

| | Windows | macOS |
|---|---|---|
| Where | GitHub Actions, the `sign` job | A Mac, by hand |
| Key | In Azure Artifact Signing. It never leaves | In that Mac's keychain. It never goes to GitHub |
| Who can use it | This repository's `release` environment: `v*` tags, once approved | Whoever has that Mac |

No password is stored in GitHub. Azure trusts GitHub's word on which repository and environment is asking, through a *federated credential*. The `release` environment has these variables, none of them secret: `AZURE_CLIENT_ID`, `AZURE_TENANT_ID`, `AZURE_SUBSCRIPTION_ID`, `AZURE_SIGNING_ENDPOINT`, `AZURE_SIGNING_ACCOUNT`, `AZURE_SIGNING_PROFILE`.

New signatures don't stop every Windows SmartScreen warning at once. They fade as more people run signed releases.
