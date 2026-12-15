import { invoke } from "@tauri-apps/api/core";
import { tick } from "svelte";
import { guardEvent, readingTime, timestamp } from "./view";
export async function smoke(data, go, back, openDialog, pendingSteps) {
  const check = (ok, message) => {
    if (!ok) throw Error(message);
  };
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
  check(
    document.querySelectorAll(".client").length === 3 &&
      document.querySelectorAll(".meter").length === 7 &&
      document.querySelectorAll(".claude.client .meter").length === 1 &&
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
  const claude = document.querySelector(".client.claude");
  if (data.expect_source_error || data.expect_hook_error) {
    check(document.querySelector("footer").textContent.includes("Monitoring only") &&
      !document.querySelector(".guard-event"), "provider errors preserve guard controls");
  }
  if (data.expect_source_error) {
    check(claude.textContent.includes("Auto-retry") && !claude.querySelector(".reading button"),
      "cooldown shown in the affected provider");
    check(document.querySelector(".antigravity.client .reading button")?.textContent === "Retry",
      "retry stays available for other providers");
    check(
      data.claude.retry_at &&
        claude.querySelector(".flag")?.textContent.trim() === "Rate limited" &&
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
    week.title === "Warning 80% · Handoff 85% · Stop 90%" &&
      week.querySelector('[data-mark="Stop"]')?.style.left === "90%" &&
      short.title === "Handoff 90%" && short.querySelectorAll(".tick").length === 1,
    "provider thresholds by window",
  );
  if (!data.expect_source_error && !data.expect_hook_error) {
    const active = data.codex.installed.hook;
    const footer = document.querySelector("footer");
    check(footer.textContent.includes(active ? "Guard active · 1/3" : "Monitoring only"),
      "footer reflects installed hooks");
    footer.querySelector("button").click();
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
  check(document.querySelectorAll("select").length === 2, "appearance");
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
    check(before.length === 3 && before.every((el) => el.isConnected && !el.disabled &&
      getComputedStyle(el).opacity === "1"), "stable switches during edits");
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
