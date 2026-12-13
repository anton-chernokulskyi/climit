<script>
  import { pct, when } from "./view";
  export let sample;
  export let grouped = false;
  $: windows = [
    ["Weekly", sample.week],
    ["5 hours", sample.five_hour],
  ].filter(([, w]) => w);
</script>

{#each windows as [label, w]}
  <div
    class="meter"
    title={w?.resets_at
      ? "Resets " + new Date(w.resets_at * 1000).toLocaleString()
      : undefined}
  >
    <span>{label}</span>
    <span class="rail">
      <i style:width={Math.min(100, w?.used_percentage ?? 0) + "%"}></i>
    </span>
    <b>{pct(w?.used_percentage)}</b>
    <small>{when(w?.resets_at, label === "Weekly")}</small>
  </div>
{:else}<small>Usage · —</small>{/each}
{#if grouped && sample.error}<small class="note truncate" title={sample.error}>
    {sample.error}
  </small>{/if}
