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
const events = ["stop", "pacestop", "handoff", "warn"];
const priority = [...events, "stale", "pace", "paused", "off"];

export function status(sample) {
  const groups = pools(sample);
  return priority.find((key) => groups.some((g) => g?.state === key));
}

// Keep provider failures local, including failures in a sibling quota pool.
export function guardEvent(data, visible) {
  const clients = visible.map((id) => ({ id, state: status(data[id]) }));
  for (const state of events) {
    const event = clients.find((client) => client.state === state);
    if (event) return event;
  }
}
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

export function readingTime(seconds, now = Date.now() / 1000) {
  if (!seconds || !Number.isFinite(+new Date(seconds * 1000))) return "—";
  const minutes = Math.floor((now - seconds) / 60);
  if (minutes < 1) return "Just now";
  if (minutes < 60) return minutes + " min ago";
  if (minutes < 1440) {
    const rest = minutes % 60;
    return Math.floor(minutes / 60) + " h" + (rest ? " " + rest + " min" : "") + " ago";
  }
  return timestamp(seconds, now);
}

export function timestamp(seconds, now = Date.now() / 1000) {
  const d = new Date(seconds * 1000);
  if (!seconds || !Number.isFinite(+d)) return "—";
  return d.toLocaleString(undefined, {
    day: "numeric", month: "short",
    year: d.getFullYear() === new Date(now * 1000).getFullYear() ? undefined : "numeric",
    hour: "2-digit", minute: "2-digit", hourCycle: "h23",
  });
}
