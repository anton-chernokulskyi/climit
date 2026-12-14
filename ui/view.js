import claude from "./claude.svg";
import codex from "./codex.svg";
import antigravity from "./antigravity.svg";

export const logos = { claude, codex, antigravity };
export const names = {
  claude: "Claude Code",
  codex: "Codex",
  antigravity: "Antigravity",
};
export const clients = Object.keys(names);
export const pct = (n) => (Number.isFinite(n) ? Math.round(n) + "%" : "—");
export const when = (seconds, week = false) => {
  const d = new Date(seconds * 1000);
  return seconds && Number.isFinite(+d)
    ? d.toLocaleString(undefined, {
        weekday: week ? "short" : undefined,
        hour: "2-digit",
        minute: "2-digit",
        hourCycle: "h23",
      })
    : "—";
};
export const poolName = (g) =>
  ({ gemini: "Gemini", "3p": "Claude / GPT" })[g?.id] || g?.name || "Usage";
export function pools(s) {
  const groups = s?.groups?.filter((g) => g.id || g.week || g.five_hour);
  return groups?.length ? groups : s?.groups ? [{ ...s, name: "Usage" }] : [s];
}
export const states = {
  stop: "Weekly stop",
  pacestop: "Pacing stop",
  handoff: "Handoff due",
  warn: "Near limit",
  pace: "Ahead of pace",
  paused: "Paused",
  off: "Guard off",
  stale: "Outdated",
};
export const priority = [
  "stop",
  "pacestop",
  "stale",
  "handoff",
  "warn",
  "pace",
  "paused",
  "off",
];
export const status = (s) =>
  priority.find((key) => pools(s).some((g) => g?.state === key));
export function problem(s) {
  if (!s?.settings) return "Check settings";
  if (s.installed?.errors?.hook || s.installed?.errors?.status)
    return "Check integration";
  if (s.retry_at) return "Rate limited";
  if (s.error)
    return /\b401\b|\b403\b|sign in|login|credential|authenticat/i.test(s.error)
      ? "Sign in required"
      : "Update failed";
  if (!pools(s).some((g) => g.week || g.five_hour)) return "No usage yet";
  return "";
}
