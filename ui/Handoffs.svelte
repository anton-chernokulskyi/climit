<script>
  import { invoke } from "@tauri-apps/api/core";
  import { onMount, tick } from "svelte";
  import { names, logos } from "./view";
  import Icon from "./Icon.svelte";
  export let dropped = "",
    dismiss,
    windows = false,
    wsl = null,
    count = 0,
    detail = false;
  let query = "",
    project = "",
    provider = "",
    rows = [],
    selected,
    doc,
    message = "",
    loading = true,
    manual = false,
    field,
    copyLabel = "Copy summary",
    request = 0,
    limit = 40,
    anchor,
    previousTop = 0,
    timer;
  const label = (r) =>
    r.ready
      ? "Summary ready"
      : ["on_handoff", "handoff"].includes(r.event)
        ? "Summary requested"
        : "Snapshot only";
  const short = (path) => path.split(/[\\/]/).filter(Boolean).at(-1) || path;
  const product = (r) =>
    Object.hasOwn(names, r.product) ? names[r.product] : "Manual";
  const date = (r) => new Date(r.created_at * 1000);
  const time = (r) =>
    date(r).toLocaleTimeString(undefined, {
      hour: "2-digit",
      minute: "2-digit",
      hourCycle: "h23",
    });
  function day(r) {
    const d = date(r),
      today = new Date();
    if (d.toDateString() === today.toDateString()) return "Today";
    today.setDate(today.getDate() - 1);
    return d.toDateString() === today.toDateString() ? "Yesterday" : "Earlier";
  }
  const unique = (items) => [...new Set(items)].sort();
  $: projects = unique(rows.map((r) => r.project));
  $: duplicates = new Set(
    projects.map(short).filter((name, i, all) => all.indexOf(name) !== i),
  );
  $: providers = unique(rows.map(product));
  $: search = query.toLowerCase().trim();
  $: filtered = rows.filter(
    (r) =>
      (!project || r.project === project) &&
      (!provider || product(r) === provider) &&
      [r.project, r.branch, r.id, r.session, product(r)]
        .join(" ")
        .toLowerCase()
        .includes(search),
  );
  $: count = filtered.length;
  $: detail = !!selected;
  $: if (dropped) {
    const path = dropped;
    dropped = "";
    refresh(path);
  }
  function reset() {
    query = project = provider = "";
    limit = 40;
  }
  export function back() {
    request++;
    loading = false;
    message = "";
    if (!selected) return dismiss();
    selected = null;
    doc = null;
    tick().then(() => {
      anchor.closest(".scroll").scrollTop = previousTop;
      anchor
        .querySelector('[data-id="' + lastId + '"]')
        ?.focus({ preventScroll: true });
    });
  }
  let lastId = "";
  export async function refresh(path = "") {
    const seq = ++request;
    message = "";
    loading = true;
    try {
      const result = await invoke("records", { wsl, folder: null, id: null });
      if (seq !== request) return;
      rows = result.records;
      selected = null;
      doc = null;
      if (path) {
        reset();
        const scoped = await invoke("records", { wsl, folder: path, id: null });
        if (seq !== request) return;
        if (rows.some((r) => r.project === scoped.folder))
          project = scoped.folder;
        else message = "No records for this worktree. Showing all projects.";
      } else {
        if (!rows.some((r) => r.project === project)) project = "";
        if (!rows.some((r) => product(r) === provider)) provider = "";
      }
    } catch (e) {
      if (seq === request) message = String(e);
    } finally {
      if (seq === request) loading = false;
    }
  }
  async function open(r) {
    const seq = ++request;
    message = "";
    loading = true;
    manual = false;
    copyLabel = "Copy summary";
    clearTimeout(timer);
    try {
      const res = await invoke("records", { wsl, folder: r.project, id: r.id });
      if (seq !== request) return;
      previousTop = anchor.closest(".scroll").scrollTop;
      lastId = r.id;
      selected = { ...r, ready: !!res.summary };
      doc = res;
      await tick();
      anchor.closest(".scroll").scrollTop = 0;
      anchor.focus({ preventScroll: true });
    } catch (e) {
      if (seq === request) message = String(e);
    } finally {
      if (seq === request) loading = false;
    }
  }
  async function copy() {
    const seq = request;
    try {
      await navigator.clipboard.writeText(doc.summary);
      if (seq !== request) return;
      copyLabel = "Copied ✓";
      timer = setTimeout(() => (copyLabel = "Copy summary"), 2000);
    } catch {
      if (seq === request) {
        manual = true;
        await tick();
        field?.select();
      }
    }
  }
  export async function reveal() {
    message = "";
    try {
      await invoke("reveal", { wsl, folder: selected?.project ?? null, id: selected?.id ?? null });
    } catch (e) {
      message = String(e);
    }
  }
  onMount(() => {
    if (!request) refresh();
    return () => {
      request++;
      clearTimeout(timer);
    };
  });
</script>

<div class="journal" tabindex="-1" bind:this={anchor}>
  {#if message}<p role="alert" class="error">{message}</p>{/if}
  {#if selected}
    <div class="group">
      <h3 class="heading">
        {#if Object.hasOwn(logos, selected.product)}<img
            src={logos[selected.product]}
            class={selected.product}
            alt=""
          />{/if}{short(selected.project)}
      </h3>
      <p>{product(selected)} · {date(selected).toLocaleString()}</p>
      <strong class:ready={selected.ready}>{label(selected)}</strong>
      <p class="selectable">
        {selected.project}<br />Branch · {selected.branch || "—"}<br
        />{selected.session
          ? "Session · " + selected.session
          : "Record · " + selected.id}
      </p>
    </div>
    {#if doc.summary}
      <div class="group">
        <h4>Saved summary</h4>
        {#if manual}<textarea
            aria-label="Select and copy the summary"
            bind:this={field}
            readonly
            value={doc.summary}></textarea>
          <p>Select and copy the summary manually.</p>
        {:else}
          <button class="primary" on:click={copy} aria-live="polite">
            {copyLabel}
          </button>
          <pre>{doc.summary}</pre>
        {/if}
      </div>
    {:else if doc.summary_error}<p class="error">
        The summary could not be read. Check the original file.
      </p>
    {:else}<p>No summary has been saved for this record.</p>{/if}
    <details open={!doc.summary}>
      <summary>Technical snapshot</summary>
      <p class="selectable">Commit · {selected.commit || "Unknown"}</p>
      <pre>{doc.changes ?? "Changed paths unavailable"}</pre>
    </details>
    {#if !wsl}<button class="blue" on:click={reveal}>
      Show in {windows ? "Explorer" : "Finder"}
    </button>{/if}
  {:else}
    <div class="filters">
      <input
        type="search"
        aria-label="Search handoffs"
        placeholder="Search project, branch or session"
        bind:value={query}
        on:input={() => (limit = 40)}
      />
      <div class="between">
        <select
          aria-label="Project"
          title={project || "All projects"}
          bind:value={project}
          on:change={() => (limit = 40)}
        >
          <option value="">All projects</option>
          {#each projects as path}<option value={path}>
              {duplicates.has(short(path)) ? path : short(path)}
            </option>{/each}
        </select>
        <select
          aria-label="Provider"
          bind:value={provider}
          on:change={() => (limit = 40)}
        >
          <option value="">
            All providers
          </option>{#each providers as name}<option>{name}</option>{/each}
        </select>
      </div>
    </div>
    {#if loading}<p role="status">Loading records…</p>
    {:else if !rows.length}<div class="group">
        <h3>No handoffs yet</h3>
        <p>
          Run <code class="selectable">climit handoff</code> in a project or enable
          automatic handoff and its tool hook in Settings. Saved records from all
          projects appear here.
        </p>
      </div>
    {:else if !count}<p>No matching records.</p>
      <button class="blue" on:click={reset}>Clear filters</button>{/if}
    {#each filtered.slice(0, limit) as r, i (r.project + r.id)}
      {#if i === 0 || day(filtered[i - 1]) !== day(r)}<h4>{day(r)}</h4>{/if}
      <button
        class="link record"
        data-id={r.id}
        on:click={() => open(r)}
        title={r.project + " · " + (r.session || r.id)}
      >
        {#if Object.hasOwn(logos, r.product)}<img
            src={logos[r.product]}
            class={r.product}
            alt=""
          />{:else}<Icon name="handoff" size={18} />{/if}
        <span class="record-body">
          <span class="between">
            <b class="truncate">{short(r.project)}</b><small>
              {day(r) === "Earlier"
                ? date(r).toLocaleDateString(undefined, {
                    month: "short",
                    day: "numeric",
                  })
                : time(r)}
            </small>
          </span>
          <small class="truncate">
            {product(r)} · {r.branch || "No branch"} · {String(
              r.session || r.id,
            ).slice(0, 8)}
          </small>
          <small
            class="signal"
            class:ready={r.ready}
            class:pending={label(r) === "Summary requested"}
          >
            {label(r)}
          </small>
        </span><Icon name="right" size={13} />
      </button>
    {/each}
    {#if count > limit}<button class="blue" on:click={() => (limit += 40)}>
        Show more
      </button>{/if}
  {/if}
</div>

<style>
  .journal {
    outline: none;
  }
  .filters {
    padding-top: 14px;
  }
  input[type="search"] {
    width: 100%;
    border: none;
    border-radius: 8px;
    background: var(--hover);
    box-shadow: inset 0 0 0 1px var(--line);
    padding: 7px 9px;
    font-size: 12px;
  }
  .filters select {
    width: 50%;
    min-width: 0;
  }
  .journal > h4 {
    margin: 16px 0 3px;
  }
  .record {
    padding: 10px 0;
  }
  .record-body {
    flex: 1;
    min-width: 0;
  }
  .record-body .between {
    margin: 0 0 2px;
    font-size: 13px;
  }
  b {
    font-weight: 550;
  }
  .between small {
    white-space: nowrap;
  }
  .signal {
    margin-top: 3px;
  }
  .signal:before {
    content: "";
    display: inline-block;
    width: 6px;
    height: 6px;
    background: currentColor;
    border-radius: 50%;
    margin: 0 5px 1px 0;
  }
  .ready {
    color: light-dark(#19754b, #78d6a5);
  }
  .pending {
    color: var(--orange);
  }
  summary {
    cursor: pointer;
    font-weight: 550;
  }
  details {
    border-top: 1px solid var(--line);
    padding: 12px 0;
  }
  .heading {
    display: flex;
    align-items: center;
  }
</style>
