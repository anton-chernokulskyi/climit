# Handing off a task

The native Rust CLI can pass work between providers without a service, additional model calls or an orchestrator plugin.

## Find a handoff

Open **Handoffs** in the panel for a chronological journal across local worktrees. Use the project and provider filters or search by path, branch, session fingerprint or record ID. A session can have several records. A short fingerprint identifies the session in the list. Open a row for its full path and ID. **Summary requested** means Climit recorded a request without a readable summary. **Snapshot only** has technical information. **Copy summary** copies only saved Markdown. **Show in Finder** or **Show in Explorer** opens the local record folder.

Run `climit handoff list --all` from any directory for a compact JSON array. Use `climit codex handoff list --all` to select one provider. The list excludes summary text and changed paths. The core validates local Markdown for the ready flag. The panel loads text on selection. A renamed or removed project keeps its original path in the journal. Project-specific list, show, save and export commands stay scoped to the current worktree.

## Try it manually

Run from the working directory. Manual handoffs work without a running desktop app, usage data or installed hooks.

```sh
climit checkpoint
climit handoff
climit handoff list
```

A checkpoint captures technical metadata and prints JSON. Manual captures omit client attribution unless you name a provider, as in `climit codex checkpoint`. A manual handoff also prints an instruction you can give to your current agent. Follow existing project conventions. If the agent cannot write outside the workspace, ask for the summary in chat. You can save the Markdown yourself using stdin.

```sh
climit handoff save ID < my-notes.md
climit handoff show ID
climit handoff export ID > HANDOFF.md
```

Replace ID with the identifier from the prompt or list. The export command writes to stdout. Only the explicit shell redirection creates HANDOFF.md. Review the document for sensitive information before sharing it. Ask the next agent to verify the current branch and working tree, check which tasks are still active and resume the next unfinished step.

Records belong to a canonical Git worktree root, or the current directory outside Git. Different worktrees have different stores. Switching branches within a worktree keeps the list, with the branch recorded on each snapshot. There is no implicit latest record selection or merging. The list includes separate session fingerprints where the client supplies identifiers. The hook hashes the worktree and session ID, conversation ID or transcript path together with the supplied agent ID. A parent and its children share the profile budget while each receives its own request. Renaming a worktree changes its local lookup key. Supply a working directory when multiple workspaces are open. An orchestrator can supply a fallback through `CLIMIT_SESSION_ID`. With no identity, each hook is independent and repeated calls may repeat the prompt. Anonymous calls have no reset ledger.

## Automatic mode

Install the native guard for your client. A provider hook observes thresholds when the agent works. Polling the tray or running a status command does not create handoffs.

| Default | Behavior |
| --- | --- |
| Weekly 80% | Warn the agent and save a technical checkpoint. |
| Weekly 85% | Ask the current agent for a handoff, once per session and quota window. |
| Weekly 90% | Enforce the stop and attempt a technical checkpoint even if an earlier stage was skipped. |
| Five-hour 90% | Request a handoff. This threshold alone does not stop work. |
| Daily budget in stop mode | Request a handoff five points before the daily allowance including slack, if it is lower than the weekly stop. |

Weekly thresholds use the applicable model or quota pool. Hard stops have priority. The agent may finish before a hook fires, ignore an instruction or lack write access. Climit never spends the reserve to generate missing text. A technical snapshot is useful for recovery, but cannot explain intent. In the list, `ready` means the summary is a readable, regular UTF-8 file of at most 128 KiB with non-whitespace content. It says nothing about content quality.

Default warning and handoff gaps are 10 and 5 percentage points below the stop. Explicit existing settings survive. Warnings and handoff requests can arrive together. A storage error leaves ordinary warnings and hard stops available. Use the desktop toggle or the native CLI suffixes `handoff off`, `handoff on` and `handoff gap N` after the product name. Turning the guard off disables enforcement. Warnings and automatic handoff have their own switches. Pause temporarily suspends automatic hook actions. Manual commands remain available.

Product settings accept a nested object such as `"handoff": {"enabled": true, "gap": 5, "five_hour_at": 90}`. Set `five_hour_at` to 0 to disable the short window trigger.

## Optional user extensions

Climit looks for a user-owned file named `config.json` under `~/.climit`. The absolute environment variable `CLIMIT_HOME` overrides that directory. Keep it outside repositories. No per-project configuration is discovered. The file is optional.

```json
{
  "handoff": {
    "prompt_file": "~/Documents/my-handoff-prompt.md",
    "output_dir": "~/.climit/handoffs",
    "include_paths": false
  },
  "events": {
    "on_warning": "~/.local/bin/budget-warning",
    "on_handoff": "~/.local/bin/prepare-context",
    "on_stop": "~/.local/bin/budget-stop"
  }
}
```

Every key is optional. A nonempty UTF-8 prompt file up to 8 KiB replaces the entire default instruction. Optional placeholders `{id}` and `{summary_path}` expand to the new record ID and Markdown destination. A missing or invalid file uses the default. Use `warnings off` to omit the separate warning from hook output. Only configure trusted executables. Climit starts each directly with no arguments, in the user configuration directory, with normal user permissions and inherited environment. The executable receives the event name in `CLIMIT_EVENT` and JSON on stdin. The payload includes the provider, hashed session, project path, trigger and usage. Automatic snapshots add an ID, branch, commit and destination. Changed filenames are included by default. The example disables that list. The worktree path remains part of the record. Treat all input as data. Event output is discarded. The timeout for each direct child is 400 ms. Avoid long-running work.

An event handler can pass the JSON to a local orchestrator. To supply Markdown, use the record ID with `handoff save ID` from the same project. Prefer `handoff save` for validated writes. Check `handoff export` before passing the result to another agent. If the timestamp in a snapshot is damaged, export keeps the summary and marks the capture time as unknown. Manual commands never run event handlers.

Delivery is best effort. A hard stop skips the prompt and has its own response even if the ledger or callback fails. The optional worker has 1.2 seconds at a stop. A single ledger keeps warnings, prompts and stops distinct per quota pool. Simultaneous handoff thresholds share one prompt. Among newly triggered windows the first in policy order (weekly or model, daily, five-hour) supplies the reason and reset for both the snapshot and the handoff event. Suppressing a prompt during a stop does not rearm the threshold. While the recorded reset is still in the future, corrections within two seconds of the original delivery’s reset count as rounding for duplicate suppression. This never changes the quota deadline or the stop decision. Without a reset timestamp a new observed crossing can trigger another prompt after usage returns below threshold. A fresh low five-hour reading can rearm its own prompt even without a weekly reading. Paused, missing or stale readings do not rearm it. No reset timer or delivery service runs.

## Storage

The default store is `~/.climit/handoffs/<project-hash>/<record-id>/`. Each record has a snapshot.json and may have a summary.md. Git metadata is best effort. The snapshot does not contain diffs, file contents, prompts or raw tool inputs. Paths and user-written notes can still be sensitive. Files stay local until you copy them. Remove unwanted records manually. The CLI refuses to overwrite an existing summary.

Keep the output directory outside Git worktrees. Use ordinary directories for internal project and record folders. For a deliberate export to a repository, redirect the Markdown output yourself.

Uninstall keeps notes and history. After closing clients, you can archive or remove individual record folders. Keep records with unsaved summaries if an agent is still working. The hidden `.events-*` files suppress duplicates, so deleting them can repeat prompts. Old `model-*` files under the client data directory describe session model selection. Remove obsolete ones only after their sessions end. Review backups and quarantined caches locally before removing them.
