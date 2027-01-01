<script lang="ts">
  import { onMount } from "svelte";
  import { store } from "./lib/store.svelte";
  import MoodboardShell from "./lib/components/moodboard/MoodboardShell.svelte";
  import SidebarShell from "./lib/components/sidebar/SidebarShell.svelte";
  import Toasts from "./lib/components/shared/Toasts.svelte";
  import ConfirmDialog from "./lib/components/shared/ConfirmDialog.svelte";
  import DropOverlay from "./lib/components/shared/DropOverlay.svelte";
  import PreviewPopup from "./lib/components/shared/PreviewPopup.svelte";
  import UpdatePopup from "./lib/components/shared/UpdatePopup.svelte";
  import brandLogo from "../assets/logo-options/logo-1-minimal.svg?raw";

  onMount(() => {
    void store.init().then(() => store.checkForUpdateOnStartup());
  });
</script>

<svelte:head>
  <title>Wallpaper Studio</title>
</svelte:head>

{#if !store.initialized}
  <main class="splash">
    <div class="mark">{@html brandLogo}</div>
    <h1>Wallpaper Studio</h1>
    <p>Loading your library…</p>
  </main>
{:else if store.settings.layout === "sidebar"}
  <SidebarShell />
{:else}
  <MoodboardShell />
{/if}

<Toasts />
<ConfirmDialog />
<DropOverlay />
<PreviewPopup />
<UpdatePopup />

<style>
  .splash {
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    color: var(--text-muted, #8d97a5);
  }

  .mark {
    width: 44px;
    height: 44px;
    border-radius: 12px;
    overflow: hidden;
  }

  .mark :global(svg) {
    display: block;
    width: 100%;
    height: 100%;
    border-radius: 12px;
  }

  h1 {
    margin: 8px 0 0;
    font-family: var(--font-display, sans-serif);
    font-size: 20px;
    font-weight: 500;
    color: var(--text, #e8ebef);
  }

  p {
    margin: 0;
    font-size: 12px;
  }
</style>
