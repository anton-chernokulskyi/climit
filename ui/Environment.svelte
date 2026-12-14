<script>
  import { invoke } from "@tauri-apps/api/core";
  export let current, busy, act;
  let distributions, message = "", loading = false;
  async function discover() {
    loading = true;
    message = "";
    distributions = [];
    try {
      distributions = await invoke("distributions");
      if (!distributions.length) message = "No WSL distributions found.";
    } catch (e) {
      message = String(e);
    } finally {
      loading = false;
    }
  }
</script>

<div class="group" data-environment>
  <h4>Environment</h4>
  <div class="truncate" title={current || "Windows"}>{current ? "WSL · " + current : "Windows"}</div>
  {#if current}
    <button class="link" disabled={busy} on:click={() => act("source", null)}>Switch to Windows</button>
  {/if}
  <button class="blue" disabled={busy || loading} on:click={discover}>
    {loading ? "Looking for WSL…" : "Find WSL distributions"}
  </button>
  {#if message}<p role="status">{message}</p>{/if}
  {#if distributions?.length || current}
    <p class="selectable">
      Selecting a distribution starts it and runs ~/.local/bin/climit as its default user.
      Each environment keeps its own settings, hooks and handoffs.
    </p>
    {#each distributions ?? [] as name}
      {#if name !== current}
        <button class="link" disabled={busy} on:click={() => act("source", name)}>
          <span class="truncate" title={name}>{name}</span><small>Connect</small>
        </button>
      {/if}
    {/each}
  {/if}
</div>
