# Contributing to Climit

Keep monitoring, enforcement, handoffs and the desktop independent. Prefer small changes in the shared Rust core with provider-specific normalization in adapters. Read [AGENTS.md](AGENTS.md) and [DESIGN.md](DESIGN.md). Avoid telemetry, automatic hook changes and project-specific assumptions.

Use a branch and a pull request. Describe the affected platforms, tests and user-visible changes. Include synthetic examples only. Do not share real logs, credentials, project paths or summaries.

```sh
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
npm ci
npm run version:check
node --test tests/check-ci.mjs
npm run build
```

On macOS or Windows also run the desktop checks.

```sh
cargo test --locked --features desktop --lib --bin climit-desktop
cargo clippy --locked --features desktop --all-targets -- -D warnings
```

For installers and release tooling on Unix run the following with dash, Ruby, OpenSSL and ShellCheck available.

```sh
sh tests/run.sh
TEST_SHELL=dash dash tests/run.sh
shellcheck install.sh install-cli.sh tests/run.sh
node tests/release.mjs
```

Use disposable profiles and fake usage. Tests must never change live integrations or spend provider quota. Distinguish cross-compilation from native execution. See [release operations](docs/releases.md) for bundling and publication.
