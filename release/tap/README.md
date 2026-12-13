# Climit Homebrew tap

The tap follows stable [Climit releases](https://github.com/anton-chernokulskyi/climit/releases) after verification of the signed checksum manifest. Available after the first stable release.

Install either the macOS app with bundled CLI or the standalone CLI. Both provide `bin/climit`. Remove integrations and uninstall the current package before switching. Beta builds are excluded.

```sh
brew install --cask anton-chernokulskyi/tap/climit
# OR
brew install anton-chernokulskyi/tap/climit-cli
```

Update with `brew upgrade --cask climit` or `brew upgrade climit-cli`. The app has no Apple notarization. Homebrew or macOS may block installation. Before uninstalling, remove the integrations you enabled and disable launch at login. Local handoffs and settings remain.
