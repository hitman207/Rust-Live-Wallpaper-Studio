<script lang="ts">
  import { onMount } from "svelte";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { store } from "../../store.svelte";

  let visible = $state(false);

  onMount(() => {
    let disposed = false;
    void getCurrentWebview().onDragDropEvent((event) => {
      if (disposed) return;
      const payload = event.payload;
      if (payload.type === "enter" || payload.type === "over") visible = true;
      else {
        visible = false;
        if (payload.type === "drop") void store.importPaths(payload.paths);
      }
    });
    return () => {
      disposed = true;
    };
  });
</script>

{#if visible}
  <div class="overlay">
    <div class="inner">Drop to import into your library</div>
  </div>
{/if}

<style>
  .overlay {
    position: fixed;
    inset: 0;
    z-index: 300;
    display: grid;
    place-items: center;
    background: rgb(10 12 15 / 0.85);
    pointer-events: none;
  }
  .inner {
    padding: 40px 60px;
    border: 2px dashed var(--accent, #e6b450);
    border-radius: var(--radius-lg, 12px);
    color: var(--text, #e8ebef);
    font: 500 18px var(--font-display, sans-serif);
  }
</style>
