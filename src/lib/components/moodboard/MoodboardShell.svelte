<script lang="ts">
  import { filterItems } from "../../library";
  import {
    ALL_SOURCES_ID,
    isNsfwProviderId,
    providerHint,
    providerLabel,
    providerSearchPlaceholder,
  } from "../../providers";
  import { store } from "../../store.svelte";
  import type { LibraryFilter } from "../../types";
  import AutoRotationPanel from "../shared/AutoRotationPanel.svelte";
  import Inspector from "../shared/Inspector.svelte";
  import SearchFilters from "../shared/SearchFilters.svelte";
  import SettingsView from "../shared/SettingsView.svelte";
  import HeroCard from "./HeroCard.svelte";
  import MoodChips from "./MoodChips.svelte";
  import Mosaic from "./Mosaic.svelte";
  import TopNav from "./TopNav.svelte";

  const view = $derived(store.route.view);
  const showDrawer = $derived(
    Boolean(store.selectedId || store.remotePreview) && view !== "settings" && view !== "auto",
  );
  const activeFilter = $derived<LibraryFilter>(
    view === "favorites" ? "favorites" : view === "live" ? "live" : store.libraryFilter,
  );
  const libraryList = $derived(filterItems(store.visibleItems, activeFilter, store.librarySearch));
  const activeDownloads = $derived(store.activeDownloads);
  let refineInput: HTMLInputElement | undefined = $state();

  async function chooseSource(id: string) {
    await store.chooseProvider(id);
    if (id === ALL_SOURCES_ID && !store.discover.text.trim()) refineInput?.focus();
  }

  const phase = $derived(store.desktop.live.phase);
  const paused = $derived(phase.startsWith("paused"));
  const phaseLabel = $derived.by(() => {
    switch (phase) {
      case "starting":
        return "Starting…";
      case "playing":
        return "Playing";
      case "paused_fullscreen":
        return "Paused — full-screen app";
      case "paused_battery":
        return "Paused — on battery";
      case "paused_user":
        return "Paused";
      case "error":
        return "Live wallpaper stopped";
      default:
        return "";
    }
  });

  const filterChips: { id: LibraryFilter; label: string }[] = [
    { id: "all", label: "All" },
    { id: "local", label: "Local" },
    { id: "downloaded", label: "Downloaded" },
    { id: "favorites", label: "Favorites" },
    { id: "live", label: "Live" },
  ];

  const empty = $derived.by(() => {
    if (view === "favorites")
      return { title: "No favorites yet", hint: "Star something you love.", cta: "Import wallpapers" };
    if (view === "live")
      return {
        title: "No live wallpapers yet",
        hint: "MP4, WebM, or GIF · plays behind your desktop icons",
        cta: "Import video…",
      };
    if (store.visibleItems.length === 0)
      return {
        title: "Your library is empty",
        hint: "or drop files anywhere in this window",
        cta: "Import wallpapers",
      };
    return { title: "No wallpapers match", hint: "Try another filter or title.", cta: "Import wallpapers" };
  });
</script>

<svelte:window
  onkeydown={(event) => {
    if (event.key === "Escape") {
      if (store.previewOpen) store.closePreview();
      else store.clearSelection();
    }
  }}
/>

<div class="moodboard">
  <TopNav />

  <main class="content">
    {#if view === "discover"}
      <HeroCard />
      <MoodChips />

      <section class="source-picker" aria-label="Search sources">
        <div class="source-picker-head">
          <h2>Choose a source</h2>
          <button
            class="all-sources"
            aria-pressed={store.discover.providerId === ALL_SOURCES_ID}
            onclick={() => void chooseSource(ALL_SOURCES_ID)}
          >
            Search all sources
          </button>
        </div>
        <div class="source-chips" role="group" aria-label="Providers">
          {#each store.visibleProviders as provider (provider.id)}
            <button
              class="source-chip"
              aria-pressed={store.discover.providerId === provider.id}
              onclick={() => void chooseSource(provider.id)}
            >
              {provider.name}
              <span class="source-hint">{providerHint(provider)}</span>
            </button>
          {/each}
        </div>
      </section>

      <div class="section-head">
        <h2>
          {store.discover.searched && store.discover.text.trim()
            ? `For “${store.discover.text}”`
            : store.discover.providerId === "wallhaven"
              ? "Popular right now"
              : store.discover.providerId === "all"
                ? "Search all sources"
                : `Search ${providerLabel(store.discover.providerId)}`}
        </h2>
        <span class="muted">
          {store.discover.results.length} results{#if store.discover.total !== null}
            · {store.discover.total} total{/if}
        </span>
      </div>

      <div class="refine">
        <form
          onsubmit={(event) => {
            event.preventDefault();
            void store.search(true);
          }}
        >
          <input
            bind:this={refineInput}
            bind:value={store.discover.text}
            aria-label="Refine search"
            placeholder={providerSearchPlaceholder(store.discover.providerId, store.providers)}
          />
          <button type="submit">Search</button>
        </form>
        <SearchFilters compact />
      </div>

      {#if store.discover.error}
        <div class="notice error">
          <span>{store.discover.error}</span>
          <button onclick={() => void store.search(true)}>Try again</button>
        </div>
      {/if}
      {#if store.discover.partialError}
        <div class="notice error">
          <span>{store.discover.partialError}</span>
          <button onclick={() => void store.search(true)}>Try again</button>
        </div>
      {/if}

      {#if store.discover.providerId === "all" && !store.discover.text.trim()}
        <div class="notice">
          Search all sources — type a query below to search every enabled source.
        </div>
      {:else if store.discover.providerId === "wikimedia" && !store.discover.text.trim()}
        <div class="notice">Search Wikimedia Commons — press Ctrl K and type a subject.</div>
      {:else if isNsfwProviderId(store.discover.providerId, store.providers) && !store.discover.text.trim()}
        <div class="notice">
          Search {providerLabel(store.discover.providerId)} — 18+ only sources.
        </div>
      {:else if store.discover.providerId !== "wallhaven" && !store.discover.text.trim()}
        <div class="notice">
          Search {providerLabel(store.discover.providerId)} — press Ctrl K and type a query.
        </div>
      {:else}
        <Mosaic
          mode="remote"
          items={store.discover.results}
          hasMore={store.discover.hasMore}
          loadingMore={store.discover.loadingMore}
          onLoadMore={() => void store.search(false)}
        />
        {#if !store.discover.loading && store.discover.searched && store.discover.results.length === 0}
          <p class="empty muted">No wallpapers found. Try another search.</p>
        {/if}
      {/if}
    {:else if view === "settings"}
      <div class="settings-card">
        <h2>Settings</h2>
        <SettingsView />
      </div>
    {:else if view === "auto"}
      <div class="section-head">
        <h2>Auto change</h2>
      </div>
      <AutoRotationPanel />
    {:else}
      <div class="section-head">
        <h2>
          {view === "library" ? "Your library" : view === "favorites" ? "Favorites" : "Live wallpapers"}
        </h2>
        <button class="import" onclick={() => void store.importViaPicker()}>Import</button>
      </div>

      {#if view === "live" && store.desktop.mode === "live"}
        <HeroCard />
      {/if}

      {#if view === "library"}
        <div class="library-tools">
          <div class="filter-chips">
            {#each filterChips as chip}
              <button
                class="chip"
                aria-pressed={store.libraryFilter === chip.id}
                onclick={() => (store.libraryFilter = chip.id)}
              >
                {chip.label} <span class="muted">{store.counts[chip.id]}</span>
              </button>
            {/each}
          </div>
          <input
            bind:value={store.librarySearch}
            aria-label="Filter library by title"
            placeholder="Filter by title…"
          />
        </div>
      {/if}

      {#if libraryList.length === 0}
        <div class="empty-panel">
          <h3>{empty.title}</h3>
          <p class="muted">{empty.hint}</p>
          <button class="import" onclick={() => void store.importViaPicker()}>{empty.cta}</button>
        </div>
      {:else}
        <Mosaic mode="library" items={libraryList} />
      {/if}
    {/if}
  </main>

  {#if showDrawer}
    <button
      class="drawer-scrim"
      aria-label="Close details"
      onclick={() => store.clearSelection()}
    ></button>
  {/if}
  <aside class={["drawer", showDrawer && "open"]} aria-label="Inspector" aria-hidden={!showDrawer}>
    <button
      class="drawer-close"
      aria-label="Close details"
      onclick={() => store.clearSelection()}>×</button
    >
    <Inspector variant={store.remotePreview ? "remote" : "library"} />
  </aside>

  {#if phase !== "idle"}
    <div class="mini-bar">
      <span class={["dot", paused && "paused", phase === "error" && "error"]}></span>
      <div class="mini-text">
        <span class="phase">
          {phase === "error" ? store.desktop.live.message ?? phaseLabel : phaseLabel}
        </span>
        <span class="mini-title">{store.desktop.live.title ?? ""}</span>
      </div>
      {#if phase !== "error"}
        <button class="mini-btn" onclick={() => void store.pauseLive(!paused)}>
          {paused ? "Resume" : "Pause"}
        </button>
      {/if}
      <button class="mini-btn" onclick={() => void store.stopLive()}>Stop</button>
    </div>
  {/if}

  {#if activeDownloads.length}
    <div class="downloads" aria-label="Active downloads">
      {#each activeDownloads as download (download.taskId)}
        <div class="download-card">
          <div class="download-title">{download.title}</div>
          <div class="bar">
            <div
              class={["fill", !download.total && "indeterminate"]}
              style:width={download.total
                ? `${Math.min(100, Math.round((download.received / download.total) * 100))}%`
                : "35%"}
            ></div>
          </div>
        </div>
      {/each}
    </div>
  {/if}
</div>

<style>
  .moodboard {
    display: flex;
    flex-direction: column;
    min-height: 100%;
    height: 100%;
    overflow: hidden;
    background: var(--bg, #f4efe6);
    color: var(--text, #2a2520);
  }

  .content {
    flex: 1;
    width: 100%;
    max-width: 1440px;
    margin: 0 auto;
    padding: 28px 32px 120px;
    overflow-y: auto;
  }

  button,
  input {
    font: inherit;
  }

  button {
    cursor: pointer;
  }

  .section-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 16px;
    width: 100%;
    max-width: 1360px;
    margin: 0 auto 16px;
  }

  h2 {
    margin: 0;
    color: var(--text, #2a2520);
    font: 400 26px var(--font-display, Georgia, serif);
  }

  .muted {
    color: var(--text-muted, #7b6f62);
    font-size: 12px;
  }

  .import {
    padding: 8px 18px;
    border: 0;
    border-radius: 999px;
    background: var(--accent, #b4552d);
    color: var(--accent-contrast, #fff8f0);
    font-size: 12px;
    font-weight: 600;
  }

  .source-picker {
    width: 100%;
    max-width: 1360px;
    margin: 0 auto 30px;
    padding: 16px 18px;
    border: 1px solid var(--border, #e0d6c6);
    border-radius: var(--radius, 14px);
    background: var(--surface, #fbf8f2);
  }

  .source-picker-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-bottom: 12px;
  }

  .source-picker h2 {
    font-size: 20px;
  }

  .source-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .source-chip {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 8px 14px;
    border: 1px solid var(--border, #e0d6c6);
    border-radius: 999px;
    background: var(--chip, #ece3d5);
    color: var(--text, #2a2520);
    font-size: 12px;
  }

  .source-chip[aria-pressed="true"] {
    border-color: var(--accent, #b4552d);
    background: color-mix(in srgb, var(--accent, #b4552d) 12%, var(--chip, #ece3d5));
    color: var(--accent, #b4552d);
  }

  .source-hint {
    padding: 1px 4px;
    border: 1px solid var(--border, #e0d6c6);
    border-radius: 4px;
    color: var(--text-muted, #7b6f62);
    font: 600 9px var(--font-mono, Consolas, monospace);
    letter-spacing: 0.08em;
  }

  .all-sources {
    flex: none;
    padding: 9px 18px;
    border: 1px solid var(--accent, #b4552d);
    border-radius: 999px;
    background: var(--accent, #b4552d);
    color: var(--accent-contrast, #fff8f0);
    font-size: 12px;
    font-weight: 600;
  }

  .all-sources[aria-pressed="true"] {
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent, #b4552d) 30%, transparent);
  }

  .refine {
    display: flex;
    align-items: flex-end;
    flex-wrap: wrap;
    gap: 16px 24px;
    width: 100%;
    max-width: 1360px;
    margin: 0 auto 22px;
    padding: 12px 16px;
    border: 1px solid var(--border, #e0d6c6);
    border-radius: var(--radius, 14px);
    background: var(--surface, #fbf8f2);
  }

  .refine form {
    display: flex;
    gap: 8px;
  }

  input {
    min-width: 220px;
    padding: 7px 12px;
    border: 1px solid var(--border, #e0d6c6);
    border-radius: 999px;
    background: var(--surface-2, #efe8dc);
    color: var(--text, #2a2520);
    font-size: 12px;
  }

  .refine form button {
    padding: 7px 16px;
    border: 1px solid var(--border, #e0d6c6);
    border-radius: 999px;
    background: var(--chip, #ece3d5);
    color: var(--text, #2a2520);
    font-size: 12px;
  }

  .notice {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    width: 100%;
    max-width: 1360px;
    margin: 0 auto 22px;
    padding: 14px 18px;
    border: 1px solid var(--border, #e0d6c6);
    border-radius: var(--radius, 14px);
    background: var(--surface, #fbf8f2);
    color: var(--text-muted, #7b6f62);
    font-size: 13px;
  }

  .notice.error {
    color: var(--danger, #b23a2e);
    border-color: var(--danger, #b23a2e);
  }

  .notice button {
    border: 1px solid currentColor;
    border-radius: 999px;
    background: none;
    color: inherit;
    padding: 5px 12px;
    font-size: 12px;
  }

  .empty {
    max-width: 1360px;
    margin: 24px auto;
    text-align: center;
  }

  .settings-card {
    width: 100%;
    max-width: 760px;
    margin: 0 auto;
    padding: 8px 0;
    border: 1px solid var(--border, #e0d6c6);
    border-radius: var(--radius-lg, 22px);
    background: var(--surface, #fbf8f2);
    box-shadow: var(--shadow, 0 18px 44px rgb(74 52 30 / 0.14));
  }

  .settings-card h2 {
    padding: 20px 24px 0;
  }

  .library-tools {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 12px;
    width: 100%;
    max-width: 1360px;
    margin: 0 auto 22px;
  }

  .filter-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 7px 13px;
    border: 1px solid var(--border, #e0d6c6);
    border-radius: 999px;
    background: var(--chip, #ece3d5);
    color: var(--text, #2a2520);
    font-size: 12px;
  }

  .chip[aria-pressed="true"] {
    border-color: var(--accent, #b4552d);
    color: var(--accent, #b4552d);
  }

  .empty-panel {
    max-width: 1360px;
    margin: 0 auto;
    padding: 48px 24px;
    border: 1px dashed var(--border, #e0d6c6);
    border-radius: var(--radius-lg, 22px);
    background: var(--surface, #fbf8f2);
    text-align: center;
  }

  .empty-panel h3 {
    margin: 0 0 6px;
    font: 400 24px var(--font-display, Georgia, serif);
  }

  .empty-panel p {
    margin: 0 0 18px;
    font-size: 13px;
  }

  .drawer-scrim {
    position: fixed;
    inset: 0;
    z-index: 39;
    border: 0;
    background: transparent;
    cursor: default;
  }

  .drawer {
    position: fixed;
    top: 0;
    right: 0;
    bottom: 0;
    z-index: 40;
    width: 380px;
    max-width: 92vw;
    padding: 28px 8px 16px;
    border-left: 1px solid var(--border, #e0d6c6);
    background: var(--surface, #fbf8f2);
    box-shadow: var(--shadow, 0 18px 44px rgb(74 52 30 / 0.14));
    transform: translateX(100%);
    transition: transform 180ms ease;
  }

  .drawer.open {
    transform: none;
  }

  @media (prefers-reduced-motion: reduce) {
    .drawer {
      transition: none;
    }
  }

  .drawer-close {
    position: absolute;
    top: 10px;
    right: 12px;
    width: 30px;
    height: 30px;
    border: 0;
    border-radius: 50%;
    background: var(--chip, #ece3d5);
    color: var(--text, #2a2520);
    font-size: 18px;
    line-height: 1;
  }

  .mini-bar,
  .downloads {
    position: fixed;
    bottom: 24px;
    z-index: 41;
    display: flex;
    align-items: center;
    gap: 12px;
    max-width: 44vw;
    padding: 10px 14px;
    border: 1px solid var(--border, #e0d6c6);
    border-radius: 999px;
    background: var(--surface, #fbf8f2);
    box-shadow: var(--shadow, 0 18px 44px rgb(74 52 30 / 0.14));
  }

  .mini-bar {
    right: 24px;
  }

  .downloads {
    left: 24px;
    flex-direction: column;
    align-items: stretch;
    gap: 8px;
    border-radius: var(--radius, 14px);
  }

  .dot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--success, #3f7d54);
  }

  .dot.paused {
    background: var(--accent, #b4552d);
  }

  .dot.error {
    background: var(--danger, #b23a2e);
  }

  .mini-text {
    display: flex;
    flex-direction: column;
    min-width: 0;
    line-height: 1.3;
  }

  .phase {
    font-size: 12px;
    font-weight: 600;
  }

  .mini-title,
  .download-title {
    max-width: 200px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text-muted, #7b6f62);
    font-size: 11px;
  }

  .mini-btn {
    padding: 5px 12px;
    border: 1px solid var(--border, #e0d6c6);
    border-radius: 999px;
    background: var(--chip, #ece3d5);
    color: var(--text, #2a2520);
    font-size: 11px;
  }

  .download-card {
    display: flex;
    flex-direction: column;
    gap: 5px;
    min-width: 200px;
  }

  .bar {
    height: 3px;
    overflow: hidden;
    border-radius: 999px;
    background: var(--surface-2, #efe8dc);
  }

  .fill {
    height: 100%;
    border-radius: inherit;
    background: var(--accent, #b4552d);
  }

  .indeterminate {
    animation: slide 1.1s ease-in-out infinite alternate;
  }

  @keyframes slide {
    from {
      transform: translateX(-60%);
    }
    to {
      transform: translateX(160%);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .indeterminate {
      animation: none;
    }
  }

  @media (max-width: 900px) {
    .content {
      padding: 24px 16px 120px;
    }
    .mini-bar,
    .downloads {
      max-width: 48vw;
    }
  }
</style>
