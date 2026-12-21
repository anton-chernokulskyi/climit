# Changelog

## Unreleased

## 1.0.0-beta.5

Beta 5 adds model limits for Claude Code, including Fable, and a single view of simultaneous alerts. The guard now explains when it is waiting for fresh usage data.

Install this beta manually. On macOS, quit Climit and replace the app in Applications using the universal DMG. On Windows, run the x64 installer. If you use WSL 2, update the Linux CLI in your selected distribution to the same version. Keep the same installation path and profile to retain your integrations, settings, history and handoffs.

### Added

- Open the alert count to review simultaneous limits across providers, quota pools and models. Select an alert for provider details.
- Reset times default to a countdown. Select Date & time in Settings for local reset times.
- The Claude Code overview shows a separate usage bar, percentage and reset time for each reported weekly model limit, including Fable.

### Changed

- Usage percentages and alerts identify the affected window. The tray tooltip includes weekly, five-hour and model usage. Claude hook denials name the model when a model quota triggers a stop.
- The overview grows to fit model limits and alerts up to the available screen height. Footer controls have more space below them.
- Hovering over a provider highlights the full width of its row. Labels and usage bars stay aligned with the header.

### Fixed

- Changing the weekly handoff threshold keeps daily pacing alerts in sync with the hook.
- The Antigravity status line now shows the same usage as the guard at whole percentages, including 66% when 34% remains.
- A model can now raise its own desktop alert while the shared weekly quota is below the warning threshold. Monitoring labels describe thresholds without implying that a hook will run.
- The panel, tray, CLI and Antigravity status line keep fractional usage below the next whole-percent threshold. For example, 89.999% displays as 89.9%.
- Usage Guard shows when it is waiting for fresh readings. The desktop rechecks limits locally when a reading expires, a quota resets or a pause ends.
- Handoff shortcuts follow hook decisions. A hard stop takes priority over a simultaneous handoff, and automatic handoffs remain available with blocking off.
- Claude ignores a model limit with a malformed reset date while keeping valid limits for other models.
- Usage Guard stays off until the provider hook is installed and blocking is enabled. The switch shows its status and asks before installing a hook. Turning off blocking keeps the hook and thresholds in place.
- The macOS menu bar tooltip hides immediately when you move the pointer away or click the icon.

## 1.0.0-beta.4

Install Beta 4 manually. On macOS, quit Climit and replace the app in Applications from the universal DMG. On Windows, run the x64 setup EXE. For WSL 2, also update the Linux CLI in your selected distribution. Live WSL testing is pending. Keep the same profile to retain your settings, history and handoffs.

### Added

- Open the complete handoff folder from the Handoffs toolbar, including custom locations and the selected WSL distribution.
- CI and release packaging check that Beta 3 handoffs remain readable and unchanged in default and custom stores.
- Open Update details for the reading source and next check time. Claude Code and Antigravity show local 24-hour check counts. Claude Code also shows API requests, HTTP 429 responses and the last successful API update.

### Changed

- Claude usage checks adjust to activity and nearby thresholds. Fresh status-line data can defer API requests. Repeated HTTP 429 responses increase the minimum wait to 5, 10, 20, 30 and 60 minutes. Longer server delays take priority.
- The footer keeps guard controls visible during warnings, handoffs and stops. Each provider shows its own errors, retry button or automatic retry time. Last reading switches from minutes to hours and minutes, then to a date and time after 24 hours.
- Codex allocates less memory when scanning long session logs. Cached Codex and Antigravity reads avoid a second usage file read.

### Fixed

- A failed Claude check remains visible between retries. Repeated manual refreshes share a short cooldown with the desktop app and hooks.

## 1.0.0-beta.3

Install Beta 3 manually. On macOS, quit Climit and replace the app in Applications with the copy from the universal DMG. On Windows, run the x64 setup EXE. For WSL 2, also update the Linux CLI in your selected distribution. Live WSL testing is pending. Existing settings and history stay in place.

### Added

- Settings → Handoff lets you view the default prompt, write your own or link a Markdown file. Preview the rendered instruction and restore the default without changing saved handoffs.
- Usage bars mark configured warning, handoff and stop thresholds. Hover over a bar to see the percentages.

### Changed

- Daily budget is now Usage pacing. It defaults to Off and keeps saved modes. Pacing targets and extra allowance controls appear only when enabled.
- Open a provider’s settings from Weekly guard. Adjust Warning, Handoff and Stop independently on one weekly scale. Each slider stops one percentage point before its neighbor. Drag to preview thresholds and release to save.
- The panel distinguishes monitoring from installed, enabled guards and shows partial coverage. Choose a provider before enabling its hook. Only configured guards appear in the pause menu.

### Fixed

- The overview and provider details now hide the reset time and tooltip for unused five-hour limits. Weekly reset times remain visible.

[Installation and verification](https://github.com/anton-chernokulskyi/climit/blob/v1.0.0-beta.3/README.md#install-and-update) · [WSL setup](https://github.com/anton-chernokulskyi/climit/blob/v1.0.0-beta.3/README.md#windows-tray-with-wsl-2) · [Beta checklist](https://github.com/anton-chernokulskyi/climit/blob/v1.0.0-beta.3/docs/beta.md)

The macOS build has an ad-hoc signature and no Apple notarization. Windows builds lack an Authenticode certificate. The operating system may warn or block installation.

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
