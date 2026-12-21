<script>
  import {
    alertsFor,
    hasUsage,
    names,
    logos,
    poolName,
    pools,
    status,
    states,
    problem,
    when,
    readingTime,
  } from "./view";
  import Meters from "./Meters.svelte";
  export let data, visible, go, busy, act, countdown, now;
</script>

{#each visible as id (id)}
  {@const s = data[id]}
  {@const issue = problem(s)}
  {@const alerts = alertsFor(s)}
  {@const first = alerts[0]}
  {@const state = first?.state || status(s)}
  {@const caption = first ? first.source + " · " + first.label : states[state] || issue}
  {@const groups = pools(s)}
  {@const stale = groups.filter((g) => g.alert === "stale")}
  {@const oldest = Math.min(...stale.map((g) => g.updated_at).filter(Boolean))}
  {@const last = Number.isFinite(oldest) ? oldest : issue ? s.updated_at : null}
  {@const retry = !s.retry_at && (stale.length || issue === "Update failed" || issue === "No usage yet")}
  <div class={"client " + id + " " + (state || "")}>
    <button class="client-main" on:click={() => go("details", id)}>
      <span class="heading">
        <img class={id} src={logos[id]} alt="" />{names[id]}
        {#if caption}<span class="flag truncate" title={caption}>{caption}</span>{/if}
      </span>
      {#each groups as g}
        {#if id === "antigravity"}<span class="pool truncate" title={g.name}>
            {poolName(g)}
          </span>{/if}
        {#if hasUsage(g)}
          <Meters
            sample={g}
            settings={s.settings}
            grouped={id === "antigravity"}
            {countdown} {now}
          />
          {#if groups.length > 1 && g.state !== state && g.state === "stale"}<span
              class="note"
            >
              {states[g.state]}
            </span>{/if}
        {:else}<span class="note" title={g?.error || issue}>
            {issue === "Sign in required"
              ? "Sign in to " + names[id] + ", then retry."
              : s.retry_at ? "Waiting for usage data." : s.settings
                ? "No fresh usage data."
                : "Open details to check your configuration."}
          </span>{/if}
      {/each}
      {#if issue && state}<small>{issue}</small>{/if}
      {#if s.paused_until}<small>Paused until {when(s.paused_until, true)}</small>{/if}
    </button>
    {#if last || retry || s.retry_at}
      <div class="between reading">
        <small title={last ? new Date(last * 1000).toLocaleString() : undefined}>
          {last ? "Last reading · " + readingTime(last) : ""}
        </small>
        {#if s.retry_at}
          <small title={new Date(s.retry_at * 1000).toLocaleString()}>
            Auto-retry {when(s.retry_at, true)}
          </small>
        {:else if retry}
          <button class="blue" disabled={busy} aria-label={"Retry " + names[id]}
            on:click={() => act("retry", true, id)}>Retry</button>
        {/if}
      </div>
    {/if}
  </div>
{/each}
