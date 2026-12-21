<script>
  import { pct, usagePct, when, remaining } from "./view";
  export let sample;
  export let settings = undefined;
  export let countdown = true;
  export let now = undefined;
  export let detailed = false;
  export let grouped = false;
  $: weeklyMarks = [
    ["Warning", settings?.warnings !== false ? sample.warn_at : null],
    ["Handoff", sample.handoff_at],
    ["Stop", settings?.enabled ? sample.stop : null],
  ];
  $: windows = [
    ["Weekly", sample.week, true],
    ["5 hours", sample.five_hour, false],
    ...(sample.models || []).map((model) => [model.name, model, true]),
  ].filter(([, w]) => w);
</script>

{#each windows as [label, w, weekly]}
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
    <span class:truncate={w.name && !detailed} class:selectable={w.name && detailed} title={w.name}>{label}</span>
    <span class="rail" role="img" aria-label={label + " " + usagePct(w.used_percentage) + " " + hint} title={[w.used_percentage + "% used", hint].filter(Boolean).join(" · ")}>
      <i style:width={Math.min(100, w?.used_percentage ?? 0) + "%"}></i>
      {#each marks as [name, value]}
        <span class="tick" data-mark={name} style:left={value + "%"}></span>
      {/each}
    </span>
    <b class:signal={!!w.signal} class={w.signal || ""}>{usagePct(w.used_percentage)}</b>
    <small>{countdown ? remaining(reset, now) : when(reset, weekly)}</small>
  </div>
{:else}<small>Usage · —</small>{/each}
{#if grouped && sample.error}<small class="note truncate" title={sample.error}>
    {sample.error}
  </small>{/if}
