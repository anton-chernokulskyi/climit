<script>
  import logo from "./logo.svg";
  import { invoke } from "@tauri-apps/api/core";
  import { onMount, tick } from "svelte";
  let data = {},
    page = "Overview",
    product = "claude",
    busy = false,
    error = "",
    clock = Date.now() / 1000;
  const names = { claude: "Claude Code", codex: "Codex", antigravity: "Antigravity" },
    states = {
      unknown: "No data",
      ok: "On track",
      pace: "Ahead of budget",
      pacestop: "Daily stop",
      warn: "Near stop",
      handoff: "Handoff",
      stop: "Weekly stop",
      off: "Guard off",
      paused: "Paused",
      stale: "Outdated",
    };
  let theme = localStorage.theme || "system",
    mode = localStorage.mode || "max";
  let pool = "gemini";
  $: current = (page === "History" && product === "antigravity"
    ? data[product]?.groups?.find(g => g.id === pool) : null) || data[product];
  $: cards = Object.keys(names).flatMap(name => {
    const s = data[name];
    if (s?.groups?.length) return s.groups.map(g => ({name, s:{...s,...g}}));
    return [{name,s}];
  });
  $: cfg = current?.settings;
  $: document.documentElement.style.colorScheme =
    theme === "system" ? "light dark" : theme;
  const pct = (n) => (n == null ? "—" : Math.round(n) + "%");
  const when = (t) =>
    t
      ? new Date(t * 1000).toLocaleString(undefined, {
          weekday: "short",
          hour: "2-digit",
          minute: "2-digit",
        })
      : "—";
  const age = (t) =>
    !t
      ? "Waiting for usage"
      : clock - t < 60
        ? "Just updated"
        : Math.floor((clock - t) / 60) + "m ago";
  async function poll() {
    clock = Date.now() / 1000;
    data = await invoke("snapshot", { history: page === "History" });
    if (data.smoke && data.antigravity?.groups?.length === 2 && data.codex?.state === "ok" && data.claude?.state === "ok") {
      await tick();
      const sourceErrors = document.querySelectorAll('.note[title="Fixture unavailable"]');
      if (sourceErrors.length !== (data.expect_source_error ? 2 : 0)) return;
      if (Boolean(data.codex.installed?.errors?.hook) !== data.expect_hook_error) return;
      if (data.expect_hook_error) {
        product = "codex";
        page = "Settings";
        await tick();
        if (document.querySelector('[title*="FIXTURE_PRIVATE"]') || !document.querySelector('button[disabled][title*="config.toml"]')) return;
        if (!document.querySelector("button[disabled][title]") || !document.querySelector('input[type="number"]')) return;
      }
      await invoke("action", {
        key: "smoke",
        name: "codex",
        value: data.codex.week.used_percentage,
      });
    }
  }
  async function act(key, value = true, name = product) {
    busy = true;
    error = "";
    try {
      await invoke("action", { key, value, name });
      await poll();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }
  onMount(() => {
    act("mode", mode);
    const refreshVisible = () => {
      if (!document.hidden || data.smoke) poll().catch(e => error = String(e));
    };
    const id = setInterval(refreshVisible, 2500);
    document.addEventListener("visibilitychange", refreshVisible);
    return () => {
      clearInterval(id);
      document.removeEventListener("visibilitychange", refreshVisible);
    };
  });
  function setting(e, key) {
    act(
      key,
      e.target.type === "checkbox"
        ? e.target.checked
        : e.target.type === "number"
          ? Number(e.target.value)
          : e.target.value,
    );
  }
  function pause(e, name) {
    act(
      "pause_until",
      Number(e.target.value)
        ? Math.floor(Date.now() / 1000) + Number(e.target.value)
        : 0,
      name,
    );
    e.target.value = "";
  }
  function series(rows) {
    let start = rows[0][0],
      span = Math.max(1, rows.at(-1)[0] - start);
    return rows
      .map(
        ([t, p, r], i) =>
          (i && rows[i - 1][2] === r ? "L" : "M") +
          ((t - start) / span) * 300 +
          " " +
          (100 - p),
      )
      .join(" ");
  }
</script>

<svelte:window
  on:keydown={(e) => {
    if (e.key === "Escape") act("hide");
  }}
/>
<header>
  <img src={logo} alt="" width="31" height="31" />Climit
  <span class="space"></span><button
    aria-label="Refresh"
    disabled={busy}
    on:click={() => act("refresh")}
  >
    {busy ? "…" : "↻"}
  </button><button aria-label="Hide" on:click={() => act("hide")}>×</button>
</header>
<nav>
  {#each ["Overview", "History", "Settings"] as tab}<button
      class:chosen={page === tab}
      on:click={() => {
        page = tab;
        if (tab === "History") poll().catch(e => error = String(e));
        error = "";
      }}
    >
      {tab}
    </button>{/each}
</nav>
<main>
  {#if error}<p class="error">{error}</p>{/if}
  {#if page === "Overview"}
    {#each cards as {name, s}}
      <section class={s?.state || "unknown"}>
        <div class="row">
          <strong><i></i>{names[name]}</strong><small>
            {states[s?.state] || "Checking…"}
          </small>
        </div>
        {#if s?.name}<b>{s.name}</b>{/if}
        {#each [["Weekly", s?.week], ["5 hours", s?.five_hour]] as [title, w]}
          <div class="row">
            <b>{title}</b><span>
              {w?.resets_at ? "Resets " + when(w.resets_at) : ""}
            </span><b>{pct(w?.used_percentage)}</b>
          </div>
          <div class="track">
            <div
              style:width={Math.min(100, w?.used_percentage || 0) + "%"}
            ></div>
            {#if title === "Weekly" && s?.stop}<em style:left={s.stop + "%"}
              ></em>{/if}
          </div>
        {/each}
        <div class="row muted">
          <span>Budget {pct(s?.budget?.percent)} · Stop {pct(s?.stop)}</span>
          {#if s?.paused_until}<button
              on:click={() => act("pause_until", 0, name)}
            >
              Resume
            </button>
          {:else if s?.settings && (s.installed?.hook || s.source)}
            <select
              aria-label={"Pause " + name}
              on:change={(e) => pause(e, name)}
            >
              <option value="" disabled selected>Pause</option><option
                value="900"
              >
                15 min
              </option><option value="3600">1 hour</option><option
                value="86400"
              >
                1 day
              </option>
            </select>
          {:else}<button
              on:click={() => {
                product = name;
                page = "Settings";
              }}
            >
              Set up →
            </button>{/if}
        </div>
        <div class="note" title={s?.error || ""}>
          {(s?.week ? null : s?.error) ||
            (!s?.detected ? "Client folder not found" : age(s.updated_at))}{s
            ?.installed?.hook
            ? " · Hook installed"
            : s?.detected
              ? s.installed?.errors?.hook ? " · Hook unknown" : " · Native hook off"
              : ""}
        </div>
      </section>
    {/each}
  {:else}
    <nav>
      {#each Object.keys(names) as name}<button
          class:chosen={product === name}
          on:click={() => (product = name)}
        >
          {names[name]}
        </button>{/each}
    </nav>
    {#if page === "History"}
      {#if product === "antigravity" && data[product]?.groups?.length}
        <label>Quota group<select bind:value={pool}>
          {#each data[product].groups as group}<option value={group.id}>{group.name}</option>{/each}
        </select></label>
      {/if}
      {#if current?.history_error}<p class="error">
          {current.history_error}
        </p>{/if}
      <section>
        <div class="row">
          <strong>Weekly usage</strong><small>30 days</small>
        </div>
        {#if current?.history?.length > 1}
          <svg viewBox="-3 -5 306 110" aria-label="Weekly percentage over time">
            <path
              d="M0 0H300 M0 50H300 M0 100H300"
              stroke="currentColor"
              opacity=".14"
            /><path
              d={series(current.history)}
              stroke="var(--green)"
              stroke-width="2.5"
              fill="none"
            />
          </svg>
          <div class="row muted">
            {#each [current.history[0], current.history.at(-1)] as point}<span>
                {new Date(point[0] * 1000).toLocaleDateString()}
              </span>{/each}
          </div>
        {:else}<p>History appears after two hourly samples.</p>{/if}
        <div class="row">
          Projected at reset <strong>{pct(current?.forecast)}</strong>
        </div>
        <p>
          Based on average usage since the weekly reset. Available after the
          first hour.
        </p>
        {#each current?.models || [] as m}<div class="row">
            {m.name}<b>{pct(m.used_percentage)}</b>
          </div>{/each}
      </section>
    {:else}
      {#if cfg}
        <section>
          {#each [["hook", product === "antigravity" ? "App + CLI guard" : "Tool hook"], ["status", "Terminal status line"]] as [key, title]}
            <label>
              {title}<button
                disabled={busy || current.installed?.[key] == null}
                title={current.installed?.errors?.[key] || ""}
                on:click={() => act(key, !current.installed?.[key])}
              >
                {current.installed?.[key] == null ? "Unknown" : current.installed[key] ? "Remove" : "Install"}
              </button>
            </label>
          {/each}
          <p>
            Restart {names[product]} after changes.{product === "codex"
              ? " Trust the hook in /hooks."
              : ""}
          </p>
          {#each [["enabled", "Guard enabled"], ["notify", "Notifications"]] as [key, title]}<label>
              {title}<input
                type="checkbox"
                checked={cfg[key]}
                on:change={(e) => setting(e, key)}
              />
            </label>{/each}
          <label>Automatic handoff<input type="checkbox"
            checked={cfg.handoff?.enabled !== false}
            on:change={e => setting(e,"handoff_enabled")} /></label>
          {#each [["stop", "Weekly stop (%)"], ["warn_gap", "Warning gap (pp)"], ["pace_slack", "Daily slack (pp)"]] as [key, title]}<label>
              {title}<input
                type="number"
                min={key === "stop" ? 1 : 0}
                max={key === "stop" ? 100 : 50}
                value={cfg[key]}
                on:change={(e) => setting(e, key)}
              />
            </label>{/each}
          <label>
            Daily budget<select
              value={cfg.pace}
              on:change={(e) => setting(e, "pace")}
            >
              {#each ["warn", "stop", "off"] as val}<option value={val}>
                  {val}
                </option>{/each}
            </select>
          </label>
        </section>
      {:else}<p>{current?.error || "Loading…"}</p>{/if}
      <section>
        <label>
          Launch at login<input
            type="checkbox"
            checked={data.autostart}
            on:change={(e) => setting(e, "autostart")}
          />
        </label>
        <label>
          Theme<select
            bind:value={theme}
            on:change={(e) => (localStorage.theme = e.target.value)}
          >
            {#each ["system", "light", "dark"] as val}<option>
                {val}
              </option>{/each}
          </select>
        </label>
        <label>
          Menu bar<select
            bind:value={mode}
            on:change={(e) => act("mode", (localStorage.mode = e.target.value))}
          >
            {#each Object.entries( { max: "Highest usage", remaining: "Remaining", claude: "Claude", codex: "Codex", antigravity: "Antigravity", both: "All", icon: "Icon only" } ) as [val, title]}<option
                value={val}
              >
                {title}
              </option>{/each}
          </select>
        </label>
      </section>
    {/if}
  {/if}
</main>
<footer>
  <span>Climit {data.version || ""}</span><button on:click={() => act("quit")}>
    Quit Climit
  </button>
</footer>

<style>
  :global(body) {
    --bg: light-dark(#f3f5f3, #141917);
    --card: light-dark(white, #202623);
    --ink: light-dark(#162720, #eef5f1);
    --sub: light-dark(#5d6e65, #a2b3aa);
    --line: light-dark(#dce4df, #333f39);
    --green: light-dark(#09815e, #78e0ae);
    --accent: var(--green);
    font:
      13px -apple-system,
      BlinkMacSystemFont,
      "Segoe UI",
      sans-serif;
    background: var(--bg);
    color: var(--ink);
    font-variant-numeric: tabular-nums;
  }
  :global(#app) {
    height: 100vh;
    display: flex;
    flex-direction: column;
  }
  header,
  footer,
  .row,
  label,
  nav,
  strong {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  header {
    padding: 14px 17px 10px;
    font-size: 19px;
    font-weight: 650;
    letter-spacing: -0.6px;
  }
  .space {
    flex: 1;
  }
  button,
  select,
  input {
    font: inherit;
    color: inherit;
    background: var(--bg);
    border: none;
    border-radius: 7px;
    padding: 5px 9px;
    cursor: pointer;
  }
  button:hover,
  select:hover {
    background: var(--line);
  }
  nav {
    margin: 0 16px 10px;
    padding: 3px;
    gap: 3px;
    background: var(--line);
    border-radius: 10px;
  }
  nav button {
    flex: 1;
    background: none;
    color: var(--sub);
    font-weight: 550;
    padding: 7px;
  }
  .chosen {
    background: var(--card);
    color: var(--ink);
    box-shadow: 0 1px 3px #0001;
  }
  main {
    flex: 1;
    overflow: auto;
    padding: 1px 15px;
  }
  main nav {
    margin: 0 0 10px;
  }
  section {
    padding: 15px 15px;
    background: var(--card);
    border: 1px solid var(--line);
    border-radius: 15px;
    margin-bottom: 10px;
  }
  .row {
    margin: 11px 0 6px;
  }
  .row:first-child {
    margin: 0 0 12px;
  }
  strong {
    font-size: 15px;
    letter-spacing: -0.3px;
  }
  i {
    border-radius: 50%;
    width: 8px;
    height: 8px;
    background: var(--accent);
  }
  small {
    font-size: 11px;
    font-weight: 600;
    background: color-mix(in srgb, var(--accent) 10%, transparent);
    color: var(--accent);
    padding: 4px 8px;
    border-radius: 20px;
  }
  span,
  p,
  .muted,
  .note,
  footer {
    font-size: 12px;
    color: var(--sub);
  }
  p {
    line-height: 1.45;
  }
  .note {
    font-size: 11px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .track {
    background: var(--line);
    height: 7px;
    border-radius: 4px;
    position: relative;
  }
  .track div {
    height: 100%;
    border-radius: 4px;
    background: var(--accent);
  }
  em {
    position: absolute;
    background: var(--ink);
    width: 2px;
    height: 11px;
    top: -2px;
  }
  .handoff,
  .warn,
  .pace {
    --accent: light-dark(#b56109, #ffbe76);
  }
  .stop,
  .pacestop,
  .error {
    --accent: light-dark(#c63f30, #ff8e83);
  }
  .error {
    color: var(--accent);
  }
  .unknown,
  .paused,
  .stale,
  .off {
    --accent: var(--sub);
  }
  label {
    min-height: 34px;
  }
  input {
    width: 53px;
    accent-color: var(--green);
  }
  input[type="checkbox"] {
    width: 17px;
    height: 17px;
  }
  footer {
    padding: 5px 16px 9px;
  }
</style>
