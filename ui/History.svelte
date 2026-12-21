<script>
  import { names, pct, usagePct, pools, poolName } from "./view";
  export let data;
  export let visible;
  export let product;
  let pool = "";
  $: groups = pools(data[product]).filter(Boolean);
  $: sample = groups.find((g) => g.id === pool) || groups[0];
  $: rows = (sample?.history || []).filter(
    (r) => Array.isArray(r) && Number.isFinite(r[0]) && Number.isFinite(r[1]),
  );
  function series(points) {
    const start = points[0][0],
      span = Math.max(1, points.at(-1)[0] - start);
    return points
      .map(
        ([t, p, r], i) =>
          (i && points[i - 1][2] === r ? "L" : "M") +
          ((t - start) / span) * 300 +
          " " +
          (100 - p),
      )
      .join(" ");
  }
  const date = (point) =>
    new Date(point[0] * 1000).toLocaleDateString(undefined, {
      day: "numeric",
      month: "short",
    });
</script>

<nav>
  {#each visible as id}<button
      class:chosen={product === id}
      aria-pressed={product === id}
      on:click={() => {
        product = id;
        pool = "";
      }}
    >
      {id === "claude" ? "Claude" : names[id]}
    </button>{/each}
</nav>
{#if groups.length > 1}<nav>
    {#each groups as g}<button
        class:chosen={g === sample}
        aria-pressed={g === sample}
        on:click={() => (pool = g.id)}
      >
        {poolName(g)}
      </button>{/each}
  </nav>{/if}
<div class={"group " + product}>
  <h4>Weekly usage</h4>
  <div class="hero">
    {usagePct(sample?.week?.used_percentage)} <small>used this week</small>
  </div>
  {#if sample?.history_error}<p class="error">{sample.history_error}</p>{/if}
  {#if rows.length > 1}
    <svg
      class="graph"
      viewBox="-4 -4 308 108"
      aria-label="Weekly percentage over 30 days"
      role="img"
    >
      <path d="M0 0H300M0 50H300M0 100H300" stroke="var(--line)" />
      <path
        d={series(rows)}
        stroke="var(--c)"
        stroke-width="2"
        fill="none"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
      {#each rows as row, i}{#if i === rows.length - 1 || row[2] !== rows[i + 1][2]}
          <circle
            cx={((row[0] - rows[0][0]) /
              Math.max(1, rows.at(-1)[0] - rows[0][0])) *
              300}
            cy={100 - row[1]}
            r="2.4"
            fill="var(--c)"
          />{/if}{/each}
    </svg>
    <div class="between">
      <small>{date(rows[0])}</small><small>{date(rows.at(-1))}</small>
    </div>
  {:else}<p>
      {data[product]?.settings?.history === false
        ? "History is disabled."
        : "History appears after two hourly samples."}
    </p>{/if}
</div>
<div class="group">
  <h4>Forecast</h4>
  <div class="metrics">
    <div>At reset<strong>{pct(sample?.forecast)}</strong></div>
    <div>Weekly stop<strong>{pct(sample?.stop)}</strong></div>
  </div>
  <p>
    Based on average usage since the weekly reset. Available after the first
    hour.
  </p>
</div>
