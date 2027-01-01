<script lang="ts">
  import { onMount } from "svelte";
  import { store } from "../../store.svelte";
  import { providerSearchPlaceholder } from "../../providers";

  let discoverInput = $state<HTMLInputElement | null>(null);
  let libraryInput = $state<HTMLInputElement | null>(null);

  const view = $derived(store.route.view);
  const title = $derived(
    view === "library"
      ? "Library"
      : view === "favorites"
        ? "Favorites"
        : view === "live"
          ? "Live"
          : view === "auto"
            ? "Wallpaper rotation"
            : "Settings",
  );
  const placeholder = $derived(
    providerSearchPlaceholder(store.discover.providerId, store.providers),
  );
  const activeDownloads = $derived(store.activeDownloads.length);

  function focusSearch() {
    if (store.route.view === "discover") discoverInput?.focus();
    else if (store.route.view === "library") libraryInput?.focus();
  }

  onMount(() => {
    window.addEventListener("ws-focus-search", focusSearch);
    return () => window.removeEventListener("ws-focus-search", focusSearch);
  });

  function submit(event: SubmitEvent) {
    event.preventDefault();
    void store.search(true);
  }
</script>

<header class="topbar">
  <div class="left">
    {#if view === "discover"}
      <form class="search-form" onsubmit={submit} role="search">
        <input
          bind:this={discoverInput}
          bind:value={store.discover.text}
          type="search"
          {placeholder}
          aria-label="Search wallpapers"
        />
        <button class="btn primary" type="submit">Search</button>
      </form>
    {:else}
      <h1>{title}</h1>
      {#if view === "library"}
        <input
          class="inline-search"
          bind:this={libraryInput}
          bind:value={store.librarySearch}
          type="search"
          placeholder="Filter by title"
          aria-label="Filter library by title"
        />
      {/if}
    {/if}
  </div>

  <div class="right">
    {#if activeDownloads > 0}
      <span class="downloading" title="Downloads in progress">
        <span class="spinner"></span>{activeDownloads} downloading
      </span>
    {/if}
    {#if view !== "settings" && view !== "auto"}
      <button
        class="btn {view === 'discover' ? 'secondary' : 'primary'}"
        onclick={() => void store.importViaPicker()}
      >
        {view === "live" ? "Import video…" : "Import"}
      </button>
    {/if}
  </div>
</header>

<style>
  .topbar {
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 0 20px;
  }

  .left,
  .right {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }

  .left {
    flex: 1;
  }

  h1 {
    margin: 0;
    font: 500 17px var(--font-display, sans-serif);
    color: var(--text, #e8ebef);
  }

  .search-form {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: 1;
    max-width: 620px;
  }

  input {
    width: 100%;
    min-width: 120px;
    padding: 7px 11px;
    border-radius: var(--radius, 8px);
    border: 1px solid var(--border, #262c35);
    background: var(--surface-2, #1c2027);
    color: var(--text, #e8ebef);
    font-size: 13px;
  }

  input::placeholder {
    color: var(--text-muted, #8d97a5);
  }

  .inline-search {
    width: 220px;
  }

  .btn {
    flex: none;
    padding: 7px 13px;
    border-radius: var(--radius, 8px);
    border: 1px solid var(--border, #262c35);
    background: var(--surface-2, #1c2027);
    color: var(--text, #e8ebef);
    font-size: 12px;
    cursor: pointer;
  }

  .btn.primary {
    border-color: var(--accent, #e6b450);
    background: var(--accent, #e6b450);
    color: var(--accent-contrast, #14110a);
    font-weight: 600;
  }

  .btn.secondary:hover {
    border-color: var(--accent, #e6b450);
    color: var(--accent, #e6b450);
  }

  .downloading {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 11px;
    color: var(--text-muted, #8d97a5);
    white-space: nowrap;
  }

  .spinner {
    width: 11px;
    height: 11px;
    border-radius: 50%;
    border: 2px solid var(--border, #262c35);
    border-top-color: var(--accent, #e6b450);
    animation: spin 0.8s linear infinite;
  }

  @keyframes spin {
    to { transform: rotate(360deg); }
  }

  @media (prefers-reduced-motion: reduce) {
    .spinner { animation: none; }
  }
</style>
