<script>
  import {
    names,
    logos,
    poolName,
    pools,
    status,
    states,
    problem,
    when,
  } from "./view";
  import Meters from "./Meters.svelte";
  export let data, visible, go;
</script>

{#each visible as id (id)}
  {@const s = data[id]}
  {@const issue = problem(s)}
  {@const state = status(s)}
  {@const groups = pools(s)}
  <button
    class={"client " + id + " " + (state || "")}
    on:click={() => go("details", id)}
  >
    <span class="heading">
      <img class={id} src={logos[id]} alt="" />{names[id]}
      {#if state || issue}<span class="flag" title={issue || states[state]}>
          {states[state] || issue}
        </span>{/if}
    </span>
    {#each groups as g}
      {#if id === "antigravity"}<span class="pool truncate" title={g.name}>
          {poolName(g)}
        </span>{/if}
      {#if g?.week || g?.five_hour}
        <Meters sample={g} settings={s.settings} grouped={id === "antigravity"} />
        {#if groups.length > 1 && g.state !== state && states[g.state]}<span
            class="note"
          >
            {states[g.state]}
          </span>{/if}
      {:else}<span class="note" title={g?.error || issue}>
          {issue === "Sign in required"
            ? "Sign in to " + names[id] + ", then retry."
            : s.retry_at ? "Waiting for usage data." : s.settings
              ? "No fresh usage. Open details to retry."
              : "Open details to check your configuration."}
        </span>{/if}
    {/each}
    {#if groups.some((g) => g.alert === "stale" && g.updated_at)}
      {@const at = Math.min(
        ...groups
          .filter((g) => g.alert === "stale" && g.updated_at)
          .map((g) => g.updated_at),
      )}
      <small>
        Last reading · {Math.max(0, Math.floor((Date.now() / 1000 - at) / 60))} min
        ago
      </small>
    {/if}
    {#if s.paused_until}<small>Paused until {when(s.paused_until, true)}</small>
    {:else if s.retry_at && s.updated_at && s.alert !== "stale"}<small>
        Last reading · {when(s.updated_at)}
      </small>{/if}
  </button>
{/each}
