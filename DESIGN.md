# Climit · System

This is the visual target for 1.0.0. The HTML prototype uses synthetic data. Its scenario controls, thresholds and illustrative OS chrome belong to the preview only. The Rust core owns quota decisions, freshness, rearming, session identity and local storage. Use its typed state to render the desktop app.

## Window and navigation

- Open one compact panel from the macOS menu bar or Windows tray. Anchor it to the active display's work area and keep a small edge margin. Avoid a persistent Dock or taskbar window.
- A primary click toggles visibility. Reopen on Overview, retaining the actual preferences and ongoing pauses. Close on an outside click. Do not lose the panel when interacting with its own menus or dialogs. No pinning in 1.0.
- Right-click opens quick actions for Overview, History, Handoffs, Pause guard, Settings and Quit. Hide and Quit are distinct. Closing the window must not disable hooks.
- Escape dismisses the top sheet, then returns one level at a time and finally hides the panel. Return focus to the initiating control. Support Tab, Shift+Tab, Enter, Space and arrow navigation in menus. Give icon buttons accessible names, visible focus and short tooltips.
- Keep the title on Overview. Internal headers use a back arrow, the section or provider name and optional meaningful context such as a date range. Omit repeated branding.
- Show a short welcome when no clients are available. Let people monitor without installing hooks. Integration switches require an explicit choice per provider. Keep all profiles accessible through Settings.

## Geometry

Use logical pixels. The nominal width is 340, with 21 side padding, 20 corner radius, 51 header height and 51 footer height including 8 extra pixels below the controls. Use 1-pixel separators, a restrained shadow and one continuous surface. A provider with two readings takes 111 pixels. Antigravity uses a single 224-pixel section with separate Gemini and Claude / GPT readings. Both pools share one preferences page.

The reference overview heights are 213 for Claude alone, 324 with Codex, and 548 with all three clients. Measure visible content, including errors, font scaling and the actual providers. Shrink short pages. If the panel exceeds available height, scroll the body and keep navigation reachable. A sheet may temporarily expand a short panel. Never hide a provider because one reading failed.

## Appearance

Default to System. Light and Dark override the panel independently. Follow changes to the OS appearance while System is selected. Use the actual menu bar or taskbar background to choose the tray foreground. Use the system UI font, tabular numerals, 15/600 for headers, 14/600 for provider names, 13 for controls, 12 for usage and 11.5–12 for secondary text. Support system scaling and increased contrast.

| Token | Light | Dark |
| --- | --- | --- |
| Panel | #FFFFFF to #F9FBFE | #303237 to #26292F |
| Primary | #212328 | #F3F4F6 |
| Secondary | #696E76 | #B1B8C2 |
| Divider | #E7E8EB | #45484F |
| Track | #E5E8EC | #494E57 |
| Action | #1476E9 | #69AFFF |
| Claude Code | #D37752 | #F1946C |
| Codex | #4779BC | #79ADFB |
| Antigravity | #716BCD | #A398FF |
| Tray warning | #C57400 | #FFBD49 |
| Tray stop | #DC302F | #FF746F |

Preserve provider icons and align names to an 18-pixel icon. Use a five-pixel rounded usage rail, a percentage and a reset time per reported window. Collapse absent windows independently per pool. Status labels accompany color. Name the affected window or model. Show the most urgent alert in the footer and open the full list from the alert count. Default to a reset countdown with an option for local date and time. On a stop, describe what the hook can block. Running work may continue.

## B2 identity

The app icon is graphite across both themes. Use the unrotated C, two rounded arc ends and six scale marks. On a 100-unit canvas, the radius is 26.3 around (48, 50). The two arc spans are 39–221 and 297–321 degrees clockwise from the positive horizontal axis. Stroke widths are 4.25 for the arcs, 1.95 for the ticks and 3.35 for the horizontal line from (55, 50) to (78, 50). Tick angles run from 234 to 284 degrees in 10-degree steps. Major ticks are longer. Fade toward the right.

Use a separate transparent glyph at 18 pixels on macOS and 16 in the Windows tray. Simplify to two ticks. Fill the C clockwise from its lower right tip according to used quota. Dim the unused remainder. Only the horizontal line changes color for a warning or stop. Keep it neutral otherwise. Provide the provider, percentage and state in the accessible label and tooltip. Unknown usage must remain distinguishable from zero. The menu bar may also show percentage text. Keep the Windows tray compact.

## States and actions

- Keep monitoring, enforcement and handoff independent. The preview illustrates warning at 80%, handoff at 85% and stop at 90%. Read real thresholds from each profile. The demo slider is never a policy implementation.
- A pause names the affected provider and offers 15 minutes, one hour or 24 hours. Monitoring continues. Show the end time and Resume. Changing the guard toggle must not implicitly resume a pause.
- On first load use dashes. During refresh retain known readings and indicate progress. Mark stale values and their age. On failure offer a scoped retry. For authentication, direct people to the client. Never collect credentials.
- Show concise, redacted configuration diagnostics. Disable unsafe edits when state is unknown, preserve foreign settings and allow rechecking. Keep other providers available.
- History shows 30 days, per-pool selection where relevant, and a forecast only when supported. Explain missing samples. Never fabricate zeros.
- Open Handoffs on the local cross-project journal. Filter by worktree or provider, search by project, branch or session, and resolve each record against its original worktree and ID. Keep sessions separate. Distinguish technical snapshots, requests awaiting a summary and saved Markdown. Show Copy summary only for a saved summary. Confirm success after the clipboard write. On failure, provide selectable text. Never send text or start an agent from this action.
- Truncate long names only in the overview. Provide full text on hover and via an accessible details view. Allow selection and wrapping in details.
- Use native notifications for actionable changes when enabled. The preview illustrates possible messages. Actual delivery depends on the client and OS.

## Motion and feedback

Use subtle hover and press feedback around 120 ms, a 150 ms fade with up to 4 pixels of movement for navigation, and roughly 320 ms to update rails. Never loop a quota animation while idle. Show a spinner only while busy, a text indication independent of motion, tooltips after about 480 ms, and transient action feedback for about two seconds. Honor system Reduce Motion by skipping transitions and rotation while retaining text, focus and state changes.

## Acceptance

Check the light and dark panel against both system bar colors, reduced motion, keyboard navigation, one to three clients, delayed refresh, offline and signed-out states, invalid settings, empty history, long names and independent handoff sessions. Before shipping, test native positioning, focus, multi-display scaling, notifications, tray contrast and clipboard behavior on both macOS and Windows. A browser mockup alone cannot establish those results.
