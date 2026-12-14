# Changelog

## 1.0.0-beta.2

Install Beta 2 manually from the assets below. On macOS, quit Climit and replace the app in Applications with the copy from the universal DMG. On Windows, run the x64 setup EXE. Existing settings and history stay in place.

- Windows tray preview for WSL 2. Select one distribution under Settings → Environment. Install the matching Linux CLI inside WSL. Live WSL testing is pending.
- Adjust limits without dimming the switches. Rapid clicks now save the final value.
- Respect Claude usage rate limits and show the next retry time.
- Distinguish an empty stable update feed from a GitHub connection error.

[Installation and verification](https://github.com/anton-chernokulskyi/climit/blob/v1.0.0-beta.2/README.md#install-and-update) · [WSL setup](https://github.com/anton-chernokulskyi/climit/blob/v1.0.0-beta.2/README.md#windows-tray-with-wsl-2) · [Beta checklist](https://github.com/anton-chernokulskyi/climit/blob/v1.0.0-beta.2/docs/beta.md)

The macOS build has an ad-hoc signature and no Apple notarization. Windows builds lack an Authenticode certificate. The operating system may warn or block installation.

## 1.0.0-beta.1

First public beta. Download the universal DMG for macOS, the x64 setup EXE for Windows or a standalone CLI archive for your platform. The stable update feed and Homebrew tap skip prereleases.

[Installation and verification](https://github.com/anton-chernokulskyi/climit/blob/v1.0.0-beta.1/README.md#install-and-update) · [Migrating from the shell preview](https://github.com/anton-chernokulskyi/climit/blob/v1.0.0-beta.1/docs/migration.md) · [Beta checklist](https://github.com/anton-chernokulskyi/climit/blob/v1.0.0-beta.1/docs/beta.md)

- Monitor Claude Code, Codex and Antigravity from the menu bar, system tray or CLI.
- Show available quota windows and configure per-provider budgets and optional hooks.
- Browse local handoffs across worktrees and copy saved Markdown summaries.
- Install a standalone CLI or use the bundled CLI. Direct desktop builds support signed updates.

The macOS build has an ad-hoc signature and no Apple notarization. Windows builds lack an Authenticode certificate. The operating system may warn or block installation. See README.md for verification and build instructions.
