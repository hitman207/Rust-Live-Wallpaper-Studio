<script lang="ts">
  import { onMount } from "svelte";
  import { store } from "./lib/store.svelte";
  import DarkroomShell from "./lib/components/darkroom/DarkroomShell.svelte";
  import MoodboardShell from "./lib/components/moodboard/MoodboardShell.svelte";
  import Toasts from "./lib/components/shared/Toasts.svelte";
  import ConfirmDialog from "./lib/components/shared/ConfirmDialog.svelte";
  import DropOverlay from "./lib/components/shared/DropOverlay.svelte";

  onMount(() => {
    void store.init();
  });
</script>

<svelte:head>
  <title>Wallpaper Studio</title>
</svelte:head>

{#if !store.initialized}
  <main class="splash">
    <div class="mark">W</div>
    <h1>Wallpaper Studio</h1>
    <p>Loading your library…</p>
  </main>
{:else if store.settings.appearance === "moodboard"}
  <MoodboardShell />
{:else}
  <DarkroomShell />
{/if}

<Toasts />
<ConfirmDialog />
<DropOverlay />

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
    display: grid;
    place-items: center;
    background: var(--accent, #e6b450);
    color: var(--accent-contrast, #14110a);
    font-family: var(--font-display, sans-serif);
    font-size: 24px;
    font-weight: 700;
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
