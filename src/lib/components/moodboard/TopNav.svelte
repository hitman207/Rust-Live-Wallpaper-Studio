<script lang="ts">
  import { store } from "../../store.svelte";
  import CommandPalette from "./CommandPalette.svelte";
  import brandLogo from "../../../../assets/logo-options/logo-1-minimal.svg?raw";

  let paletteOpen = $state(false);

  const links = [
    { view: "discover", label: "Discover" },
    { view: "library", label: "Library" },
    { view: "favorites", label: "Favorites" },
    { view: "live", label: "Live" },
    { view: "auto", label: "Wallpaper rotation" },
  ] as const;

  function onKeydown(event: KeyboardEvent) {
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
      event.preventDefault();
      paletteOpen = true;
    } else if (event.key === "Escape" && paletteOpen) {
      paletteOpen = false;
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

<header class="topnav">
  <div class="inner">
    <button class="wordmark" onclick={() => (store.route = { view: "discover" })}>
      <span class="mark" aria-hidden="true">{@html brandLogo}</span>Wallpaper Studio
    </button>

    <nav aria-label="Primary">
      {#each links as link}
        <button
          class="nav-link"
          aria-current={store.route.view === link.view ? "page" : undefined}
          onclick={() => (store.route = { view: link.view })}>{link.label}</button
        >
      {/each}
    </nav>

    <div class="actions">
      <button
        class="search-pill"
        aria-label="Search wallpapers"
        onclick={() => (paletteOpen = true)}
      >
        <span>Search wallpapers…</span><kbd>Ctrl K</kbd>
      </button>
      <button class="import" onclick={() => void store.importViaPicker()}>Import</button>
      <button
        class="settings"
        aria-label="Settings"
        title="Settings"
        onclick={() => (store.route = { view: "settings" })}>⚙</button
      >
    </div>
  </div>
</header>

{#if paletteOpen}
  <CommandPalette open={paletteOpen} onClose={() => (paletteOpen = false)} />
{/if}

<style>
  .topnav {
    height: 64px;
    flex: none;
    position: sticky;
    top: 0;
    z-index: 30;
    border-bottom: 1px solid var(--border, #e0d6c6);
    background: var(--bg, #f4efe6);
  }

  .inner {
    max-width: 1440px;
    height: 100%;
    margin: 0 auto;
    padding: 0 32px;
    display: flex;
    align-items: center;
    gap: 28px;
  }

  button {
    font: inherit;
    cursor: pointer;
  }

  .wordmark {
    display: inline-flex;
    align-items: center;
    gap: 9px;
    border: 0;
    background: none;
    padding: 0;
    color: var(--text, #2a2520);
    font: 400 22px/1 var(--font-display, Georgia, serif);
    white-space: nowrap;
  }

  .mark {
    display: block;
    width: 22px;
    height: 22px;
    flex: none;
    border-radius: 6px;
    overflow: hidden;
  }

  .mark :global(svg) {
    display: block;
    width: 100%;
    height: 100%;
    border-radius: 6px;
  }

  nav {
    display: flex;
    align-items: center;
    gap: 4px;
    margin-right: auto;
  }

  .nav-link {
    border: 0;
    border-bottom: 2px solid transparent;
    background: none;
    padding: 6px 10px;
    color: var(--text-muted, #7b6f62);
    font-size: 13px;
  }

  .nav-link[aria-current="page"] {
    color: var(--text, #2a2520);
    border-bottom-color: var(--accent, #b4552d);
  }

  .actions {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .search-pill {
    display: flex;
    align-items: center;
    gap: 14px;
    min-width: 240px;
    padding: 8px 12px;
    border: 1px solid var(--border, #e0d6c6);
    border-radius: 999px;
    background: var(--surface, #fbf8f2);
    color: var(--text-muted, #7b6f62);
    font-size: 12px;
    text-align: left;
  }

  .search-pill kbd {
    margin-left: auto;
    padding: 2px 5px;
    border: 1px solid var(--border, #e0d6c6);
    border-radius: 4px;
    font: 10px var(--font-mono, Consolas, monospace);
  }

  .import {
    padding: 9px 18px;
    border: 0;
    border-radius: 999px;
    background: var(--accent, #b4552d);
    color: var(--accent-contrast, #fff8f0);
    font-size: 12px;
    font-weight: 600;
  }

  .settings {
    border: 0;
    background: none;
    color: var(--text-muted, #7b6f62);
    font-size: 19px;
    line-height: 1;
  }

  @media (max-width: 900px) {
    .inner {
      padding: 0 16px;
      gap: 12px;
    }
    .search-pill {
      min-width: 0;
    }
    .search-pill span {
      display: none;
    }
    nav {
      gap: 0;
    }
  }
</style>
