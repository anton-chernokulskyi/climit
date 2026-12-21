# Climit Beta 5 checklist

Try these during a normal week. Skip integrations you do not use. Keep the same app path throughout the test.

- [ ] Verify the signed download. Confirm the app and bundled CLI report 1.0.0-beta.5. Check that the panel opens on the clicked display and follows the selected theme.
- [ ] Open the handoff folder from the toolbar and verify that summaries from Beta 3 and Beta 4 are readable.
- [ ] Compare any Claude Code model limits with the shared weekly quota. Open the alert count and check that each alert names the right model or window.
- [ ] Switch reset times between the countdown and local time. Verify that expired alerts clear without a manual refresh.
- [ ] Turn off Automatic handoff and check that Warning and Stop remain adjustable. Restore your original setting.
- [ ] Check Update details and verify that provider errors leave guard controls available.
- [ ] Preview the default and custom prompts in Settings → Handoff. Check that existing handoffs remain intact.
- [ ] Check that new profiles start with Usage pacing off and saved pacing modes survive an upgrade.
- [ ] Open Weekly guard from provider details. Move each slider independently and check the markers on the usage bars. Change a limit several times in quick succession. Check that switches stay steady and the final percentage persists after reopening the panel.
- [ ] On Windows with WSL, [connect a distribution](../README.md#windows-tray-with-wsl-2), reopen the app, check the selected profile and switch back to Windows. Confirm the histories and hooks remain separate.
- [ ] Compare usage and resets with each client's own readings. Check the tray indicator when only a weekly window is available.
- [ ] Run two sessions in different projects or worktrees. Check that each handoff stays with the correct session and that saved summaries are distinguishable from automatic snapshots.
- [ ] For hooks you choose to enable, restart the client and check its hook list. Observe warnings and stops if they occur naturally. Avoid spending quota just to reach a threshold.
- [ ] After sleep, reconnection and a quota reset, check freshness and recovery. Look for unexpected CPU or memory use while idle.
- [ ] If switching installs, disable the integrations first. Confirm unrelated hooks, notes and settings survive.

When reporting an issue, include the OS, client, Climit version, steps, expected behavior and actual behavior. Omit private paths, credentials, transcripts and handoff contents.
