<script>
  import LimitSlider from "./LimitSlider.svelte";
  import Environment from "./Environment.svelte";
  import Icon from "./Icon.svelte";
  import { clients, guarded, waitingForUsage, logos, names, when } from "./view";
  export let s;
  export let product;
  export let page;
  export let go;
  export let act;
  export let busy;
  export let data;
  export let mode;
  export let theme;
  export let setTheme;
  export let setMode;
  export let automatic = false,
    checking = false,
    available = null,
    updateMessage = "",
    check = undefined,
    setAutomatic = undefined;
  export let draft = undefined;
  export let connect = undefined;
  export let countdown = true;
  export let setCountdown = undefined;
  $: cfg = draft && s?.settings ? { ...s.settings, ...draft } : s?.settings;
  async function toggle(key, control) {
    const value = control.checked;
    if (!(await act(key, value))) control.checked = !value;
  }
  function changeGuard(control) {
    if (s.installed?.hook !== true) {
      control.checked = false;
      if (s.installed?.hook === false) connect();
      return;
    }
    return toggle("enabled", control);
  }
  async function pacing(control) {
    const previous = cfg.pace;
    if (!(await act("pace", control.value))) control.value = previous;
  }
</script>

{#if page === "settings"}
  <div class="group">
    <h4>Appearance</h4>
    <label>
      <Icon name="theme" />Theme<select
        value={theme}
        on:change={(e) => setTheme(e.currentTarget.value)}
      >
        {#each ["System", "Light", "Dark"] as t}<option value={t.toLowerCase()}>
            {t}
          </option>{/each}
      </select>
    </label>
    <label>
      <Icon name="history" />Reset times<select
        data-reset-time
        value={countdown ? "countdown" : "clock"}
        on:change={(e) => setCountdown(e.currentTarget.value === "countdown")}
      >
        <option value="countdown">Countdown</option>
        <option value="clock">Date &amp; time</option>
      </select>
    </label>
    <label>
      <Icon name="bar" />{data.windows ? "Tray source" : "Menu bar"}<select
        disabled={busy}
        value={mode}
        on:change={(e) => setMode(e.currentTarget.value)}
      >
        {#each Object.entries( { max: "Highest usage", ...(!data.windows ? { remaining: "Remaining" } : {}), ...names, ...(!data.windows ? { both: "All", icon: "Icon only" } : {}) }, ) as [val, title]}<option
            value={val}
          >
            {title}
          </option>{/each}
      </select>
    </label>
  </div>
  <div class="group">
    <h4>Preferences</h4>
    <label>
      <Icon name="login" />Launch at login<input
        type="checkbox"
        disabled={busy || data.autostart == null}
        checked={data.autostart}
        on:change={(e) => toggle("autostart", e.currentTarget)}
      />
    </label>
    {#if data.channel === "direct"}
      <label title="Check GitHub for stable releases once a day">
        <Icon name="refresh" />Check daily for stable updates<input
          type="checkbox"
          checked={automatic}
          on:change={(e) => setAutomatic(e.currentTarget.checked)}
        />
      </label>
      <button data-check-updates class="blue" disabled={checking} on:click={check}>
        {checking
          ? "Checking GitHub…"
          : available
            ? "Update to " + available.version
            : "Check for stable updates"}
      </button>
      {#if updateMessage}<p role="status">{updateMessage}</p>{/if}
    {:else if data.channel === "brew"}<p class="selectable">
        Managed by Homebrew · brew upgrade --cask climit
      </p>{/if}
  </div>
  {#if data.windows}
    <Environment current={data.wsl} {act} {busy} />
  {/if}
  <div class="group">
    <button class="link" data-prompt-settings on:click={() => go("prompt")}>
      <Icon name="handoff" />Handoff<small>Prompt</small><Icon name="right" />
    </button>
  </div>
  <div class="group">
    <h4>Providers</h4>
    {#each clients as id}
      <button class="link" on:click={() => go("profile", id)}>
        <img class={id} src={logos[id]} alt="" />{names[id]}<small>
          {data[id]?.detected ? "" : "Not detected"}
        </small><Icon name="right" />
      </button>
    {/each}
  </div>
{:else if page === "profile"}
  {#if !cfg}
    <div class="group">
      <h3>Check settings</h3>
      <p class="selectable">{s?.error || "Settings unavailable"}</p>
      <p>No settings have been changed.</p>
      <button class="blue" disabled={busy} on:click={() => act("retry")}>
        Check again
      </button>
    </div>
  {:else}
    {#if product === "antigravity"}<p>
        Applies to Gemini and Claude / GPT
      </p>{/if}
    <div class="group">
      <h4>Weekly limit</h4>
      <label>
        <Icon name="guard" />Usage guard<input
          type="checkbox"
          aria-describedby="guard-status"
          disabled={busy || s.installed?.hook == null}
          checked={guarded(s)}
          on:change={(e) => changeGuard(e.currentTarget)}
        />
      </label>
      <p class:waiting={waitingForUsage(s)} id="guard-status" role="status">
        {#if s.installed?.hook == null}
          Guard status unknown. Check Integrations.
        {:else if !s.installed.hook}
          Monitoring only. Tool calls won’t be blocked.
        {:else if !guarded(s)}
          Blocking off. The hook stays installed.
        {:else if s.paused_until}
          Paused until {when(s.paused_until, true)}
        {:else if waitingForUsage(s)}
          Guard enabled. Waiting for fresh weekly usage before blocking tool calls.
        {:else}
          Guard active for {names[product]}.
        {/if}
      </p>
      <LimitSlider {cfg} {busy} {act} />
    </div>
    <div class="group">
      <label>
        <Icon name="day" />Usage pacing<select
          data-pacing
          disabled={busy}
          value={cfg.pace}
          on:change={(e) => pacing(e.currentTarget)}
        >
          {#each ["Off", "Warn", "Stop"] as v}<option value={v.toLowerCase()}>
              {v}
            </option>{/each}
        </select>
      </label>
      {#if cfg.pace !== "off"}
        <p>Climit spreads your weekly limit over seven days. The extra allowance raises today’s target by the selected percentage points.</p>
        <div class="setting" title="Percentage points added to today’s pacing target">
          <Icon name="slack" />Extra allowance<span class="step">
            <button
              aria-label="Decrease allowance"
              disabled={busy || cfg.pace_slack <= 0}
              on:click={() => act("pace_slack", cfg.pace_slack - 1)}
            >
              −
            </button><output>{cfg.pace_slack}%</output>
            <button
              aria-label="Increase allowance"
              disabled={busy || cfg.pace_slack >= 50}
              on:click={() => act("pace_slack", cfg.pace_slack + 1)}
            >
              +
            </button>
          </span>
        </div>
      {/if}
    </div>
    <div class="group">
      <h4>Alerts & handoff</h4>
      {#each [["notify", "Notifications", cfg.notify, "bell"], ["handoff_enabled", "Automatic handoff", cfg.handoff?.enabled !== false, "handoff"]] as [key, title, val, icon]}
        <label>
          <Icon name={icon} />{title}<input
            type="checkbox"
            disabled={busy}
            checked={val}
            on:change={(e) => toggle(key, e.currentTarget)}
          />
        </label>
      {/each}
    </div>
  {/if}
{:else}
  <h3>Integrations</h3>
  {#each [["hook", product === "antigravity" ? "App + CLI guard" : "Tool hook", "guard"], ["status", "Terminal status line", "term"]] as [key, title, icon]}
    {@const installed = s?.installed?.[key]}
    {@const issue = s?.installed?.errors?.[key]}
    <div class="setting">
      <Icon name={icon} />{title}
      {#if installed == null}<button disabled title={issue || "Unavailable"}>
          Unknown
        </button>
      {:else}<input
          aria-label={title}
          type="checkbox"
          checked={installed}
          disabled={busy}
          on:change={(e) => toggle(key, e.currentTarget)}
        />{/if}
    </div>
    {#if issue}<p class="selectable">{issue}</p>{/if}
  {/each}
  <p>
    Restart {names[product]} after changes.{product === "codex"
      ? " Trust the hook in /hooks."
      : ""}
  </p>
  <p>
    The hook can block new tool calls. Automatic handoff can save local project
    metadata and changed filenames.
  </p>
{/if}
