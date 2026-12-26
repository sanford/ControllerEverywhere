# Making a release

1. Set `version` in `Cargo.toml`, run `cargo check` so `Cargo.lock` follows, and commit.
2. Tag it and push: `git tag v0.1.0 && git push origin main v0.1.0`.
3. The Release workflow builds and tests the Windows program, then waits. Approve the `release` environment on the run's page, and it's signed and put in a draft release.
4. On the Mac with the certificate: `scripts/release-mac.sh v0.1.0`. It signs, notarizes and adds the Mac app to the draft.
5. Try both downloads, edit the notes, and publish the draft.

## Signing

Both are signed by **Awesome Machinery, LLC**.

| | Windows | macOS |
|---|---|---|
| Where | GitHub Actions, the `sign` job | A Mac, by hand |
| Key | In Azure Artifact Signing. It never leaves | In that Mac's keychain. It never goes to GitHub |
| Who can use it | This repository's `release` environment: `v*` tags, once approved | Whoever has that Mac |

No password is stored in GitHub. Azure trusts GitHub's word on which repository and environment is asking, through a *federated credential*. The `release` environment has these variables, none of them secret: `AZURE_CLIENT_ID`, `AZURE_TENANT_ID`, `AZURE_SUBSCRIPTION_ID`, `AZURE_SIGNING_ENDPOINT`, `AZURE_SIGNING_ACCOUNT`, `AZURE_SIGNING_PROFILE`.

New signatures don't stop every Windows SmartScreen warning at once. They fade as more people run signed releases.
