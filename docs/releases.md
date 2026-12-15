# Publishing Climit

## First release

The public source belongs in `anton-chernokulskyi/climit`. The independent `anton-chernokulskyi/homebrew-tap` checkout uses the **contents** of `release/tap/` at its root, including the hidden workflow. Review each checkout before its first commit. A public Git history exposes author emails and old files. Use the personal account when pushing. GitHub requires permission to write workflow files in addition to repository access.

Two Actions secrets in the main repository sign releases. Keep encrypted offline backups of both private keys. The public verification material is in `release/updater.pub` and `release/checksums.pem`. Never check private keys into Git or include them in logs. The signing step runs only in the manual release workflow. Protect main, restrict collaborator access and review changes to workflows, the lockfiles and release scripts before signing.

| Secret | Use |
| --- | --- |
| TAURI_SIGNING_PRIVATE_KEY | Tauri signing key without a password, used for version-bound desktop signatures |
| CHECKSUMS_PRIVATE_KEY | RSA PEM key for the SHA-256 manifest checked by the CLI installer and tap |

Loss of an updater key can require manual reinstallation. Ship a transition release signed by the old key with the new public key before retiring an uncompromised key. Rotate the checksum public key in the installer, main repository and tap together. If compromised, stop publishing and announce recovery through an independently verified channel.

## Between releases

Keep completed user-facing changes in [CHANGELOG.md](../CHANGELOG.md) under
`## Unreleased`. Include the entry with the change. Group entries under Added,
Changed or Fixed as needed. Keep the current version until the next release is chosen.

## Continuous integration

Pushes to main and pull requests run the Rust tests, lint checks and frontend
build. macOS and Windows also run the desktop checks against development
binaries. A newer push supersedes older checks on the same branch or PR.
Tags and changes limited to Markdown or `docs/` skip automatic runs.

Use **Actions → test → Run workflow** to exercise the full source builds,
installers, archives and disposable signing fixtures without creating a release.
Manual runs have independent concurrency groups. Only main writes Rust
dependency caches, separated by job and runner platform.

**Prepare release** starts direct packages and source bundle checks in parallel
after validating the revision. It waits for the main push checks for that exact
commit and reuses a successful result. Missing, skipped or cancelled checks run
again. A failed push check blocks the draft. Rerun that check after a transient
failure. Signing requires successful tests and packages from the selected
revision. Only packages built by the current release run enter the signing job.

The native CI jobs and each direct release package run
`node tests/handoff-upgrade.mjs <path-to-climit>` against an isolated Beta 3
store. The release check uses the CLI from the universal Mac app or the
Windows or Linux release binary, even when push checks are reused. A failure
blocks the draft. Keep the Beta 3 fixture when adding new storage formats.
Add a fixture for each new format and verify it against the version that
wrote it. This checks data compatibility independently of OS installer tests.

## Prepare a draft

Work on main with a reviewed, clean checkout. Use patch versions for fixes, minor versions for backwards-compatible features and major versions for breaking CLI, config or data changes. For test builds use a suffix like `-beta.1` or `-rc.1`. Prereleases stay out of the stable feed and tap.

1. For a version change run `npm run version:prepare -- 1.0.1`. This updates VERSION, Rust and npm metadata and lockfiles. Tauri inherits Cargo's version. Move the ready entries from `## Unreleased` into a matching `## 1.0.1` section immediately below it. Leave `## Unreleased` in place. Review the versioned section. The draft workflow automatically adds a link to the latest README on main above the notes for both stable releases and prereleases. Keep version-specific installation links pinned to the release tag. The updater manifest retains the original changelog text.
2. Run `npm run version:check` and the [contributor checks](../CONTRIBUTING.md). Review, commit and push the source yourself. No release script commits or pushes the main repository.
3. For this example run `npm run release -- 1.0.1` with gh authenticated to the maintainer account. Alternatively dispatch **Prepare release** on main with the exact version and full main commit SHA. This requires the workflow already on GitHub.
4. Actions checks the revision and tag availability, runs the test matrix, builds platform packages and verifies signatures. Review the resulting **draft**, the target SHA, notes, checksums and test logs. Delete a failed draft before retrying. Never reuse a published version.
5. Check fresh installs, updates from the previous release, login launch, native tray actions, integration paths and removal on the target systems. Use temporary profiles. Windows installation tests require disposable GitHub-hosted runners. For the first release, exercise the update scenario with test versions and disposable keys. Record any untested platforms explicitly.
6. Only **Publish release** makes the draft public and creates the release tag. Keep a prerelease marked as such. For a stable release confirm it is marked latest. Verify the public download URLs and `latest.json`. Consider GitHub immutable releases to prevent later replacement.
7. The tap runs independently at 17 minutes past every sixth UTC hour or via **Sync signed stable release**. Enable its schedule after the first stable release. Its scoped GitHub token must be able to push to main. Check the first sync and test both install commands separately. Scheduled workflows may be delayed or disabled after inactivity.

The public GitHub-hosted runner matrix uses standard machines. CI artifacts are transient test results. Distribute only verified release assets. No Apple Developer ID, notarization, Windows Authenticode or WinGet publication is configured.

## Local checks

With Rust, Node 24, Ruby, dash and OpenSSL installed, run `npm ci`, `cargo test --locked` and `node tests/release.mjs`. The exercise builds a prerelease and two stable CLI versions offline using cached crates, signs fixture releases with disposable keys, tests CLI upgrades, checks integration ownership, rejects tampering and rollback, rejects beta manifests on stable channels and exercises both Homebrew install guards. The desktop archives in this exercise are fixtures.

For a real universal Mac build quit any running Climit instance first. Run the following in a clean checkout.

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
CLIMIT_CHANNEL=direct npm run desktop -- --target universal-apple-darwin --no-bundle
node release/package.mjs
```

The packaging script combines both CLI slices before bundling, signs the inner tools and app ad hoc, verifies the unpacked updater archive, builds a DMG and a separate Homebrew ZIP and runs isolated WebView checks. The Homebrew marker is part of the signed app bundle. Keep source builds on their default channel.

## Recovery

Roll forward with a patched version. If necessary, stop advertising a broken release as latest. Never move a published tag. The script installer rejects a lower version. Manually restoring an older version requires checking file format compatibility and backing up local data first. If changing installation channels, remove hooks using the old executable before moving it and explicitly enable them again at the final path.
