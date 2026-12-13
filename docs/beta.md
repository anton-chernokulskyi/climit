# Climit Beta 1 checklist

Try these during a normal week. Skip integrations you do not use. Keep the same app path throughout the test.

- [ ] Verify the signed download. Confirm the app and bundled CLI report 1.0.0-beta.1. Check that the panel opens on the clicked display and follows the selected theme.
- [ ] Compare usage and resets with each client's own readings. Check the tray indicator when only a weekly window is available.
- [ ] Run two sessions in different projects or worktrees. Check that each handoff stays with the correct session and that saved summaries are distinguishable from automatic snapshots.
- [ ] For hooks you choose to enable, restart the client and check its hook list. Observe warnings and stops if they occur naturally. Avoid spending quota just to reach a threshold.
- [ ] After sleep, reconnection and a quota reset, check freshness and recovery. Look for unexpected CPU or memory use while idle.
- [ ] If switching installs, disable the integrations first. Confirm unrelated hooks, notes and settings survive.

When reporting an issue, include the OS, client, Climit version, steps, expected behavior and actual behavior. Omit private paths, credentials, transcripts and handoff contents.
