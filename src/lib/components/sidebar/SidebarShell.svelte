<script lang="ts">
  import { store } from "../../store.svelte";
  import Sidebar from "./Sidebar.svelte";
  import TopBar from "./TopBar.svelte";
  import WallpaperGrid from "./WallpaperGrid.svelte";
  import StatusStrip from "./StatusStrip.svelte";
  import Inspector from "../shared/Inspector.svelte";
  import SettingsView from "../shared/SettingsView.svelte";
  import AutoRotationPanel from "../shared/AutoRotationPanel.svelte";

  const showInspector = $derived(
    (store.selectedId !== null || store.remotePreview !== null) &&
      store.route.view !== "settings" &&
      store.route.view !== "auto",
  );
  const inspectorVariant = $derived(store.remotePreview ? "remote" : "library");

  function onKeydown(event: KeyboardEvent) {
    if (event.key === "Escape") {
      if (store.previewOpen) store.closePreview();
      else store.clearSelection();
      return;
    }
    if (event.key === "/" && !event.ctrlKey && !event.metaKey && !event.altKey) {
      const active = document.activeElement as HTMLElement | null;
      if (active?.tagName === "INPUT" || active?.tagName === "TEXTAREA" || active?.isContentEditable) {
        return;
      }
      event.preventDefault();
      window.dispatchEvent(new CustomEvent("ws-focus-search"));
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

<div class="shell">
  <aside class="side" aria-label="Primary">
    <Sidebar />
  </aside>

  <header class="top"><TopBar /></header>

  <main class="content">
    {#if store.route.view === "settings"}
      <SettingsView />
    {:else if store.route.view === "auto"}
      <div class="auto-page"><AutoRotationPanel /></div>
    {:else}
      <WallpaperGrid />
    {/if}
  </main>

  <aside
    class="inspector-wrap"
    aria-label="Inspector"
    style:width={showInspector ? "320px" : "0"}
    style:border-left-width={showInspector ? "1px" : "0"}
  >
    {#if showInspector}
      <Inspector variant={inspectorVariant} />
    {/if}
  </aside>

  <footer class="status"><StatusStrip /></footer>
</div>

<style>
  .shell {
    height: 100%;
    display: grid;
    grid-template-columns: 232px minmax(0, 1fr) auto;
    grid-template-rows: 56px minmax(0, 1fr) 40px;
    grid-template-areas:
      "side top top"
      "side main inspector"
      "side status status";
    background: var(--bg, #0e1013);
    color: var(--text, #e8ebef);
  }

  .side {
    grid-area: side;
    background: var(--surface, #15181d);
    border-right: 1px solid var(--border, #262c35);
    min-height: 0;
  }

  .top {
    grid-area: top;
    background: var(--surface, #15181d);
    border-bottom: 1px solid var(--border, #262c35);
    min-width: 0;
  }

  .content {
    grid-area: main;
    overflow-y: auto;
    min-width: 0;
    min-height: 0;
  }

  .auto-page {
    padding: 16px 20px 24px;
  }

  .inspector-wrap {
    grid-area: inspector;
    overflow: hidden;
    background: var(--surface, #15181d);
    border-left: 1px solid var(--border, #262c35);
    transition: width 140ms ease;
  }

  .status {
    grid-area: status;
    min-width: 0;
  }
</style>
