<script>
  export let cfg, busy, act;
  let track, drag, focused, controls = {};
  $: warning = Math.max(0, cfg.stop - cfg.warn_gap);
  $: handoff = Math.max(0, cfg.stop - cfg.handoff.gap);
  $: off = cfg.handoff.enabled === false;
  $: ordered = off ? warning < cfg.stop : warning < handoff && handoff < cfg.stop;
  $: points = [
    { key: "warn_gap", title: "Warning", min: 0, max: (off ? cfg.stop : handoff) - 1,
      value: warning },
    { key: "handoff_gap", title: "Handoff", min: warning + 1, max: cfg.stop - 1,
      value: handoff, off },
    { key: "stop", title: "Stop", min: (off ? warning : handoff) + 1, max: 100,
      value: cfg.stop },
  ].map(p => drag?.key === p.key ? { ...p, value: drag.value } : p);
  $: stop = points[2].value;

  // Older profiles can contain coincident or reversed thresholds.
  $: fixedStop = Math.max(cfg.stop, off ? 1 : 2);
  $: fixedHandoff = off ? fixedStop : Math.max(1, Math.min(handoff, fixedStop - 1));
  $: fixedWarning = Math.min(warning, fixedHandoff - 1);

  // Separate nearby handles vertically without distorting their percentages.
  function offset(point, all) {
    const enabled = all.filter(p => !p.off);
    const near = enabled.filter(p => Math.abs(p.value - point.value) < 5);
    if (enabled.length === 3 && enabled.some(p =>
      enabled.every(q => Math.abs(q.value - p.value) < 5)))
      return (enabled.indexOf(point) - 1) * 15;
    return (near.indexOf(point) - (near.length - 1) / 2) * 15;
  }
  function commit(key, value) {
    drag = null;
    save(key === "warn_gap" ? value : warning,
      key === "handoff_gap" ? value : handoff,
      key === "stop" ? value : cfg.stop);
  }
  function save(warn, at, end) {
    act("weekly", { stop: end, warn_gap: end - warn,
      handoff_gap: off ? null : end - at });
  }
  function start(e) {
    if (!ordered || busy || drag?.id != null || e.button !== 0 || !e.isPrimary) return;
    const rect = track.getBoundingClientRect();
    const x = e.clientX - rect.left;
    const y = e.clientY - rect.top - rect.height / 2;
    const distance = p => Math.hypot(x - rect.width * p.value / 100, y - offset(p, points));
    const available = points.filter(p => !p.off);
    const nearest = available.sort((a, b) => distance(a) - distance(b))[0];
    const hit = distance(nearest) <= 11;
    const p = hit ? nearest : available.find(p => p.key === focused) || nearest;
    e.preventDefault();
    track.setPointerCapture(e.pointerId);
    controls[p.key].focus({ preventScroll: true });
    drag = { ...p, id: e.pointerId, initial: p.value,
      left: rect.left + (hit ? x - rect.width * p.value / 100 : 0), width: rect.width };
    move(e);
  }
  function move(e) {
    if (drag?.id !== e.pointerId) return;
    const value = Math.round((e.clientX - drag.left) * 100 / drag.width);
    drag.value = Math.max(drag.min, Math.min(drag.max, value));
  }
  function finish(e) {
    if (drag?.id !== e.pointerId) return;
    move(e);
    if (drag.value !== drag.initial) commit(drag.key, drag.value);
    else drag = null;
  }
</script>

<div class="limits" class:busy>
  <div class="legend">
    {#each points as p}
      <label for={"limit-" + p.key} class:chosen={focused === p.key} data-key={p.key}>
        <span>{p.title}</span>
        <strong>{p.off ? "Off" : p.value + "%"}</strong>
      </label>
    {/each}
  </div>
  <div class="track" role="group" aria-label="Weekly thresholds" bind:this={track}
    on:pointerdown={start} on:pointermove={move} on:pointerup={finish}
    on:lostpointercapture={() => drag = null}>
    <div class="line" style:--stop={stop + "%"}></div>
    {#each points as p}
      {#if !p.off}
        <div class="point" data-key={p.key} class:chosen={focused === p.key}
          style:left={p.value + "%"} style:--y={offset(p, points) + "px"}>
          {#if ordered}
            <input type="range" id={"limit-" + p.key} bind:this={controls[p.key]}
              aria-label={p.title} aria-valuetext={p.value + "%"}
              min={p.min} max={p.max} value={p.value} step="1" disabled={busy}
              on:focus={() => focused = p.key} on:blur={() => { focused = null; drag = null; }}
              on:input={(e) => drag = { key: p.key, value: e.currentTarget.valueAsNumber }}
              on:change={(e) => commit(p.key, e.currentTarget.valueAsNumber)} />
          {/if}
        </div>
      {/if}
    {/each}
  </div>
  <div class="ticks" aria-hidden="true">
    {#each [0, 25, 50, 75, 100] as n}<small>{n}%</small>{/each}
  </div>
  {#if !ordered}
    <p>Weekly limits must be at least 1% apart and in order.</p>
    <button disabled={busy} on:click={() => save(fixedWarning, fixedHandoff, fixedStop)}>
      Apply {fixedWarning}% → {off ? "" : fixedHandoff + "% → "}{fixedStop}%
    </button>
  {/if}
</div>

<style>
  .limits { margin: 8px 0 4px; }
  [data-key="warn_gap"] { --color: #e49726; }
  [data-key="handoff_gap"] { --color: var(--d); }
  [data-key="stop"] { --color: var(--red); }
  .legend, .ticks { display: flex; justify-content: space-between; }
  label {
    display: block;
    cursor: pointer;
    padding: 3px 6px;
    margin: 0 -6px;
    border-radius: 7px;
    font-size: 12px;
    color: var(--sub);
  }
  label:hover, label.chosen { background: var(--hover); }
  label span::before {
    content: "";
    display: inline-block;
    margin-right: 5px;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--color);
  }
  label strong {
    display: block;
    color: var(--ink);
    font-size: 17px;
    font-weight: 550;
    margin: 2px 0 0 12px;
  }
  .track {
    position: relative;
    margin: 0 9px;
    height: 46px;
    touch-action: none;
    cursor: pointer;
  }
  .line {
    position: absolute;
    top: calc(50% - 2.5px);
    height: 5px;
    width: 100%;
    border-radius: 5px;
    background: linear-gradient(to right, var(--blue) var(--stop), var(--track) var(--stop));
  }
  .point {
    position: absolute;
    top: 50%;
    transform: translate(-50%, calc(-50% + var(--y)));
    background: var(--color);
    width: 14px;
    height: 14px;
    border: 2px solid var(--top);
    box-shadow: 0 1px 3px #0003;
    border-radius: 50%;
    pointer-events: none;
    transition: box-shadow 100ms;
  }
  .point.chosen {
    z-index: 1;
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--color) 24%, transparent), 0 1px 3px #0003;
  }
  input { opacity: 0; width: 100%; height: 100%; margin: 0; }
  .ticks { margin-top: -6px; }
  small { font-size: 10px; }
  .busy { pointer-events: none; }
</style>
