import { invoke } from "@tauri-apps/api/core";
import { tick } from "svelte";
export async function smoke(data, go, back, openDialog) {
  const check = (ok, message) => {
    if (!ok) throw Error(message);
  };
  check(
    data.antigravity.groups?.length === 2 &&
      data.codex.state === "ok" &&
      data.claude.state === "ok",
    "provider samples",
  );
  check(
    document.querySelectorAll(".client").length === 3 &&
      document.querySelectorAll(".meter").length === 5 &&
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
  await openDialog("pause");
  check(
    document.querySelectorAll(".sheet .link").length === 3,
    "pause choices",
  );
  back();
  await tick();
  await go("details", "antigravity");
  check(document.querySelectorAll(".readings").length === 2, "pool details");
  await go("history", "antigravity");
  check(document.querySelectorAll("nav").length === 2, "pool history");
  await go("handoffs");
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
  const checkButton = document.querySelector(
    '[title="Check GitHub Releases once a day"]',
  );
  check(Boolean(checkButton) === (data.channel === "direct"), "update channel");
  check(
    document.body.innerText.includes("Managed by Homebrew") ===
      (data.channel === "brew"),
    "brew update channel",
  );
  check(document.querySelectorAll("select").length === 2, "appearance");
  await go("profile", "codex");
  check(document.querySelectorAll(".step").length === 3, "thresholds");
  const switches = [
    ...document.querySelectorAll('label input[type="checkbox"]'),
  ];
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
