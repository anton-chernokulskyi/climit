# Moving from the shell preview to Climit 1.0.0

The Rust CLI now handles monitoring, hooks, status lines and handoffs. The shell installer only builds and copies the CLI from a local checkout. It never edits shell startup files, downloads an updater or registers hooks.

**Keep the old scripts in place until the switch is verified.** The old uninstaller removes shared usage data. Skip that command when migrating. Back up your client settings before switching. The native CLI also creates local backups of files it edits.

## Choose a stable executable

Use the CLI inside the installed desktop app if you also use the desktop controls. For a CLI-only setup, build with Cargo or run `sh install.sh` from the checkout. The installer refuses to overwrite an existing executable or symbolic link. Set `CLIMIT_BIN_DIR` to an absolute directory to install alongside the preview. Use an absolute path for the new CLI during migration.

```sh
type -a climit
CLI=/Applications/Climit.app/Contents/MacOS/climit
"$CLI" version
"$CLI" claude doctor
"$CLI" codex doctor
```

Ensure the reported roots match the profiles you want to migrate. Use the same profile environment variables as your clients. A preview script can report the same version as the Rust CLI.

## Switch each client you use

```sh
"$CLI" claude migrate
"$CLI" codex migrate
```

Use the optional suffix `hook` or `status` to switch just that integration. Migrate only recognizes the original command path and entry structure. It leaves absent integrations disabled. For Codex, an existing status line must also have the preview's ownership comment. Review modified entries manually. Repeating the migration is safe. Antigravity has always used the native implementation.

The new Claude terminal line is compact. If you retain the preview status line, only aggregate quotas are reliable. The Rust hook does not read the shell preview's session model files. Migrate the Claude status line too for model-specific limits when the hook omits the model. Both versions use the same local settings and usage files. Explicit thresholds survive, including a five-point warning gap. Review automatic handoff, which defaults to five points before the stop.

Restart the clients. Check the hook list in Codex and trust the new command if appropriate. Run the new CLI's `doctor` again. The old command on PATH may still resolve to a script. If so, point your PATH at the native directory or replace only the verified preview symlink. Climit never rewrites an existing link.

## Disconnect or upgrade

Use the same executable and profile to run `uninstall` after the client name before moving the binary. This removes matching integrations. Settings, history, backups and exported notes remain. Remove the app or standalone executable separately. For an upgrade in place, keep the same executable path. No migration is needed between native builds.

## Changes since the native preview

The optional settings-command filter, reset callback and Markdown command generator have been retired. Existing `protect`, `events.on_reset` and `handoff.command` keys are ignored. Use a user-supplied prompt or an `on_handoff` event and Markdown on stdin. Reinstall the Antigravity hook from the same executable to remove its old tool-use handler. Only the exact preview entry is upgraded. New session fingerprints can produce a fresh warning for a session active during the upgrade.

For a standalone CLI upgrade, build to a separate directory, verify the version, quit clients, and replace only your verified CLI executable at its original path. If changing paths, disconnect integrations using the old executable first.

## Guard and pause

The native guard switch preserves an existing pause. Use `resume` to end it early.
The latest status-line model is scoped to the session and expires after 30 minutes.
If a settings file contains malformed tool hook entries, review the reported entry
before installing or removing hooks. Climit keeps the original file unchanged.
