<script>
  import { pct, when } from "./view";
  export let sample;
  export let settings = undefined;
  export let grouped = false;
  $: weeklyMarks = [
    ["Warning", settings?.warnings !== false ? sample.warn_at : null],
    ["Handoff", sample.handoff_at],
    ["Stop", settings?.enabled ? sample.stop : null],
  ];
  $: windows = [
    ["Weekly", sample.week],
    ["5 hours", sample.five_hour],
  ].filter(([, w]) => w);
</script>

{#each windows as [label, w]}
  {@const weekly = label === "Weekly"}
  {@const reset = weekly || w.used_percentage > 0 ? w.resets_at : null}
  {@const marks = (weekly ? weeklyMarks : [["Handoff", sample.five_hour_handoff_at]])
    .filter(([, value]) => Number.isFinite(value))}
  {@const hint = marks.map(([name, value]) => name + " " + pct(value)).join(" · ")}
  <div
    class="meter"
    title={reset
      ? "Resets " + new Date(reset * 1000).toLocaleString()
      : undefined}
  >
    <span>{label}</span>
    <span class="rail" role="img" aria-label={hint || label} title={hint || undefined}>
      <i style:width={Math.min(100, w?.used_percentage ?? 0) + "%"}></i>
      {#each marks as [name, value]}
        <span class="tick" data-mark={name} style:left={value + "%"}></span>
      {/each}
    </span>
    <b>{pct(w?.used_percentage)}</b>
    <small>{when(reset, weekly)}</small>
  </div>
{:else}<small>Usage · —</small>{/each}
{#if grouped && sample.error}<small class="note truncate" title={sample.error}>
    {sample.error}
  </small>{/if}
