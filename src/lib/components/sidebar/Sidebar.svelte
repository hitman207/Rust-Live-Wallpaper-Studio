<script lang="ts">
  import { store } from "../../store.svelte";
  import { ALL_SOURCES_ID, providerHint, providerLabel } from "../../providers";
  import brandLogo from "../../../../assets/logo-options/logo-1-minimal.svg?raw";

  const view = $derived(store.route.view);

  const desktopText = $derived.by(() => {
    const live = store.desktop.live;
    if (store.desktop.mode === "live") {
      if (live.phase === "playing" || live.phase.startsWith("paused")) {
        return live.title ?? "Live wallpaper";
      }
      if (live.phase === "starting") return "Starting live wallpaper…";
      return live.message ?? "Live wallpaper";
    }
    if (store.desktop.mode === "static") {
      return (
        store.visibleItems.find((item) => item.id === store.desktop.staticWallpaperId)?.title ??
        "Static wallpaper"
      );
    }
    return "Not set";
  });

  function navigate(next: "discover" | "library" | "favorites" | "live" | "auto" | "settings") {
    store.route = { view: next };
    store.clearSelection();
  }
</script>

{#snippet icon(name: string)}
  <svg
    width="16"
    height="16"
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    stroke-width="1.8"
    stroke-linecap="round"
    stroke-linejoin="round"
    aria-hidden="true"
  >
    {#if name === "discover"}
      <circle cx="11" cy="11" r="7" /><path d="m20 20-3.5-3.5" />
    {:else if name === "library"}
      <rect x="3" y="3" width="7" height="18" rx="1" /><rect x="14" y="3" width="7" height="8" rx="1" /><rect x="14" y="14" width="7" height="7" rx="1" />
    {:else if name === "favorites"}
      <path d="M12 3.5l2.6 5.3 5.9.9-4.3 4.1 1 5.8-5.2-2.8-5.2 2.8 1-5.8L3.5 9.7l5.9-.9z" />
    {:else if name === "live"}
      <rect x="3" y="5" width="18" height="14" rx="2" /><path d="M10 9l5 3-5 3z" />
    {:else if name === "auto"}
      <path d="M21 12a9 9 0 1 1-2.64-6.36" /><path d="M21 3v6h-6" />
    {:else if name === "settings"}
      <path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z" /><circle cx="12" cy="12" r="3" />
    {:else if name === "folder"}
      <path d="M3 7h6l2 2h10v10H3z" />
    {/if}
  </svg>
{/snippet}

<div class="sidebar">
  <div class="brand">
    <div class="mark">{@html brandLogo}</div>
    <span class="wordmark">WALLPAPER STUDIO</span>
  </div>

  <nav class="primary" aria-label="Main navigation">
    <button class={{ nav: true, active: view === "discover" }} aria-current={view === "discover" ? "page" : undefined} onclick={() => navigate("discover")}>
      {@render icon("discover")}<span>Discover</span>
    </button>
    <button class={{ nav: true, active: view === "library" }} aria-current={view === "library" ? "page" : undefined} onclick={() => navigate("library")}>
      {@render icon("library")}<span>Library</span><span class="count">{store.counts.all}</span>
    </button>
    <button class={{ nav: true, active: view === "favorites" }} aria-current={view === "favorites" ? "page" : undefined} onclick={() => navigate("favorites")}>
      {@render icon("favorites")}<span>Favorites</span><span class="count">{store.counts.favorites}</span>
    </button>
    <button class={{ nav: true, active: view === "live" }} aria-current={view === "live" ? "page" : undefined} onclick={() => navigate("live")}>
      {@render icon("live")}<span>Live</span>
      {#if store.desktop.mode === "live"}<span class="live-dot" title="Live playback active"></span>{/if}
      <span class="count">{store.counts.live}</span>
    </button>
    <button class={{ nav: true, active: view === "auto" }} aria-current={view === "auto" ? "page" : undefined} onclick={() => navigate("auto")}>
      {@render icon("auto")}<span>Wallpaper rotation</span>
      {#if store.autoRotation.enabled}<span class="live-dot" title="Rotation active"></span>{/if}
    </button>

    <div class="divider"></div>

    <button class={{ nav: true, active: view === "settings" }} aria-current={view === "settings" ? "page" : undefined} onclick={() => navigate("settings")}>
      {@render icon("settings")}<span>Settings</span>
    </button>
  </nav>

  {#if view === "discover"}
    <div class="sources">
      <div class="section-label">SOURCES</div>
      <button
        class={{ source: true, active: store.discover.providerId === ALL_SOURCES_ID }}
        onclick={() => void store.chooseProvider(ALL_SOURCES_ID)}
      >
        <span class="source-name">{providerLabel(ALL_SOURCES_ID)}</span>
        <span class="source-hint">{providerHint({ id: ALL_SOURCES_ID, filters: [] })}</span>
      </button>
      {#each store.visibleProviders as provider (provider.id)}
        <button
          class={{ source: true, active: store.discover.providerId === provider.id }}
          onclick={() => void store.chooseProvider(provider.id)}
        >
          <span class="source-name">{provider.name}</span>
          <span class="source-hint">{providerHint(provider)}</span>
        </button>
      {/each}
    </div>
  {/if}

  <div class="desktop-card">
    <div class="section-label">ON YOUR DESKTOP</div>
    <div class="desktop-row">
      <span class="desktop-text" title={desktopText}>{desktopText}</span>
      <button
        class="folder"
        title="Open library folder"
        aria-label="Open library folder"
        onclick={() => void store.openLibraryFolder()}
      >
        {@render icon("folder")}
      </button>
    </div>
  </div>
</div>

<style>
  .sidebar {
    height: 100%;
    display: flex;
    flex-direction: column;
    padding: 16px 12px 12px;
    gap: 18px;
    font-size: 13px;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 6px;
  }

  .mark {
    width: 28px;
    height: 28px;
    flex: none;
    border-radius: 8px;
    overflow: hidden;
  }

  .mark :global(svg) {
    display: block;
    width: 100%;
    height: 100%;
    border-radius: 8px;
  }

  .wordmark {
    font-size: 11px;
    letter-spacing: 0.14em;
    color: var(--text-muted, #8d97a5);
  }

  .primary,
  .sources {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .nav,
  .source {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 8px 10px;
    border: 0;
    border-radius: var(--radius, 8px);
    background: transparent;
    color: var(--text-muted, #8d97a5);
    cursor: pointer;
    text-align: left;
    font-size: 13px;
  }

  .nav:hover,
  .source:hover {
    background: var(--surface-2, #1c2027);
    color: var(--text, #e8ebef);
  }

  .nav.active {
    background: var(--surface-2, #1c2027);
    color: var(--text, #e8ebef);
  }

  .nav :global(svg) {
    flex: none;
  }

  .count {
    margin-left: auto;
    font: 11px var(--font-mono, monospace);
    color: var(--text-muted, #8d97a5);
  }

  .live-dot {
    width: 7px;
    height: 7px;
    margin-left: auto;
    border-radius: 50%;
    background: var(--success, #62c08a);
    box-shadow: 0 0 0 0 color-mix(in srgb, var(--success, #62c08a) 60%, transparent);
    animation: pulse 1.8s ease-out infinite;
  }

  .nav:has(.live-dot) .count {
    margin-left: 0;
  }

  @keyframes pulse {
    0% { box-shadow: 0 0 0 0 color-mix(in srgb, var(--success, #62c08a) 60%, transparent); }
    70% { box-shadow: 0 0 0 6px transparent; }
    100% { box-shadow: 0 0 0 0 transparent; }
  }

  .divider {
    height: 1px;
    background: var(--border, #262c35);
    margin: 8px 4px;
  }

  .section-label {
    font: 600 10px/1 var(--font-mono, monospace);
    letter-spacing: 0.12em;
    color: var(--text-muted, #8d97a5);
    padding: 0 10px 6px;
  }

  .source {
    border-left: 2px solid transparent;
    border-radius: 0 var(--radius, 8px) var(--radius, 8px) 0;
  }

  .source.active {
    border-left-color: var(--accent, #e6b450);
    color: var(--text, #e8ebef);
  }

  .source-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .source-hint {
    margin-left: auto;
    font: 600 9px var(--font-mono, monospace);
    letter-spacing: 0.08em;
    color: var(--text-muted, #8d97a5);
    border: 1px solid var(--border, #262c35);
    border-radius: 4px;
    padding: 1px 4px;
  }

  .desktop-card {
    margin-top: auto;
    border: 1px solid var(--border, #262c35);
    background: var(--surface-2, #1c2027);
    border-radius: var(--radius, 8px);
    padding: 10px;
  }

  .desktop-card .section-label {
    padding: 0 0 6px;
  }

  .desktop-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .desktop-text {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 12px;
  }

  .folder {
    flex: none;
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border: 1px solid var(--border, #262c35);
    border-radius: 6px;
    background: var(--surface, #15181d);
    color: var(--text-muted, #8d97a5);
    cursor: pointer;
  }

  .folder:hover {
    color: var(--accent, #e6b450);
  }

  @media (prefers-reduced-motion: reduce) {
    .live-dot { animation: none; }
  }
</style>
