<script>
  import { pools, pct, poolName, states, problem } from "./view";
  import Meters from "./Meters.svelte";
  import Icon from "./Icon.svelte";
  export let s, product, go, act, busy;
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
        {states[g.state] ? " · " + states[g.state] : ""}
      </h4>
      <div class="readings"><Meters sample={g} settings={s.settings} /></div>
      {#if g.error && g.error !== s.error}<p>{g.error}</p>{/if}
      {#if g.alert === "stale"}<p>
          Outdated readings cannot enforce a stop.
        </p>{/if}
      {#if g.budget && g.budget.mode !== "off"}
        <p data-pacing-target>
          Day {g.budget.day} · Target {pct(g.budget.percent)} · Extra allowance {g.budget.slack} pp
        </p>
      {/if}
      {#each g.models || [] as m}<div class="between">
          <span class="selectable">{m.name}</span><b>
            {pct(m.used_percentage)}
          </b>
        </div>{/each}
      {#if g.updated_at}<small>
          Updated {new Date(g.updated_at * 1000).toLocaleString()}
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
            ? "Monitoring only. Install the hook in Guard settings to block new tool calls."
            : "Hook status unknown. Check Integrations in Guard settings."}
        </p>
      {:else if pools(s).some((g) => g.blocked)}<p>
          The hook blocks new tool calls. Work in progress may continue.
        </p>{/if}
      {#if pools(s).some((g) => g.handoff_due)}<p>
          Handoff threshold reached. Open Handoffs to check for a saved summary.
        </p>{/if}
    </div>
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
