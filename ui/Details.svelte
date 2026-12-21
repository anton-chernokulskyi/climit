<script>
  import { pools, pct, poolName, states, status, alertsFor, problem, timestamp } from "./view";
  import Meters from "./Meters.svelte";
  import Icon from "./Icon.svelte";
  export let s, product, go, act, busy, countdown, now;
  const sources = {
    api: "Claude API", statusline: "Claude Code status line",
    "codex-session": "Local Codex sessions", agy: "Antigravity CLI",
  };
  $: info = s?.diagnostics;
  $: counts = info?.last_24h;
</script>

{#if s}
  {#if problem(s) || s.error}
    <div class="group">
      <h3>{problem(s) || "Update failed"}</h3>
      {#if problem(s) === "Sign in required"}<p>
          Sign in using the provider’s client before trying again.
        </p>{/if}
      {#if s.retry_at}<p>
          Claude temporarily limited usage checks (HTTP 429). Climit will retry
          automatically after {new Date(s.retry_at * 1000).toLocaleString()}.
        </p>
      {:else if s.error}<p class="selectable">{s.error}</p>{/if}
      {#if !s.settings}<p>
          Settings could not be loaded. The file is unchanged.
        </p>{/if}
      {#if !s.retry_at}<button class="blue" disabled={busy} on:click={() => act("retry")}>
        {busy ? "Refreshing…" : "Retry"}
      </button>{/if}
    </div>
  {/if}
  {#each pools(s) as g}
    <div class={"group " + product}>
      <h4>
        {product === "antigravity" ? poolName(g) : "Current usage"}
        {status(g) ? " · " + states[status(g)] : ""}
      </h4>
      <div class="readings"><Meters sample={g} settings={s.settings} detailed {countdown} {now} /></div>
      {#if g.error && g.error !== s.error}<p>{g.error}</p>{/if}
      {#if g.alert === "stale"}<p>
          Outdated readings cannot enforce a stop.
        </p>{/if}
      {#if g.budget && g.budget.mode !== "off"}
        <p data-pacing-target>
          Day {g.budget.day} · Target {pct(g.budget.percent)} · Extra allowance {g.budget.slack} pp
        </p>
      {/if}
      {#each alertsFor(s, [g]) as alert}
        <p class={"signal selectable " + alert.state}>{alert.source} · {alert.label}</p>
      {/each}
      {#if g.updated_at}<small>
          Last reading · {timestamp(g.updated_at)}
        </small>{/if}
    </div>
  {/each}
  {#if s.settings}
    <div class="group">
      <button class="weekly-guard" on:click={() => go("profile", product)}>
        <span class="guard-heading">Weekly guard<Icon name="right" /></span>
        <span class="metrics">
          <span>Warning<strong>{pct(s.warn_at)}</strong></span>
          <span>Handoff<strong>{pct(s.handoff_at)}</strong></span>
          <span>Stop<strong>{pct(s.stop)}</strong></span>
        </span>
      </button>
      {#if !s.installed?.hook}
        <p>
          {s.installed?.hook === false
            ? "Monitoring only. Turn on Usage guard to block new tool calls at your stop threshold."
            : "Hook status unknown. Check Integrations in Guard settings."}
        </p>
      {:else if !s.settings.enabled}<p>
          Blocking off. The hook stays installed.
        </p>
      {:else if pools(s).some((g) => g.blocked)}<p>
          The hook blocks new tool calls. Work in progress may continue.
        </p>{/if}
      {#if s.installed?.hook && s.settings.enabled && s.models?.some((m) => m.signal === "stop") && !s.blocked}
        <p>Model stops apply only to calls using that model. Other models keep their own limits.</p>
      {/if}
      {#if s.installed?.hook && pools(s).some((g) => g.handoff_due)}<p>
          Handoff threshold reached. Open Handoffs to check for a saved summary.
        </p>{/if}
    </div>
  {/if}
  {#if info}
    <details class="diagnostics">
      <summary>Update details</summary>
      <dl>
        <dt>Source</dt><dd>{sources[s.source] ?? "—"}</dd>
        {#if product === "claude"}
          <dt>Last API update</dt><dd>{timestamp(info.api_at)}</dd>
        {/if}
        <dt>Next check after</dt><dd>{timestamp(info.next_check_at)}</dd>
      </dl>
      {#if counts}
        <h4>Last 24 hours</h4>
        <dl>
          <dt>Checks</dt><dd>{counts.checks}</dd>
          {#if product === "claude"}
            <dt>API requests</dt><dd>{counts.requests}</dd>
          {/if}
          <dt>Successful</dt><dd>{counts.successful}</dd>
          <dt>Failed</dt><dd>{counts.errors}</dd>
          {#if product === "claude"}
            <dt>HTTP 429 errors</dt><dd>{counts.rate_limited}</dd>
          {/if}
        </dl>
      {:else if product === "codex"}
        <p>Climit reads local usage events without contacting Codex.</p>
      {:else}
        <p>{s.settings?.history === false ? "Check counts are off with history." : "Check counts unavailable."}</p>
      {/if}
    </details>
  {/if}
  <button class="link" on:click={() => go("history", product)}>
    Usage history<small>30 days</small><Icon name="right" />
  </button>
  <button class="link" on:click={() => go("profile", product)}>
    Guard settings<small>
      {s.installed?.hook == null
        ? "Unknown"
        : s.installed.hook
          ? "Hook installed"
          : "Hook off"}
    </small><Icon name="right" />
  </button>
{/if}

<style>
  .diagnostics { border-bottom: 1px solid var(--line); }
  summary { cursor: pointer; padding: 12px 0; }
  dl { display: grid; grid-template-columns: auto 1fr; gap: 7px; margin: 0 0 14px; font-size: 12px; }
  dt { color: var(--sub); }
  dd { margin: 0; text-align: right; }

  .weekly-guard {
    display: block;
    text-align: left;
    width: calc(100% + 16px);
    padding: 6px 8px;
    margin: -6px -8px 0;
    color: var(--sub);
  }
  .guard-heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 11.5px;
    font-weight: 600;
  }
  .metrics { margin: 10px 0 0; }
  .metrics > span { flex: 1; }
</style>
