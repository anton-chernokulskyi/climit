<script>
  import { invoke } from "@tauri-apps/api/core";
  import { onMount, tick } from "svelte";
  import {
    names,
    clients,
    logos,
    when,
    pct,
    states,
    priority,
    status,
    problem,
  } from "./view";
  import Icon from "./Icon.svelte";
  import Meters from "./Meters.svelte";
  import Overview from "./Overview.svelte";
  import Details from "./Details.svelte";
  import History from "./History.svelte";
  import Handoffs from "./Handoffs.svelte";
  import Settings from "./Settings.svelte";
  import logo from "./logo.svg";
  import "./system.css";
  let automatic = localStorage.checkUpdates === "true",
    checking = false,
    available = null,
    installing = false,
    updateMessage = "";
  async function checkUpdates(silent = false) {
    if (checking || installing || data.smoke || data.channel !== "direct")
      return;
    checking = true;
    updateMessage = "";
    if (silent) localStorage.lastCheck = String(Date.now());
    try {
      const result = await invoke("check_update");
      if (result?.status === "prereleases_only") {
        available = null;
        if (!silent)
          updateMessage = "No stable release yet. Beta updates are available manually on GitHub.";
        return;
      }
      available = result;
      if (!silent) {
        if (available && page === "settings" && !dialog) openDialog("update");
        else if (!available) updateMessage = "Up to date";
      }
    } catch (e) {
      if (!silent) updateMessage = String(e);
    } finally {
      checking = false;
    }
  }
  async function installUpdate() {
    if (!available || installing) return;
    installing = true;
    try {
      await invoke("install_update", { version: available.version });
    } catch (e) {
      available = null;
      installing = false;
      closeDialog();
      updateMessage = String(e);
    } finally {
      installing = false;
    }
  }
  let data = {},
    page = "home",
    product = "claude",
    stack = [],
    dialog = "",
    busy = false,
    error = "",
    feedback = "",
    timer,
    serial = 0;
  let mode = localStorage.mode || "max",
    theme = localStorage.theme || "system",
    welcomed = !!localStorage.welcomed;
  let pauseFor = "claude",
    recordCount = 0,
    recordDetail = false,
    dropped = "",
    handoffs,
    root,
    scroll,
    focusBack,
    initial = true;
  const titles = {
    settings: "Settings",
    history: "History",
    handoffs: "Handoffs",
  };
  const tools = [
    ["history", "History"],
    ["handoff", "Handoffs"],
    ["refresh", "Refresh usage"],
    ["settings", "Settings"],
  ];
  $: ready = clients.every((c) => data[c]);
  $: visible = clients.filter((c) => data[c]?.detected || data[c]?.error);
  $: welcome = ready && page === "home" && !visible.length;
  $: current = data[product];
  $: pauses = visible.filter((c) => data[c]?.settings);
  $: thresholds = [
    ...new Set(
      visible.map((c) => (data[c]?.settings?.enabled ? data[c]?.stop : null)),
    ),
  ];
  $: alert = priority.find((k) => visible.some((id) => status(data[id]) === k));
  $: problemId = visible.find((id) => problem(data[id]));
  $: alertId = visible.find((id) => status(data[id]) === alert && alert);
  $: document.documentElement.dataset.theme = theme;
  function note(text) {
    feedback = text;
    clearTimeout(timer);
    timer = setTimeout(() => (feedback = ""), 1900);
  }
  function setTheme(t) {
    theme = localStorage.theme = t;
  }
  function setMode(m) {
    mode = localStorage.mode = m;
    act("mode", m);
  }
  function hide() {
    invoke("action", { name: product, key: "hide", value: true }).catch(
      (e) => (error = String(e)),
    );
  }
  async function poll() {
    const seq = ++serial;
    try {
      const next = await invoke("snapshot", { history: page === "history" });
      if (seq !== serial) return;
      data = next;
      if (
        automatic &&
        Date.now() - Number(localStorage.lastCheck || 0) > 86400000
      )
        checkUpdates(true);
      if (next.dropped) {
        dropped = next.dropped;
        if (page !== "handoffs") go("handoffs");
      }
      if (data.smoke && initial && clients.every((id) => data[id])) {
        initial = false;
        await tick();
        const { smoke } = await import("./smoke");
        await smoke(data, go, back, openDialog, () => saving);
      }
    } catch (e) {
      error = String(e);
      if (data.smoke)
        await invoke("action", {
          key: "smoke_error",
          name: product,
          value: error,
        });
    }
  }
  // Keep the steppers responsive even when a WSL round trip is slow.
  // Only the final pending value for each control needs another write.
  let drafts = {}, saving;
  const edits = new Map();
  async function flushSteps() {
    try {
      do {
        while (edits.size) {
          const [id, action] = edits.entries().next().value;
          edits.delete(id);
          try {
            await invoke("action", action);
          } catch (e) {
            error = String(e);
            scroll.scrollTop = 0;
          }
        }
        await poll();
      } while (edits.size);
    } finally {
      drafts = {};
      saving = null;
    }
  }
  async function act(key, value = true, name = product) {
    if (busy) return;
    const action = { name, key, value, wsl: data.wsl ?? null };
    error = "";
    if (["stop", "warn_gap", "pace_slack"].includes(key)) {
      drafts[name] = { ...drafts[name], [key]: value };
      edits.set(name + "/" + key, action);
      saving ??= flushSteps();
      return saving;
    }
    busy = true;
    try {
      if (saving) await saving;
      await invoke("action", action);
      if (key === "quit") return;
      await poll();
      if (key === "source") {
        dropped = feedback = "";
        await open("home");
      }
      if (["defaults", "pause_until"].includes(key)) closeDialog();
      if (key === "retry" || key === "refresh")
        note(
          (key === "retry" ? [name] : visible).some((id) => data[id]?.error)
            ? "Check provider details"
            : "Usage updated",
        );
      if (["hook", "status"].includes(key))
        note("Restart " + names[name] + " to apply");
      return true;
    } catch (e) {
      error = String(e);
      if (key === "source") scroll.scrollTop = 0;
      await poll();
    } finally {
      busy = false;
    }
  }
  async function go(to, id = product) {
    const previous = stack.at(-1);
    if (previous?.page === to && previous.product === id) return pop();
    stack.push({
      page,
      product,

      index: [...root.querySelectorAll("button,select,input")].indexOf(
        document.activeElement,
      ),
      scroll: scroll.scrollTop,
    });
    page = to;
    product = id;
    error = "";
    dialog = "";
    if (page === "history") {
      if (!visible.includes(product)) product = visible[0] || "claude";
      poll();
    }
    await tick();
    scroll.scrollTop = 0;
    root.focus({ preventScroll: true });
  }
  function back() {
    if (dialog) return closeDialog();
    if (page === "handoffs" && handoffs) return handoffs.back();
    pop();
  }
  async function pop() {
    if (!stack.length) return hide();
    const prev = stack.pop();
    page = prev.page;
    product = prev.product;
    error = "";
    if (page === "history") poll();
    await tick();
    scroll.scrollTop = prev.scroll;
    const target = root.querySelectorAll("button,select,input")[prev.index];
    (target || root).focus({ preventScroll: true });
  }
  async function openDialog(kind) {
    if (kind === "pause")
      pauseFor = pauses.includes(product) ? product : pauses[0] || "claude";
    focusBack = document.activeElement;
    dialog = kind;
    error = "";
    await tick();
    root.querySelector(".sheet button:not(:disabled), .sheet select")?.focus();
  }
  function closeDialog() {
    if (installing) return;
    dialog = "";
    error = "";
    tick().then(() => focusBack?.focus());
  }
  async function open(pageId) {
    stack = [];
    dialog = "";
    page = "home";
    error = "";
    product = visible[0] || "claude";
    await tick();
    scroll.scrollTop = 0;
    if (pageId === "pause") openDialog("pause");
    else if (pageId !== "home") go(pageId);
    poll();
  }
  function keyboard(e) {
    if (e.key === "Escape") {
      e.preventDefault();
      back();
    }
    if (dialog && e.key === "Tab") {
      const items = [
        ...root.querySelectorAll(
          ".sheet button:enabled,.sheet input:enabled,.sheet select:enabled",
        ),
      ];
      if (document.activeElement === (e.shiftKey ? items[0] : items.at(-1))) {
        e.preventDefault();
        (e.shiftKey ? items.at(-1) : items[0])?.focus();
      }
    }
  }
  onMount(() => {
    window.climitOpen = open;
    window.climitDrop = poll;
    let last = 0;
    const resize = () => {
      const height = Math.ceil(
        [...root.querySelectorAll("header,.content,footer")].reduce(
          (sum, n) => sum + n.getBoundingClientRect().height,
          0,
        ),
      );
      const target = Math.min(
        554,
        Math.max(
          height,
          (root.querySelector(".sheet")?.scrollHeight || 0) + 30,
        ),
      );
      if (target !== last) {
        last = target;
        invoke("fit", { height: target }).catch((e) => (error = String(e)));
      }
    };
    const observer = new ResizeObserver(resize);
    const watch = () => {
      observer.disconnect();
      root
        .querySelectorAll("header,.content,footer,.sheet")
        .forEach((n) => observer.observe(n));
    };
    const mutations = new MutationObserver(watch);
    mutations.observe(root, { childList: true, subtree: true });
    watch();
    invoke("action", { name: product, key: "mode", value: mode }).catch(
      (e) => (error = String(e)),
    );
    poll();
    const loop = setInterval(() => {
      if (!saving && (!document.hidden || data.smoke)) poll();
    }, 2500);
    return () => {
      clearInterval(loop);
      clearTimeout(timer);
      observer.disconnect();
      mutations.disconnect();
    };
  });
</script>

<svelte:window on:keydown={keyboard} />
<div class="panel" bind:this={root} tabindex="-1">
  <header inert={!!dialog}>
    {#if page === "home"}
      {#if data.wsl}<span class="truncate" title={data.wsl}>WSL · {data.wsl}</span>{:else}Climit{/if}
      <aside>
        {#each tools as [key, title]}
          <button
            aria-label={title}
            {title}
            class:busy={key === "refresh" && busy}
            disabled={key === "refresh" && busy}
            on:click={() =>
              key === "refresh"
                ? act("refresh")
                : go(
                    key === "handoff" ? "handoffs" : key,
                    visible[0] || "claude",
                  )}
          >
            <Icon name={key} size={17} />
          </button>
        {/each}
      </aside>
    {:else}
      <button class="back" on:click={back} aria-label="Back">
        <Icon name="back" size={19} />
        {#if ["profile", "details"].includes(page)}<img
            src={logos[product]}
            class={product}
            alt=""
          />{names[product]}{:else}{titles[page]}{/if}
      </button>
      {#if page === "history"}<small>
          30 days
        </small>{:else if page === "handoffs"}{#if recordDetail}<small>
            Local only
          </small>{:else}<aside>
            <button
              title="Refresh handoffs"
              aria-label="Refresh handoffs"
              on:click={() => handoffs.refresh()}
            >
              <Icon name="refresh" />
            </button>
          </aside>{/if}{/if}
    {/if}
  </header>
  <div class="scroll" bind:this={scroll} inert={!!dialog}>
    <div class="content">
      {#if error && !dialog}<p class="error" role="alert">{error}</p>{/if}
      {#key page}
        <div class="enter" class:inside={page !== "home" || welcome}>
          {#if page === "home"}
            {#if data.wsl && clients.every((c) => data[c]?.bridge_error)}
              <div class="group">
                <h4>WSL unavailable</h4>
                <p>{data.claude.error}</p>
                <button class="blue" on:click={() => go("settings")}>Change environment</button>
              </div>
            {:else if welcome}
              <div class="welcome">
                <img src={logo} width="46" alt="" />
                <h1>No clients found</h1>
                <p>
                  Open a supported client and sign in, then check again.
                  Monitoring works without hooks.
                </p>
                {#if data.windows}
                  <button class="blue" on:click={() => go("settings")}>
                    {data.wsl ? "Change environment" : "Connect to WSL"}
                  </button>
                {/if}
                {#each clients as id}<button
                    class="link"
                    on:click={() => go("profile", id)}
                  >
                    <img src={logos[id]} class={id} alt="" />{names[id]}<small>
                      Set up
                    </small><Icon name="right" />
                  </button>{/each}
                <button
                  class="primary"
                  disabled={busy}
                  on:click={() => act("refresh")}
                >
                  {busy ? "Checking…" : "Check again"}
                </button>
              </div>
            {:else if !ready && !visible.length}<div class="group">
                <div class="readings"><Meters sample={{}} /></div>
              </div>
            {:else}<Overview {data} {visible} {go} />{/if}
          {:else if page === "history"}<History {data} {visible} bind:product />
          {:else if page === "handoffs"}<Handoffs
              bind:this={handoffs}
              bind:count={recordCount}
              bind:detail={recordDetail}
              windows={data.windows}
              wsl={data.wsl ?? null}
              bind:dropped
              dismiss={pop}
            />
          {:else if page === "details"}<Details
              s={current}
              {product}
              {go}
              {busy}
              {act}
            />
          {:else}<Settings
              draft={drafts[product]}
              s={current}
              {product}
              {page}
              {go}
              {act}
              {busy}
              {data}
              {mode}
              {theme}
              {setTheme}
              {setMode}
              {automatic}
              {checking}
              {available}
              {updateMessage}
              check={() => (available ? openDialog("update") : checkUpdates())}
              setAutomatic={(value) => {
                automatic = value;
                localStorage.checkUpdates = String(value);
              }}
            />{/if}
        </div>
      {/key}
    </div>
  </div>
  <footer inert={!!dialog}>
    {#if page === "settings" || welcome}
      <span>Climit {data.version}</span><button on:click={() => act("quit")}>
        Quit Climit
      </button>
    {:else if page === "profile"}
      <button
        disabled={!current?.settings}
        on:click={() => openDialog("integration")}
      >
        Integrations <Icon name="right" size={13} />
      </button>
      <button
        disabled={busy || !current?.settings}
        on:click={() => openDialog("defaults")}
      >
        Reset to defaults
      </button>
    {:else if page === "history"}
      <span>Hourly samples</span><button
        disabled={!visible.length}
        on:click={() => go("details", product)}
      >
        View details
      </button>
    {:else if page === "handoffs"}
      <span>
        {recordDetail
          ? "Local record"
          : recordCount + " local record" + (recordCount === 1 ? "" : "s")}
      </span><button on:click={() => open("home")}> Done </button>
    {:else if page === "details"}
      <button on:click={() => go("handoffs")}>Handoffs</button>
      {#if current?.paused_until}<button on:click={() => act("pause_until", 0)}>
          Resume
        </button>
      {:else if current?.settings}<button on:click={() => openDialog("pause")}>
          Pause guard
        </button>{/if}
    {:else if busy || !ready}<span>Checking usage…</span>
    {:else if alert === "paused"}
      <span>Paused until {when(data[alertId]?.paused_until)}</span><button
        on:click={() => act("pause_until", 0, alertId)}
      >
        Resume
      </button>
    {:else if alert && alert !== "off"}
      <span class={alert}>{states[alert]}</span>
      {#if alert === "stale" && !data[alertId]?.retry_at}<button
          on:click={() => act("retry", true, alertId)}
        >
          Retry
        </button>
      {:else if alert === "handoff"}<button on:click={() => go("handoffs")}>
          Handoffs
        </button>
      {:else}<button on:click={() => go("details", alertId)}>
          Details
        </button>{/if}
    {:else if problemId}<span>{data[problemId].retry_at && problem(data[problemId]) === "Rate limited"
          ? "Auto-retry after " + when(data[problemId].retry_at)
          : problem(data[problemId])}</span><button
        on:click={() => go("details", problemId)}
      >
        Details
      </button>
    {:else}<span>
        {thresholds.length === 1 && thresholds[0]
          ? "Weekly stop · " + pct(thresholds[0])
          : alert === "off"
            ? "Guard off"
            : "Limits by provider"}
      </span>
      <button disabled={!pauses.length} on:click={() => openDialog("pause")}>
        <Icon name="pause" size={14} />Pause guard
      </button>{/if}
  </footer>
  {#if dialog}
    <button
      class="shade"
      aria-label="Close"
      tabindex="-1"
      on:click={closeDialog}
    ></button>
    <div
      class="sheet enter"
      role="dialog"
      aria-modal="true"
      aria-label={dialog}
    >
      {#if error}<p class="error" role="alert">{error}</p>{/if}
      {#if dialog === "update" && available}
        <h3>Climit {available.version}</h3>
        <p class="selectable" style="white-space:pre-wrap">
          {available.notes || "A new version is available."}
        </p>
        <button class="primary" disabled={installing} on:click={installUpdate}>
          {installing ? "Installing…" : "Update and restart"}
        </button>
      {:else if dialog === "pause"}
        <h3>Pause guard</h3>
        {#if pauses.length}
          <p>Monitoring stays on.</p>
          <label>
            Provider<select bind:value={pauseFor}>
              {#each pauses as id}<option value={id}>{names[id]}</option>{/each}
            </select>
          </label>
          {#each [[900, "15 minutes"], [3600, "1 hour"], [86400, "24 hours"]] as [duration, text]}
            <button
              class="link"
              disabled={busy}
              on:click={() =>
                act(
                  "pause_until",
                  Math.floor(Date.now() / 1000) + duration,
                  pauseFor,
                )}
            >
              {text}<small>
                Until {when(Date.now() / 1000 + duration, duration === 86400)}
              </small><Icon name="right" />
            </button>
          {/each}
          {#if data[pauseFor]?.paused_until}<button
              class="link"
              on:click={() => act("pause_until", 0, pauseFor)}
            >
              Resume
            </button>{/if}
        {:else}<p>No configured clients available.</p>{/if}
      {:else if dialog === "integration"}
        <Settings
          s={current}
          {product}
          page="integration"
          {go}
          {act}
          {busy}
          {data}
          {mode}
          {theme}
          {setTheme}
          {setMode}
        />
      {:else}
        <h3>Reset {names[product]}?</h3>
        <p>
          Restore the weekly guard, budget, notifications and handoff switch.
          Keep hooks, pauses and saved records.
        </p>
        <button
          class="primary"
          disabled={busy}
          on:click={() => act("defaults")}
        >
          Reset to defaults
        </button>
      {/if}
      <button class="blue" disabled={installing} on:click={closeDialog}>
        {dialog === "update"
          ? "Later"
          : dialog === "integration"
            ? "Done"
            : "Cancel"}
      </button>
    </div>
  {/if}
  {#if feedback}<div class="feedback" role="status">{feedback}</div>{/if}
</div>
