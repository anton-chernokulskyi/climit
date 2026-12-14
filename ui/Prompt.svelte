<script>
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  export let wsl, note;
  export let dirty = false, working = false, resettable = false;
  let saved, revision, builtin = "", text = "", path = "", mode = "default";
  let preview = "", error = "", warning = "";
  const modes = { default: "Default", custom: "Custom", external: "File" };
  const request = (action) => invoke("handoff_prompt", { wsl, action });
  $: draft = mode === "custom" ? { mode, text } : mode === "external" ? { mode, path } : { mode };
  $: dirty = !!saved && (saved.mode !== draft.mode ||
    saved.text !== draft.text || saved.path !== draft.path);
  $: resettable = !!saved && saved.mode !== "default";
  $: bytes = new TextEncoder().encode(text).length;

  function clear() {
    preview = error = warning = "";
  }
  async function run(fn) {
    if (working) return;
    working = true;
    clear();
    try {
      await fn();
    } catch (e) {
      error = String(e);
    } finally {
      working = false;
    }
  }
  function load() {
    return run(async () => {
      const result = await request({ kind: "load" });
      saved = result.prompt;
      revision = result.revision;
      builtin = result.builtin;
      text = saved.text ?? builtin;
      path = saved.path ?? "";
      mode = saved.mode;
      warning = result.warning;
    });
  }
  onMount(() => { load(); });

  export function save(reset = false) {
    return run(async () => {
      const prompt = reset ? { mode: "default" } : draft;
      const result = await request({ kind: "save", prompt, revision });
      revision = result.revision;
      saved = prompt;
      mode = prompt.mode;
      if (mode === "default") {
        text = builtin;
        path = "";
      }
      note(mode === "default" ? "Default restored" : "Prompt saved");
    });
  }

  function browse() {
    run(async () => {
      const chosen = await invoke("choose_prompt");
      if (chosen) path = chosen;
    });
  }
  function togglePreview() {
    if (preview) return clear();
    run(async () => { preview = await request({ kind: "preview", prompt: draft }); });
  }
</script>

<div class="group" data-prompt>
  <p>One prompt for all providers{wsl ? " in " + wsl : ""}. Set automatic handoff per provider.</p>
  {#if saved}
    <nav aria-label="Prompt source">
      {#each Object.entries(modes) as [key, title]}
        <button class:chosen={mode === key} aria-pressed={mode === key}
          disabled={working} on:click={() => { mode = key; clear(); }}>{title}</button>
      {/each}
    </nav>
    <div class="between">
      <h4>{preview ? "Preview" : mode === "external" ? "Markdown file" : modes[mode] + " prompt"}</h4>
      <button class="blue" data-preview disabled={working} on:click={togglePreview}>
        {preview ? "Back to prompt" : "Preview"}
      </button>
    </div>
    {#if preview}
      <p>Example record and path. No handoff was created.</p>
      <div class="copy selectable" data-output>{preview}</div>
    {:else if mode === "default"}
      <div class="copy selectable">{builtin}</div>
    {:else if mode === "custom"}
      <textarea aria-label="Custom prompt" bind:value={text} on:input={clear} disabled={working}></textarea>
      <small class:error={bytes > 8192}>{bytes} / 8192 bytes</small>
    {:else}
      <input type="text" aria-label="Markdown file path" bind:value={path} on:input={clear}
        disabled={working} placeholder="~/Documents/handoff.md" />
      {#if !wsl}
        <button class="blue browse" disabled={working} on:click={browse}>Choose file…</button>
      {/if}
      <p>{wsl ? "Enter the Linux path in " + wsl + ". " : ""}Climit reads this file at each handoff. Use trusted UTF-8 text up to 8 KiB. If unavailable, the default prompt applies.</p>
    {/if}
    {#if !preview && mode !== "default"}
      <p class="selectable">Full replacement. Use <code>{"{summary_path}"}</code> for the destination and <code>{"{id}"}</code> for the record ID.</p>
    {/if}
    {#if warning}<p role="status">{warning} Using the default prompt.</p>{/if}
  {:else if working}<p>Loading prompt…</p>
  {:else}<button class="blue" on:click={load}>Try again</button>{/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
</div>

<style>
  .group { margin-top: 12px; }
  .between { margin: 15px 0 9px; }
  .between h4 { margin: 0; }
  .browse { margin-top: 9px; }
  textarea, .copy {
    font-size: 12.5px;
    line-height: 1.5;
    overflow-wrap: anywhere;
    white-space: pre-wrap;
  }
  textarea { height: 178px; resize: vertical; user-select: text; }
  .copy { max-height: 265px; overflow: auto; }
</style>
