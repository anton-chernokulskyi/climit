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
// Never round up across an integer threshold (including 100%).
export function usagePct(n) {
  if (!Number.isFinite(n)) return "—";
  if (n > 0 && n < 0.1) return "<0.1%";
  return Math.floor(n * 10) / 10 + "%";
}

export function remaining(end, now = Date.now() / 1000) {
  if (!Number.isFinite(end) || end <= now) return "—";
  const minutes = Math.floor((end - now) / 60);
  if (!minutes) return "<1m";
  if (minutes < 60) return minutes + "m";
  const hours = Math.floor(minutes / 60);
  const rest = hours >= 24 ? hours % 24 : minutes % 60;
  return hours >= 24
    ? Math.floor(hours / 24) + "d" + (rest ? " " + rest + "h" : "")
    : hours + "h" + (rest ? " " + rest + "m" : "");
}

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
const priority = ["stop", "pacestop", "handoff", "warn", "pace"];

export function alertsFor(s, groups = pools(s)) {
  const result = [];
  for (const g of groups) {
    if (!g || s?.paused_until || g.alert === "stale" || ["stale", "paused"].includes(g.state)) continue;
    const pool = g.id ? poolName(g) : "";
    const add = (state, source, value, key) => {
      if (!priority.includes(state)) return;
      const active = state === "handoff"
        ? s.installed?.hook === true && !g.blocked && g.handoffs?.some((h) => h.pool === key)
        : guarded(s) && (g.blocked || key === "model");
      const label = ({
        stop: active ? "Stop" : "Stop threshold",
        pacestop: active ? "Pacing stop" : "Pace threshold",
        handoff: active ? "Handoff due" : "Handoff threshold",
      })[state] || states[state];
      result.push({ state, pool, source, label, value, active });
    };
    const before = result.length;
    for (const [source, w, key] of [["Weekly", g.week, "weekly"], ["5h", g.five_hour, "five_hour"],
      ...(g.models || []).map((m) => [m.name, m, "model"])]) {
      if (w?.signal) add(w.signal, source, w.used_percentage, key);
      if (w?.signal === "stop" && s.installed?.hook && !g.blocked &&
          g.handoffs?.some((h) => h.pool === key)) {
        add("handoff", source, w.used_percentage, key);
      }
    }
    if (g.state === "pace" || g.state === "pacestop" ||
      g.handoffs?.some((h) => h.pool === "daily")) {
      add(g.handoffs?.some((h) => h.pool === "daily") ? "handoff" : g.state, "Daily", g.week?.used_percentage, "daily");
    } else if (before === result.length && !(g.state === "warn" && s.settings?.warnings === false)) {
      // Older WSL clients supply only the aggregate state.
      add(g.state, g.trigger === "five_hour" ? "5h" : "Weekly", undefined, g.trigger);
    }
  }
  return result.sort(byPriority);
}
function byPriority(a, b) {
  return priority.indexOf(a.state) - priority.indexOf(b.state);
}
export function guardEvents(data, visible) {
  return visible.flatMap((id) => alertsFor(data[id]).map((event) => ({ ...event, id }))).sort(byPriority);
}

export function status(sample) {
  return ["stale", "paused", "off"].find((key) => pools(sample).some((g) => g?.state === key));
}

// A saved preference alone cannot intercept a tool call. Pausing keeps the switch on.
export const guarded = (s) => s?.installed?.hook === true && s.settings?.enabled === true;

export const hasUsage = (g) => Boolean(g?.week || g?.five_hour || g?.models?.length);

export function waitingForUsage(s) {
  return guarded(s) && !s.paused_until && !pools(s).some((g) =>
    g?.state !== "stale" && g?.alert !== "stale" && (g?.week || g?.models?.length));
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
  if (!pools(s).some(hasUsage)) return "No usage yet";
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
