# Working on Climit

Climit is a lightweight, local-first utility for monitoring AI subscription usage,
guarding budgets and preserving work across agents. Fit the user's workflow.
Before adding a feature, ask whether someone can ignore it and keep using the rest.

## Product boundaries

- Make the defaults useful without configuration. Keep monitoring, enforcement,
  handoff and the desktop UI independently usable. Keep advanced options out
  of the main interface unless they solve a common problem.
- Support direct clients and any orchestrator. Isolate provider-specific payloads
  in adapters. Never require a particular orchestrator, task hierarchy, MCP server,
  background service, AI API key or Climit account.
- Respect project instructions and existing summary formats. Offer a fallback
  template. Never rewrite a user's instructions, create files in a working tree,
  commit changes, launch another agent or switch providers automatically.
- Integrate by explicit user choice. Preserve foreign hooks, settings, comments
  and unknown fields. Remove only entries owned by Climit. Make uninstall safe
  for someone who wants to keep their projects and exported notes.
- Use Markdown for people, JSON and standard streams for programs. Keep data
  portable and local. No telemetry. Never collect transcripts, secret values,
  private reasoning or file contents in automatic snapshots.
- Distinguish projects, worktrees and sessions. Never merge unrelated agents by
  guessing their relationship. Keep technical snapshots distinct from summaries
  actually written by an agent or a person.
- Run custom actions only when explicitly configured by the user. Never discover
  executable actions from a checkout or trust agent-supplied commands. Bound
  execution time and keep hook stdout reserved for provider responses.
- Fail independently. A failed integration, script, history write or handoff
  must not suppress a hard stop or break other providers. Never initiate model
  calls to complete a handoff. Enforce at the next available hook. Concurrent
  work and delayed measurements can still consume the reserve.
  Keep optional features cheap. Prefer existing dependencies and small modules.

## Development

- Keep one implementation in the Rust core. CLI, desktop and provider hooks
  consume the same decisions. Shell scripts only bootstrap or test the CLI.
- Validate settings and normalize usage at the provider boundary. Keep quota
  windows, decisions and delivery state typed. Decide the response before
  optional I/O and bound the work of callbacks. Test both false stops and
  missed stops with the process exit code and provider response. Keep each
  window’s observation time and reset. Deliver typed decisions directly.
  Presentation state must never determine whether a threshold rearmed.
- Climit owns quota policy. The user owns the workflow. Each optional feature
  must be ignorable, replaceable and able to fail without breaking the rest.
  Use explicit client selection when ambiguous. Never guess a session identity.
  Keep migration explicit and separate uninstall from data deletion.
- Preserve the approved light-first System design, system/light/dark modes and
  compact menu bar / tray workflow. Avoid unrelated redesigns.
- Test with isolated temporary profiles, fake usage, independent sessions and
  foreign settings. Do not change live hooks or spend account quota in tests
  without an explicit request for live integration testing.
- Run cargo fmt --check and cargo test --locked. For desktop changes run
  npm run build and cargo clippy --locked --features desktop --all-targets -- -D warnings.
  For shell changes run sh tests/run.sh, TEST_SHELL=dash dash tests/run.sh and ShellCheck.
- Record completed user-facing changes under `## Unreleased` in CHANGELOG.md.
  Keep plans out of release notes. Leave the version unchanged until release preparation.
- Report what was tested and where. Distinguish cross-compilation checks from
  actual runtime tests. Keep release versions consistent across artifacts.
