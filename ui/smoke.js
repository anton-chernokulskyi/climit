import { invoke } from "@tauri-apps/api/core";
import { tick } from "svelte";
import { waitingForUsage, guardEvents, usagePct, remaining, readingTime, timestamp } from "./view";
export async function smoke(data, go, back, openDialog, pendingSteps) {
  const check = (ok, message) => {
    if (!ok) throw Error(message);
  };
  const guardEvent = (d, ids) => guardEvents(d, ids)[0];
  const mixed = {
    claude: { state: "stale", error: "Update failed" },
    codex: { state: "warn" },
    antigravity: { groups: [{ id: "gemini", state: "stale" }, { id: "3p", state: "handoff" }] },
  };
  const clients = Object.keys(mixed);
  check(guardEvent(mixed, clients)?.id === "antigravity", "stale pool cannot hide handoff");
  mixed.codex.state = "stop";
  check(guardEvent(mixed, clients)?.id === "codex", "stop takes priority over handoff");
  mixed.codex.state = "warn";
  mixed.antigravity.groups[1].state = "ok";
  check(guardEvent(mixed, clients)?.state === "warn", "warning survives provider errors");
  mixed.codex.state = "paused";
  check(!guardEvent(mixed, clients), "provider issues stay out of guard events");
  const now = 1767283200;
  check(usagePct(89.6) === "89.6%" && usagePct(89.99) === "89.9%" &&
    usagePct(99.99) === "99.9%" && usagePct(100) === "100%", "threshold precision");
  check(remaining(now, now) === "—" && remaining(now+59, now) === "<1m" &&
    remaining(now+3720, now) === "1h 2m" && remaining(now+183600, now) === "2d 3h", "countdown");
  const sample = {settings:{enabled:true}, installed:{hook:false},
    state:"ok", models:[{name:"Fable", used_percentage:96, signal:"stop"}],
    five_hour:{used_percentage:94,signal:"handoff"}};
  const events = () => guardEvents({claude: sample}, ["claude"]);
  check(events().length === 2 && events()[0].label === "Stop threshold" &&
    events()[1].label === "Handoff threshold", "monitoring describes thresholds");
  sample.installed.hook = true;
  sample.handoffs = [{pool:"five_hour"}];
  check(events()[0].label === "Stop" && events()[1].source === "5h" &&
    events()[1].label === "Handoff due", "connected guard actions");
  sample.week = {used_percentage:94,signal:"stop"};
  sample.models = [];
  sample.blocked = true;
  sample.handoffs = [];
  check(events()[0].label === "Stop" && events()[1].label === "Handoff threshold" &&
    !events()[1].active, "hard stop suppresses handoff actions");
  sample.settings.enabled = sample.blocked = false;
  sample.handoffs = [{pool:"weekly"}];
  check(events()[1].label === "Handoff due" && events()[1].source === "Weekly" &&
    !events()[2].active, "handoff follows its window with blocking off");
  sample.settings.enabled = true;
  sample.state = "stale";
  check(waitingForUsage(sample) && !events().length, "stale guard waits");
  sample.state = "ok";
  check(!waitingForUsage(sample), "fresh guard resumes");
  sample.state = "paused";
  check(!events().length, "paused guards do not report actions");
  for (const [minutes, expected] of [[0, "Just now"], [59, "59 min ago"],
    [60, "1 h ago"], [229, "3 h 49 min ago"], [1439, "23 h 59 min ago"],
    [1440, timestamp(now - 86400, now)]]) {
    check(readingTime(now - minutes * 60, now) === expected, "last reading age");
  }
  check(
    data.antigravity.groups?.length === 2 &&
      data.codex.state === "ok" &&
      data.claude.state === "ok",
    "provider samples",
  );
  const modelCount = data.expect_hook_error ? 0 : data.expect_source_error ? 2 : 3;
  check(
    document.querySelectorAll(".client").length === 3 &&
      document.querySelectorAll(".meter").length === 7 + modelCount &&
      document.querySelectorAll(".claude.client .meter").length === 1 + modelCount &&
      document.querySelectorAll(".codex.client .meter").length === 2,
    "overview",
  );
  check(
    document.querySelectorAll('.note[title="Fixture unavailable"]').length ===
      (data.expect_source_error ? 2 : 0),
    "source diagnostics",
  );
  check(
    Boolean(data.codex.installed?.errors?.hook) === data.expect_hook_error,
    "hook status",
  );
  function checkResets(selector) {
    const [week, idle, , active] = document.querySelectorAll(selector);
    check(
      idle.querySelector("b").textContent === "0%" &&
        idle.querySelector("small").textContent === "—" &&
        !idle.hasAttribute("title"),
      "unused five-hour window hides reset and tooltip",
    );
    check(
      [week, active].every((row) =>
        row.title.startsWith("Resets ") && row.querySelector("small").textContent !== "—"
      ),
      "zero weekly and active five-hour windows retain resets",
    );
  }
  checkResets(".antigravity.client .meter");
  const content = document.querySelector(".client").closest(".content");
  const bounds = content.getBoundingClientRect();
  for (const row of document.querySelectorAll(".client-main")) {
    const rect = row.getBoundingClientRect();
    check(Math.abs(rect.left - bounds.left) < 1 && Math.abs(rect.right - bounds.right) < 1 &&
      row.querySelector(".heading").getBoundingClientRect().left > rect.left,
      "provider spans the panel and keeps its content inset");
  }
  const claude = document.querySelector(".client.claude");
  if (modelCount) {
    const [, fable, long] = claude.querySelectorAll(".meter");
    check(fable.querySelector("span").textContent === "Fable" &&
      fable.querySelector("b").textContent === "81%" &&
      fable.querySelector("i").style.width === "81%" &&
      fable.title === "Resets " + new Date(data.claude.models[0].resets_at * 1000).toLocaleString(),
      "Fable has its own weekly meter and reset");
    const label = long.querySelector("span");
    check(label.title === "Long model display name" && label.scrollWidth > label.clientWidth &&
      long.scrollWidth <= long.clientWidth && long.querySelector("b").textContent === "0%" &&
      long.querySelector("small").textContent !== "—", "long model label and unused weekly limit");
  }
  if (modelCount === 3) {
    check(claude.querySelector(".flag").textContent.includes("Opus · Handoff threshold") &&
      claude.querySelector("b.handoff").textContent === "89.6%", "monitoring model alert");
    document.querySelector("[data-alerts]").click();
    await tick();
    check(document.querySelectorAll(".sheet .alert-link").length === 2 &&
      document.querySelector(".sheet").textContent.includes("Fable · Near limit"), "concurrent alerts");
    back();
    await tick();
  }
  if (data.expect_source_error || data.expect_hook_error) {
    check(document.querySelector("footer").textContent.includes(data.expect_hook_error ? "Check guard status" : "Monitoring only") &&
      Boolean(document.querySelector(".guard-event")) === data.expect_source_error, "provider errors preserve guard controls");
  }
  if (data.expect_source_error) {
    const body = document.querySelector(".scroll");
    const required = ["header", ".content", "footer"].reduce(
      (height, selector) => height + document.querySelector(selector).getBoundingClientRect().height, 0,
    );
    if (required + 12 <= window.screen.availHeight) {
      for (let i = 0; i < 40 && body.scrollHeight > body.clientHeight; i++) {
        await new Promise((resolve) => setTimeout(resolve, 25));
      }
      check(body.scrollHeight <= body.clientHeight, "overview fits model limits and provider alerts");
    }
    check(claude.textContent.includes("Auto-retry") && !claude.querySelector(".reading button"),
      "cooldown shown in the affected provider");
    check(document.querySelector(".antigravity.client .reading button")?.textContent === "Retry",
      "retry stays available for other providers");
    check(
      data.claude.retry_at &&
        claude.textContent.includes("Rate limited") &&
        claude.textContent.includes("Last reading") &&
        !claude.textContent.includes("Update failed"),
      "Claude cooldown keeps cached meters visible",
    );
    await go("details", "claude");
    const diagnostic = document.querySelector(".diagnostics");
    diagnostic.querySelector("summary").click();
    check(diagnostic.open && diagnostic.textContent.includes("API requests") &&
      diagnostic.textContent.includes("HTTP 429"), "Claude diagnostics");
    diagnostic.open = false;
    check(
      document.body.innerText.includes("HTTP 429") &&
        !Array.from(document.querySelectorAll("button")).some(
          (button) => button.textContent.trim() === "Retry",
        ),
      "Claude cooldown explains automatic retry",
    );
    await go("home");
  } else {
    check(!claude.textContent.includes("Rate limited"), "Claude cache available");
  }
  const [week, short] = document.querySelectorAll(".antigravity.client .rail");
  check(
    week.title.endsWith("Warning 80% · Handoff 85% · Stop 90%") &&
      week.querySelector('[data-mark="Stop"]')?.style.left === "90%" &&
      short.title.endsWith("Handoff 90%") && short.querySelectorAll(".tick").length === 1,
    "provider thresholds by window",
  );
  if (!data.expect_source_error && !data.expect_hook_error) {
    const active = data.codex.installed.hook;
    const footer = document.querySelector("footer");
    check(footer.textContent.includes(active ? "Guard active · 1/3" : "Monitoring only"),
      "footer reflects installed hooks");
    footer.querySelector(":scope > button").click();
    await tick();
    if (active) {
      check(document.querySelectorAll(".sheet .link").length === 3 &&
        document.querySelectorAll(".sheet option").length === 1 &&
        document.querySelector(".sheet select").value === "codex", "pause only installed guards");
    } else {
      check(document.querySelectorAll(".sheet .link").length === 3 &&
        document.querySelector(".sheet h3").textContent === "Enable guard",
        "explicit provider selection");
    }
    back();
    await tick();
  }
  await go("details", "antigravity");
  check(document.querySelectorAll(".readings").length === 2, "pool details");
  checkResets(".readings .meter");
  await go("history", "antigravity");
  check(document.querySelectorAll("nav").length === 2, "pool history");
  await go("handoffs");
  check(document.querySelector('button[aria-label="Open handoff folder"]'), "handoff folder action");
  const waitFor = async (selector) => {
    for (let i = 0; i < 100; i++) {
      const found = document.querySelector(selector);
      if (found) return found;
      await new Promise((resolve) => setTimeout(resolve, 25));
    }
    throw Error("Missing " + selector);
  };
  if (data.fixture) {
    const search = await waitFor('input[aria-label="Search handoffs"]');
    await waitFor(".record");
    check(document.querySelectorAll(".record").length >= 3, "global list");
    search.value = "example project";
    search.dispatchEvent(new Event("input"));
    await tick();
    check(document.querySelectorAll(".record").length === 2, "project search");
    const select = document.querySelector('select[aria-label="Provider"]');
    select.value = "Codex";
    select.dispatchEvent(new Event("change"));
    await tick();
    check(document.querySelectorAll(".record").length === 1, "provider filter");
    document.querySelector(".record").click();
    check(
      (await waitFor(".journal pre")).textContent.trim() ===
        "Saved fixture summary",
      "opened saved summary",
    );
    back();
    await tick();
    check(
      document.querySelectorAll(".record").length === 1,
      "retained filters",
    );
    const { records, folder } = await invoke("records", {
      folder: data.fixture,
      id: null,
    });
    check(
      records.length === 2 && records.every((r) => !r.summary_path),
      "worktree metadata",
    );
    const saved = records.find((r) => r.ready);
    const snapshot = records.find((r) => !r.ready);
    check(
      (await invoke("records", { folder, id: saved.id })).summary.trim() ===
        "Saved fixture summary",
      "summary",
    );
    check(
      !(await invoke("records", { folder, id: snapshot.id })).summary,
      "snapshot",
    );
    const foreign = data.fixture + "/..";
    check(
      !(await invoke("records", { folder: foreign, id: null })).records.length,
      "project separation",
    );
    const refused = await invoke("records", {
      folder: foreign,
      id: saved.id,
    }).then(
      () => false,
      () => true,
    );
    check(refused, "foreign record");
  }
  await go("settings");
  check(
    !data.expected_channel || data.expected_channel === data.channel,
    "package channel",
  );
  const checkButton = document.querySelector("button[data-check-updates]");
  check(Boolean(checkButton) === (data.channel === "direct"), "update channel");
  check(
    document.body.innerText.includes("Managed by Homebrew") ===
      (data.channel === "brew"),
    "brew update channel",
  );
  check(!!document.querySelector("[data-environment]") === data.windows, "environment");
  check(document.querySelectorAll("select").length === 3 && document.querySelector("[data-reset-time]"), "appearance");
  if (data.fixture && !data.expect_hook_error && !data.expect_source_error) {
    document.querySelector("[data-prompt-settings]").click();
    const custom = await waitFor("[data-prompt] nav button:nth-child(2):enabled");
    check(document.querySelector(".copy").textContent.includes("{summary_path}"), "default prompt");
    custom.click();
    const text = await waitFor("textarea");
    text.value = "Test {id} at {summary_path}";
    text.dispatchEvent(new Event("input"));
    await tick();
    back();
    (await waitFor(".sheet .blue")).click();
    (await waitFor("[data-preview]:enabled")).click();
    const preview = await waitFor("[data-output]");
    check(preview.textContent.startsWith("Test example-record at ") &&
      preview.textContent.endsWith("summary.md"), "preview substitutions");
    (await waitFor("[data-save-prompt]:enabled")).click();
    const reset = await waitFor("footer button:first-child:enabled");
    const loadPrompt = async () => (await invoke("handoff_prompt", {
      wsl: null, action: { kind: "load" },
    })).prompt;
    check((await loadPrompt()).mode === "custom", "save custom prompt");
    document.querySelector("[data-prompt] nav button:last-child").click();
    const file = await waitFor('[aria-label="Markdown file path"]');
    file.value = data.fixture + "/prompt.md";
    file.dispatchEvent(new Event("input"));
    await tick();
    (await waitFor("[data-preview]:enabled")).click();
    check((await waitFor("[data-output]")).textContent === "From file example-record",
      "file preview");
    (await waitFor("[data-save-prompt]:enabled")).click();
    await tick();
    await waitFor("footer button:first-child:enabled");
    check((await loadPrompt()).mode === "external", "link external prompt");
    reset.click();
    (await waitFor(".sheet .primary")).click();
    await waitFor("[data-prompt] nav button:first-child[aria-pressed=true]:enabled");
    check((await loadPrompt()).mode === "default", "reset prompt");
    back();
    await waitFor("[data-prompt-settings]");
  }
  await go("details", "codex");
  document.querySelector(".weekly-guard strong").click();
  await tick();
  const guard = document.querySelector('[aria-describedby="guard-status"]');
  const statusText = () => document.querySelector("#guard-status").textContent;
  if (data.expect_hook_error) {
    check(guard.disabled && !guard.checked && statusText().includes("unknown"), "unknown hook");
  } else if (data.codex.installed.hook) {
    check(guard.checked && statusText().includes("Guard active"), "connected guard");
    guard.click();
    await tick();
    await waitFor('[aria-describedby="guard-status"]:enabled:not(:checked)');
    check(statusText().includes("Blocking off"), "turning off keeps integration");
    guard.click();
    await tick();
    await waitFor('[aria-describedby="guard-status"]:enabled:checked');
    check(!document.querySelector(".sheet") && statusText().includes("Guard active"), "reuse hook");
  } else {
    check(!guard.checked && statusText().includes("Monitoring only"), "preference alone stays off");
    guard.click();
    await tick();
    check(!guard.checked && document.querySelector(".sheet h3")?.textContent === "Enable Usage Guard?",
      "explicit hook confirmation");
    back();
    await tick();
    check(!guard.checked && !document.querySelector(".sheet"), "cancel keeps guard off");
  }
  const allowance = '[aria-label="Increase allowance"]';
  const setPace = async (value) => {
    const select = await waitFor("[data-pacing]:enabled");
    select.value = value;
    select.dispatchEvent(new Event("change"));
    await tick();
    check((await waitFor("[data-pacing]:enabled")).value === value, "saved pacing mode");
  };
  check(document.querySelector("[data-pacing]").value === "off" &&
    !document.querySelector(allowance), "pacing defaults to off");
  await setPace("warn");
  check(document.querySelector(allowance), "pacing allowance available");
  back();
  await waitFor("[data-pacing-target]");
  document.querySelector(".weekly-guard").click();
  await tick();
  await setPace("off");
  check(!document.querySelector(allowance), "pacing allowance hidden");
  const [warnSlider, handoffSlider, stopSlider] = document.querySelectorAll('input[type="range"]');
  check(stopSlider && warnSlider && handoffSlider && document.querySelector("header .back").textContent.includes("Codex"),
    "weekly guard opens the correct profile");
  const getSwitches = () => [...document.querySelectorAll('label input[type="checkbox"]')];
  const switches = getSwitches();
  check(
    switches.length === 3 &&
      switches.every(
        (control) =>
          Math.abs(
            control.getBoundingClientRect().right -
              control.closest("label").getBoundingClientRect().right,
          ) < 1,
      ),
    "switch alignment",
  );
  const { stop, warn_gap: gap } = data.codex.settings;
  const slide = async (control, value) => {
    const before = getSwitches();
    control.value = String(value);
    control.dispatchEvent(new Event("input"));
    await tick();
    check(before.length === 3 && before.every((el, i) => el.isConnected &&
      (i === 0 && data.expect_hook_error ? el.disabled : !el.disabled && getComputedStyle(el).opacity === "1")),
      "stable switches during edits");
  };
  const settings = async () => (await invoke("snapshot", { history: false })).codex.settings;
  const commit = async (control) => {
    control.dispatchEvent(new Event("change"));
    await pendingSteps();
    await tick();
    return settings();
  };
  const warn = stop - gap, at = stop - data.codex.settings.handoff.gap;
  const verify = (w, h, end) => {
    check(warnSlider.valueAsNumber === w && handoffSlider.valueAsNumber === h &&
      stopSlider.valueAsNumber === end, "independent weekly thresholds");
    check(document.querySelector('label[data-key="stop"] strong').textContent === end + "%", "live stop");
  };
  await slide(stopSlider, 0);
  verify(warn, at, at + 1);
  check((await settings()).stop === stop, "no intermediate writes while dragging");
  const save = async (control, value, w, h, end) => {
    await slide(control, value);
    verify(w, h, end);
    const saved = await commit(control);
    check(saved.stop === end && saved.warn_gap === end - w &&
      saved.handoff.gap === end - h, "weekly thresholds saved together");
    verify(w, h, end);
  };
  await save(stopSlider, 100, warn, at, 100);
  await save(stopSlider, 0, warn, at, at + 1);
  await save(warnSlider, 100, at - 1, at, at + 1);
  await save(stopSlider, stop, at - 1, at, stop);
  await save(warnSlider, 0, 0, at, stop);
  await save(handoffSlider, 0, 0, 1, stop);
  await save(handoffSlider, 100, 0, stop - 1, stop);
  await save(handoffSlider, at, 0, at, stop);
  await save(warnSlider, warn, warn, at, stop);
  await save(stopSlider, 95, warn, at, 95);
  back();
  await waitFor(".weekly-guard");
  check(!document.querySelector("[data-pacing-target]"), "pacing target hidden");
  check(document.querySelector(".weekly-guard strong").textContent === (stop - gap) + "%",
    "return to provider details");
  document.querySelector(".weekly-guard").click();
  await tick();
  const reopened = [...document.querySelectorAll('input[type="range"]')];
  check(reopened.map(el => el.valueAsNumber).join() === [warn, at, 95].join(),
    "reopening the profile preserves independent thresholds");
  await slide(reopened[2], stop);
  await commit(reopened[2]);
  await openDialog("integration");
  if (data.expect_hook_error) {
    check(
      !document.querySelector('[title*="FIXTURE_PRIVATE"]') &&
        !document.body.innerText.includes("FIXTURE_PRIVATE"),
      "diagnostic redaction",
    );
    check(
      document.querySelector('button[disabled][title*="config.toml"]'),
      "unsafe controls disabled",
    );
  }
  await invoke("action", {
    key: "smoke",
    name: "codex",
    value: data.codex.week.used_percentage,
  });
}
