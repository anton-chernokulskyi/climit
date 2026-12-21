# Climit

Track **Claude Code, Codex and Google Antigravity** usage from the macOS menu bar, Windows tray or CLI. Check reset times, set limits and ask your agent for a Markdown handoff before a stop.

**[Downloads](https://github.com/anton-chernokulskyi/climit/releases)** · [Installation](#install-and-update) · [CLI](#cli) · [Windows with WSL 2](#windows-tray-with-wsl-2) · [Changelog](CHANGELOG.md)

## See how much room you have left

**Beta 5** shows Claude Code model limits, including Fable, alongside shared weekly and five-hour usage. Open the alert count to see which providers and models reached a threshold. The screenshots use sample data.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/usage-dark.png">
    <img src="docs/screenshots/usage-light.png" width="320" alt="Fable at 96%, Codex at 89.6% and four simultaneous alerts across three providers">
  </picture>
  &ensp;
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/guard-dark.png">
    <img src="docs/screenshots/guard-light.png" width="320" alt="Claude Code weekly sliders set to warn at 50%, request a handoff at 80% and stop at 90%">
  </picture>
</p>

- **Compare usage at a glance.** Each bar shows one quota, including weekly model limits when Claude reports them. Hover over the bar for the measured percentage and thresholds. Select the alert count to see all affected providers and windows.
- **Set your own cutoffs.** Select a provider → **Weekly guard**. Drag Warning, Handoff and Stop independently. New profiles start at **80%**, **85%** and **90%**. The screenshots show custom settings and sample data.
- **Start with monitoring alone.** Select a provider → **Weekly guard** → **Usage guard** to enable blocking. Confirm the hook installation and restart the client. Turning off blocking keeps the hook installed. Warnings and automatic handoffs have separate controls. Hooks keep working when you close the app. A stop applies at the next supported hook and work already underway may continue.
- **Keep warnings and stops without automatic handoffs.** In **Weekly guard → Alerts & handoff**, turn off **Automatic handoff**. You can still save a handoff manually.

## Pick up where an agent left off

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/prompt-dark.png">
    <img src="docs/screenshots/prompt-light.png" width="320" alt="Custom handoff prompt asking for changes, test results and a next step in Markdown">
  </picture>
  &ensp;
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/handoffs-dark.png">
    <img src="docs/screenshots/handoffs-light.png" width="320" alt="Handoffs from three providers across multiple projects, with summary and snapshot statuses">
  </picture>
</p>

**Settings → Handoff** lets you preview the default prompt, write your own or link a Markdown file. The prompt is shared across providers in the selected environment. You can enable automatic handoffs separately for each provider.

**Handoffs** brings sessions from different projects together in one searchable list. Filter by provider or worktree, then search by branch or session. **Summary ready** means you can review and copy the Markdown into your next session. **Summary requested** means the agent still needs to save it. **Snapshot only** contains technical context.

Climit works with your existing agent or orchestrator. It stores handoffs locally and makes no model calls. [How handoffs work](docs/handoff.md)

## Platforms

| Platform | What to use |
| --- | --- |
| macOS | Menu bar app and bundled CLI |
| Windows x64 | Preview. Native tray app and CLI. CI tests the installed app. Manual tray and multi-display testing is pending. |
| Linux | x64 and ARM64 CLI packages target Ubuntu 22.04 (glibc 2.35 and OpenSSL 3). Build from source on other platforms. |
| WSL 2 | Use the Linux CLI in the client’s distribution. See [Windows tray support](#windows-tray-with-wsl-2). |

## Install and update

For **Climit 1.0.0 Beta 5**, look for `v1.0.0-beta.5` on [GitHub Releases](https://github.com/anton-chernokulskyi/climit/releases). Choose the universal DMG on macOS, the x64 setup EXE on Windows or the CLI archive matching your system. Verify the download as described below. If you used the shell preview, follow the [migration guide](docs/migration.md).

Install beta updates manually. On macOS, quit Climit before replacing the app. On Windows, run the new installer. If you use WSL 2, update the Linux CLI to match. Homebrew, the standalone installer and desktop update checks follow stable releases only. See the [beta checklist](docs/beta.md).

**Desktop.** On macOS open the Universal DMG, drag Climit into Applications and start it there. On Windows use the x64 setup EXE. The Mac app is ad-hoc signed with no Apple notarization. Windows builds lack Authenticode. OS security checks may warn or block installation. If you cannot verify a download, build from reviewed source. Do not disable system security checks.

In a direct desktop installation choose Settings → Check for stable updates. Daily checks are opt-in. The app contacts GitHub for the stable release manifest and installs only after confirmation and Tauri signature verification. Source and Homebrew installations use their own update method.

**Homebrew.** After the first stable [tap](https://github.com/anton-chernokulskyi/homebrew-tap) sync, choose the app with its CLI or the standalone CLI. Both provide the same command. Remove integrations and uninstall the current package before switching.

```sh
brew install --cask anton-chernokulskyi/tap/climit
# OR
brew install anton-chernokulskyi/tap/climit-cli
```

Use `brew upgrade --cask climit` or `brew upgrade climit-cli`. Before removal disable launch at login and uninstall the integrations you enabled. Then use `brew uninstall --cask climit` or `brew uninstall climit-cli`.

**Standalone CLI on macOS and Linux.** Download and review the installer from a trusted checkout. It needs curl, OpenSSL and tar. It verifies the signed manifest and archive digest, installs in `~/.local/bin` without sudo and leaves shell profiles alone. Add that directory to PATH if needed.

```sh
curl -fsSL https://raw.githubusercontent.com/anton-chernokulskyi/climit/main/install-cli.sh -o install-cli.sh
# Review the script before running it
sh install-cli.sh
```

Use `sh install-cli.sh --upgrade` for a managed binary. After removing any hooks, run `sh install-cli.sh --uninstall`. Handoffs, settings and history remain. A standalone Windows CLI ZIP is available in Releases.

**Verify manual downloads.** Obtain the public key from a trusted copy of the source. Download SHA256SUMS and SHA256SUMS.sig alongside the asset. Check the signature before comparing the SHA-256 of your download with its matching line.

```sh
openssl dgst -sha256 -verify release/checksums.pem -signature SHA256SUMS.sig SHA256SUMS
openssl dgst -sha256 Climit-1.0.0-beta.5-macOS-universal.dmg
```

See [changes](CHANGELOG.md), [contributing](CONTRIBUTING.md) and [publishing](docs/releases.md).

## Build

Use stable Rust (tested with 1.100.1), Node.js 24 and the [Tauri build prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS. The CLI alone only needs Rust and the system TLS development libraries (OpenSSL on Linux).

```sh
cargo build --locked --release --bin climit
npm ci
npm run desktop -- --bundles app
```

On Windows replace the last command with `npm run desktop -- --bundles nsis`. The app and installer are written to `target/release/bundle`. The standalone CLI lives in `target/release`. On macOS you can also run the bundled CLI at `/Applications/Climit.app/Contents/MacOS/climit`.

On macOS and Linux, `sh install.sh` in a checkout installs the standalone CLI to `~/.local/bin`. It leaves existing files and symlinks untouched. See [migration from the shell preview](docs/migration.md) if you have an earlier installation.

## Windows tray with WSL 2

**Preview in Beta 5.** Install the Windows x64 setup EXE and download the Linux CLI archive from the same release. The bridge has been tested with simulated distributions. Live WSL testing is pending.

1. Inside the distribution where your clients run, run `uname -m` as the default Linux user. Choose `linux-x64` for `x86_64` or `linux-arm64` for `aarch64`. Verify and extract the archive, then install the executable with `install -Dm755 climit ~/.local/bin/climit`. Confirm `~/.local/bin/climit version` reports `climit 1.0.0-beta.5`.
2. In the Windows tray app, open **Settings → Environment → Find WSL distributions**. Select a trusted distribution. Climit checks the Linux CLI before saving the choice.
3. Check the distribution name in the panel header. Usage, history, guard settings, integrations and handoffs now use that Linux profile. Enable hooks separately if desired. Theme, startup and app updates stay on Windows.

The app remembers one environment. While selected, refreshes can start WSL and keep it running. **Switch to Windows** stops new WSL polling. Existing hooks in either environment remain installed and no data is migrated. Windows folder drops and Show in Explorer are unavailable for Linux handoffs.

If the connection fails, run `wsl.exe --list --quiet` in PowerShell. With the correct distribution name, test the bridge without querying a provider.

```powershell
'{"op":"probe"}' | wsl.exe --distribution Ubuntu-24.04 --cd '~' --exec ./.local/bin/climit desktop-bridge
```

Expect JSON with protocol 1 and the CLI version. The bridge runs without a login shell, so custom paths set only in shell startup files are unavailable. For a live transport test on Windows, set `$env:CLIMIT_TEST_DISTRO = 'Ubuntu-24.04'` and run `cargo test --locked --features desktop --lib live_wsl_probe -- --ignored` from the checkout.

## Connect your clients

For monitoring alone, leave hooks uninstalled. Installing a hook enables warnings, quota enforcement and automatic handoff by default. Automatic checkpoints can include the project path, branch, commit and changed filenames. To keep only the stop, set `handoff off` and `warnings off` for the chosen client before installing its hook. [Handoff settings](docs/handoff.md) explain how to omit filenames or use your own instructions.

1. Install the desktop app in its final location. Hook commands contain the full path of its bundled CLI.
2. Sign in to Claude Code, Codex or Antigravity. For Antigravity, sign in to the same account in the app and in `agy`. After the first reply, check **Overview**. Click the menu bar or tray icon to reopen the panel.
3. In **Settings**, choose the client and open **Integrations**. Install the tool hook or terminal status line separately. Existing status lines are kept. Restart the client. In Codex, trust the new hook in `/hooks`.
4. Adjust the weekly thresholds. Defaults are Warning at 80%, Handoff at 85% and Stop at 90%. **Usage pacing** is off by default. Enable it to warn or stop when you exceed a cumulative daily target. Existing profiles keep their saved mode. Pause for 15 minutes, an hour or a day. Desktop notifications and launch at login are configurable.

Before moving or deleting the app, remove its integrations from Settings and disable launch at login. Local settings and history remain. Choose a single executable for each integration. A combined install checks both integrations before writing. If a custom status line is present, install only the hook.

## Desktop panel

Overview shows the windows reported by each provider or pool. A weekly-only plan has one rail. An unused five-hour window shows a dash instead of a reset time. A missing window is omitted. A valid cached reading may remain visible during a partial update.

**Settings → Reset times** switches between the default countdown and the local date and time. Hover over a reset value for the exact date and time. The overview grows to fit alerts up to the available screen height.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/alerts-dark.png">
  <img src="docs/screenshots/alerts-light.png" width="320" alt="Usage alerts showing a Fable stop, a five-hour handoff, a Codex threshold and a Gemini warning">
</picture>

**Reading alerts.** Amber marks warnings, purple marks handoff thresholds and red marks stop thresholds. In monitoring mode, **Handoff threshold** and **Stop threshold** describe usage alone. With a configured guard, **Fable · Stop** applies to matching Fable calls. Other models still follow their own limits and shared quotas. **Handoff due** means an installed hook can request a handoff for that window. A hard stop takes priority, so a simultaneous five-hour limit shows **Handoff threshold**. Turning off blocking leaves automatic handoffs available. Check Handoffs to see whether a summary was saved.

**Guard awaiting data** means blocking is enabled and the hook is installed, but Climit needs fresh weekly or model usage to enforce a stop. The switch stays on. Climit rechecks cached readings locally when a quota resets, a reading expires or a pause ends. The panel, tray and CLI truncate usage to one decimal place so 89.999% displays as 89.9% below a 90% stop.

The C fills with the highest fresh usage percentage across weekly, five-hour and available model quotas. For example, 55% weekly and 92% over five hours fills the C to 92%. Hover for weekly, five-hour and model readings. Windows shortens long tray tips. The horizontal line turns amber for a warning or handoff and red for a stop. The highest percentage and the most urgent guard decision can come from different windows. Only installed hooks can block new tool calls. Work already running may continue.

Choose a provider in Settings to limit the indicator to that client. The panel follows the system theme unless you select Light or Dark. On macOS, Remaining changes the number beside the icon. The C always represents usage.

Right-click the icon for quick actions. Escape closes a sheet, goes back or hides the panel. History separates Antigravity pools. Drop a project folder into **Handoffs** to narrow the list on macOS or native Windows. Use `climit handoff list --all` for JSON.

## CLI

Run `climit help` for commands. With no arguments the CLI shows detected clients. A damaged profile is reported separately. Use `climit json` for the same overview keyed by client, or specify a client to get one record. When multiple clients are present, commands that change settings require an explicit client. Examples assume the executable is on your PATH.

```sh
climit claude json
climit codex doctor
climit codex history
climit claude forecast
```

Use `install hook`, `install status` or `uninstall` after the product name to manage native integrations. The hook runs independently of the desktop process. It can block new tool calls. Text generation, work already underway and delayed reports can still consume tokens. Missing usage permits work to continue. For every provider, samples older than 30 minutes or missing timestamps cannot block work or trigger handoffs. A forced refresh reports failure with a nonzero exit code.

### Independent controls

Append a command to the client name. For example, `climit codex history` prints samples, while `climit codex history off` stops recording and keeps the existing file.

| Command | Effect |
| --- | --- |
| `off` / `on` | Disable or enable blocking. Warnings and handoff remain available. Neither command changes a pause. |
| `pause 30m` / `resume` | Temporarily suspend automatic hook actions. Monitoring continues. |
| `warnings off` | Silence agent warnings. |
| `notify off` | Silence desktop alerts. |
| `handoff off` | Skip automatic checkpoints and handoff prompts. Manual notes still work. |
| `pace off` / `pace warn` / `pace stop` | Turn usage pacing off (default), warn above the cumulative target or enforce it with the guard hook. |
| `pace slack N` | Add N percentage points to the pacing target (default 5). |

Warnings start only after positive usage, even if the gap exceeds the stop. Monitoring alone requires no hook. For automation, read `alert` for the threshold, `blocked` for the enforcement decision, `warning` for the hook warning level and `handoff_due` for the request threshold. A due request does not imply a saved summary. Use `handoff list` to check `ready`.

The JSON field `refresh` reports `updated`, `cached`, `local` (current rollout while a refresh is busy), `busy`, `absent` or `error`. A busy forced refresh fails explicitly. The current Codex rollout can update a decision during the 15-second cooldown for broader scans. Concurrent work and upstream delays can still cause overshoot.

Codex selects events by timestamp within a bounded file tail (64 KiB, extended to 4 MiB when either window is missing). A later line wins a timestamp tie. Partial events can use earlier observations from the same uninterrupted period of the plan in that log. A plan change ends that period even if the earlier plan later returns. Each window keeps its own observation time and reset. An older missing window outside the search range stays unknown. It does not fill a missing window from a different session log. An unreadable or malformed cache can be recovered when a usable measurement exists. A write failure reports a refresh error while the hook can still act on a fresh measurement in memory. A forced refresh can reuse fresh cached usage. It fails if only expired or stale windows remain.

Use `doctor` to investigate invalid settings. TOML syntax errors report the location when available and omit the source line. Unknown Climit settings stay on disk and are omitted from public configuration output. Hooks skip malformed optional history, notifications, warning or handoff settings for that invocation. An ambiguous guard configuration such as duplicate keys or an invalid stop threshold produces an error. Clients can handle hook errors differently. Climit leaves these files unchanged.

### Usage checks

Climit shares a Claude refresh lock and schedule across the desktop app, CLI and hooks for each profile. Automatic API checks normally wait 15 minutes while idle, 5 minutes after activity and 2 minutes within five percentage points of a weekly threshold or the five-hour handoff threshold. Activity comes from Climit hooks, status-line readings or a change in measured usage. A window reset can bring a check forward. Fresh status-line readings can defer an API call when they cover the known windows. Model-specific limits still need API readings.

After HTTP 429, the minimum wait grows from 5 to 10, 20, 30 and 60 minutes. A longer Retry-After takes precedence. Manual refresh respects this wait and reuses checks completed in the past 15 seconds. Other failures normally wait five minutes before an automatic retry. A cached error does not advance observation times or count as another request. A successful API check clears the error.

Select a provider and expand **Update details**. The next check time is the earliest scheduled check, subject to app activity and new readings. The CLI exposes the same information under `diagnostics` in JSON. Claude checks include login failures that sent no request. HTTP 429 responses are a subset of failures. Antigravity counts attempts to refresh via `agy`. Codex reads local files and has no API request counter. The counts cover this Climit profile only.

Claude updates the five-hour and weekly windows independently. A missing, expired or invalid window cannot replace a live reading. The API request start time and status-line receipt time are compared per window. If timestamps tie, the last accepted write wins. Without a client timestamp, two still-valid status-line readings can only be ordered by arrival.

Claude model limits require a fresh API sample and either a model in the hook or a matching native status-line reading. Climit skips model-specific enforcement when the model is unknown. When the hook omits the model or supplies null, Climit can use the matching session’s status line for up to 30 minutes. A blank display name falls back to the model ID. An explicit empty model in the status line clears the saved selection. An omitted status-line field leaves the selection alone. An explicit blank or malformed hook model means unknown. An aggregate reading cannot renew old model measurements. A valid weekly measurement can still stop work.

Usage pacing uses a cumulative fraction of the full seven-day allowance. Day one starts seven days before the reported reset. Each elapsed 24-hour boundary adds one seventh, plus the configured slack in percentage points. The weekly stop is checked independently. Forecasts assume a seven-day window.

## Work continuity

Run `climit handoff` to capture a technical checkpoint and print a summary prompt. This works even when automatic handoffs are off. Climit keeps records separate by project, worktree and session. Automatic snapshots omit file contents and transcripts.

See [Handoff and events](docs/handoff.md) for portable exports, optional templates, scripts and limitations. The [project principles](AGENTS.md) guide contributions.

### Keep handoffs across updates

Beta and stable builds use the same local store. Replacing the app or reinstalling it under the same user account keeps your records as long as you keep that folder. There is no cloud copy. **Handoffs → Open handoff folder** (the folder icon next to Refresh) opens the entire store, including projects hidden by filters.

| Profile | Default folder |
| --- | --- |
| macOS or Linux | `~/.climit/handoffs` |
| Windows | `%USERPROFILE%\.climit\handoffs` |
| WSL 2 | `~/.climit/handoffs` inside the selected distribution |

`CLIMIT_HOME` replaces the `.climit` base. A configured [handoff.output_dir](docs/handoff.md#storage) takes precedence. Back up each profile separately, especially before removing a WSL distribution. Keep the store outside the installation directory.

1. Finish any pending summaries, close clients that can write handoffs and quit Climit.
2. Copy the whole handoff folder, including hidden files, to a private backup. Preserve the directory structure. If you use custom paths, keep a separate copy of the base folder's `config.json` if present. Notes and project paths may be sensitive.
3. To restore, keep a separate copy of any newer records first. Restore the folder to its original location without overwriting newer files. Reapply custom paths if needed. Open **Handoffs** or run `climit handoff list --all` and check a saved summary. Moving a project changes its project-specific lookup, but the global journal still lists the old path.

## Google Antigravity

The native Rust CLI and desktop app read `agy usage --json` using your existing CLI login. Tested with agy 1.5.30 on macOS. The desktop app checks `~/.local/bin` and PATH. Set `CLIMIT_AGY_BIN` to an absolute executable path if needed.

```sh
climit agy
climit antigravity json
climit agy refresh
climit agy doctor
climit agy history
climit agy forecast
```

On Google AI Pro, Gemini and Claude/GPT have separate weekly and five-hour pools. Climit shows **used** percentages, calculated from Google's remaining fractions. Overview and JSON expose both groups. The top-level JSON summary uses the pool with the highest weekly usage. The tray compares both windows across both pools. History and forecasts are keyed by pool. Count-based balances remain in JSON under `groups[].buckets`. Missing reset times disable usage pacing and forecasts for that window.

Both pools share Antigravity settings, independent from Anthropic and OpenAI subscriptions. `climit agy install hook` adds a named entry to `~/.gemini/config/hooks.json` for both Antigravity App and CLI. `PreInvocation` checks the current model before generation. Gemini and Orchestrator use the Gemini pool, Claude and GPT use the third-party pool. Only complete model name tokens identify a pool. Conflicting model families or conflicting percentage buckets are treated as unknown. Disabled buckets and raw counts do not select a pool, even when the group name matches. An empty group list fails a forced refresh. Unknown models, failed refreshes and stale usage cannot stop a turn. Inspect the result with `/hooks` in agy. See [Google's hooks documentation](https://antigravity.google/docs/hooks/).

`climit agy install status` adds an optional [CLI status line](https://antigravity.google/docs/cli/statusline/) under the built-in one. Existing custom commands are kept. Use `climit agy uninstall` to remove matching native entries. Restart both clients after changing hooks.

Only the CLI account is visible to Climit. Using a different account in the app would apply the wrong quota. Normal checks are cached for three minutes. A cold check can wait up to eight seconds for agy. Climit stores normalized quota data, settings and per-group history under `~/.gemini/climit`. `CLIMIT_GEMINI_HOME` overrides Climit's file paths for testing, not the account used by agy.

## Data and privacy

- Claude usage comes from the status line and the Anthropic OAuth usage endpoint. The Rust client reads Claude Code credentials from the macOS Keychain or the client credentials file. It sends the access token only to Anthropic. A valid login and a compatible subscription are required.
- Codex usage comes from local session logs. A hook can use a fresh quota event from the current session. General scans keep the five most recently modified rollout paths and compare quota timestamps near the ends of those files. It does not send conversations to a server.
- With history enabled, Claude and Antigravity store check times and outcomes in a local `checks.json` beside `refresh.json`. Counts cover the last 24 hours. Old entries drop out on the next recorded check. No response bodies, prompts or credentials are recorded. The per-provider `history off` command stops new entries without deleting existing data.
- Settings and hourly usage history are stored under `~/.claude/usage-guard` and `~/.codex/climit`. The desktop app, explicit refresh and history commands record up to 30 days of samples. Hooks, status and JSON skip history I/O. Each entry contains the sample time, percentage and reset time. The projection extrapolates the average since reset after one hour. Values above 100% indicate a likely early limit.
- Alternative profiles use `CLAUDE_CONFIG_DIR` and `CODEX_HOME` in the environment of the running process. Use absolute profile paths outside Git worktrees. Desktop clients and hooks must use the same profile. A single profile represents a single account. Keep separate accounts in separate profiles.
- Integration edits check target directories before creating backups. Keep integration targets outside Git worktrees and avoid symlinks and junctions for these directories. Integration edits back up existing JSON and TOML files beside the originals. Those backups may include private settings. Ambiguous JSON keys or numeric spellings that cannot be reproduced safely cause the edit to fail before any client settings are written. A corrupt usage cache can be replaced when a new sample is available. The original is saved as `usage.json.bad-*`. Settings are never reset by cache recovery.
- Hourly samples expire after 30 days when history is next processed. Handoff notes, integration backups and session metadata have no automatic deletion timer. See [local cleanup](docs/handoff.md#storage).

## Development

```sh
cargo test --locked
cargo fmt --check
npm run build
cargo clippy --features desktop --all-targets -- -D warnings
sh tests/run.sh
TEST_SHELL=dash dash tests/run.sh
shellcheck install.sh install-cli.sh tests/run.sh
```

For the packaged macOS smoke test, quit Climit first and run `node tests/smoke.mjs target/release/bundle/macos/Climit.app/Contents/MacOS/climit-desktop`. The test uses temporary profiles, runs the installed CLI hook against fake data and checks the webview with valid and damaged integration settings. Windows CI runs it from a disposable NSIS installation, including a reinstall at the same path.

When reporting an issue, include the OS, client and Climit versions, and a minimal example with synthetic data. Keep credentials, backups, logs, project paths and personal notes private. Report sensitive issues privately to the maintainer.

[MIT license](LICENSE)

Climit is independent of the providers it supports. See [Third-party notices](THIRD_PARTY_NOTICES.md).
