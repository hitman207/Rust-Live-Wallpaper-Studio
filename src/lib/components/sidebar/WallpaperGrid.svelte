<script lang="ts">
  import { store } from "../../store.svelte";
  import { fileUrl, remoteKey } from "../../api";
  import { formatBytes } from "../../format";
  import { filterItems } from "../../library";
  import { isNsfwProviderId, originLabel, providerLabel } from "../../providers";
  import { previewPaths } from "../../preview";
  import AutoRotationPanel from "../shared/AutoRotationPanel.svelte";
  import Thumb from "../shared/Thumb.svelte";
  import Badge from "../shared/Badge.svelte";
  import SearchFilters from "../shared/SearchFilters.svelte";
  import MoodChips from "../moodboard/MoodChips.svelte";
  import type {
    DownloadEvent,
    LibraryFilter,
    RemoteWallpaper,
    Wallpaper,
  } from "../../types";

  const view = $derived(store.route.view);
  const isDiscover = $derived(view === "discover");

  const activeFilter = $derived<LibraryFilter>(
    view === "library" ? store.libraryFilter : view === "favorites" ? "favorites" : "live",
  );
  const list = $derived(filterItems(store.visibleItems, activeFilter, store.librarySearch));

  const tabs: { id: LibraryFilter; label: string }[] = [
    { id: "all", label: "All" },
    { id: "local", label: "Local" },
    { id: "downloaded", label: "Downloaded" },
    { id: "favorites", label: "Favorites" },
    { id: "live", label: "Live" },
  ];

  let busyId = $state<string | null>(null);

  const activeNsfw = $derived(
    isNsfwProviderId(store.discover.providerId, store.providers),
  );

  const discoverHeading = $derived.by(() => {
    const d = store.discover;
    if (d.searched && d.text.trim()) {
      const total = d.total === null ? "" : ` · ${d.total} total`;
      return `${d.results.length} results for “${d.text.trim()}”${total}`;
    }
    if (d.providerId === "wallhaven") return "Popular on Wallhaven — SFW only";
    if (d.providerId === "all") return "Search all sources";
    if (activeNsfw) return `Search ${providerLabel(d.providerId)} — 18+ only`;
    return "";
  });

  const countFor = (filter: LibraryFilter) => store.counts[filter];

  const previewSrc = (item: Wallpaper) => {
    const imagePath = previewPaths(item).imagePath;
    return imagePath ? fileUrl(imagePath) : null;
  };
  const previewVideoSrc = (item: Wallpaper) => {
    const videoPath = previewPaths(item).videoPath;
    return videoPath ? fileUrl(videoPath) : null;
  };

  const subtitle = (item: Wallpaper) =>
    item.width && item.height
      ? `${item.width}×${item.height}`
      : `${item.format.toUpperCase()} · ${formatBytes(item.fileSize)}`;

  const liveActive = (item: Wallpaper) =>
    store.desktop.live.wallpaperId === item.id &&
    store.desktop.live.phase !== "idle" &&
    store.desktop.live.phase !== "error";

  const selectedRemote = (item: RemoteWallpaper) =>
    store.remotePreview?.provider === item.provider &&
    store.remotePreview?.remoteId === item.remoteId;

  const downloadOf = (item: RemoteWallpaper) => store.visibleDownloads[remoteKey(item.provider, item.remoteId)];
  const downloadedOf = (item: RemoteWallpaper) =>
    store.downloadedWallpaperFor(item.provider, item.remoteId);

  const percentOf = (download: DownloadEvent | undefined) =>
    download?.total ? Math.min(100, Math.round((download.received / download.total) * 100)) : null;

  const viewOf = (item: RemoteWallpaper) => {
    const download = downloadOf(item);
    return {
      download,
      percent: percentOf(download),
      busy: download?.state === "queued" || download?.state === "downloading",
      wallpaper: downloadedOf(item),
    };
  };

  async function runAction(id: string, action: () => Promise<void> | void) {
    if (busyId) return;
    busyId = id;
    try {
      await action();
    } finally {
      busyId = null;
    }
  }

  async function setAndSelect(wallpaper: Wallpaper) {
    await store.setStatic(wallpaper.id);
    store.selectLibraryItem(wallpaper.id);
  }
</script>

{#snippet libraryCard(item: Wallpaper)}
  <article class="card">
    <div class={{ tile: true, selected: store.selectedId === item.id }}>
      <button class="hit" aria-label={`Select ${item.title}; double-click for full preview`} onclick={() => store.selectLibraryItem(item.id)} ondblclick={() => store.openPreview()}></button>
      <div class="thumb">
        <Thumb
          src={previewSrc(item)}
          videoSrc={previewVideoSrc(item)}
          accent={item.accentColor}
          kind={item.kind}
          label={item.format}
          alt={item.title}
          fit="cover"
        />
      </div>
      <div class="badges">
        {#if item.kind === "live"}<Badge tone="live">Live</Badge>{/if}
        <Badge>{item.format}</Badge>
        {#if item.origin !== "local"}<Badge tone="accent">{originLabel(item.origin)}</Badge>{/if}
      </div>
      <button
        class="star"
        aria-label={item.favorite ? "Remove from favorites" : "Add to favorites"}
        onclick={(event) => {
          event.stopPropagation();
          void store.setFavorite(item.id, !item.favorite);
        }}>{item.favorite ? "★" : "☆"}</button
      >
      <div class="quick">
        {#if item.kind === "image"}
          <button
            class="action"
            disabled={busyId === item.id}
            onclick={(event) => {
              event.stopPropagation();
              void runAction(item.id, () => store.setStatic(item.id));
            }}>Set</button
          >
        {:else if liveActive(item)}
          <button
            class="action"
            disabled={busyId === item.id}
            onclick={(event) => {
              event.stopPropagation();
              void runAction(item.id, () => store.stopLive());
            }}>Stop</button
          >
        {:else}
          <button
            class="action primary"
            disabled={busyId === item.id}
            onclick={(event) => {
              event.stopPropagation();
              void runAction(item.id, () => store.playLive(item.id));
            }}>Play</button
          >
        {/if}
      </div>
    </div>
    <div class="caption">
      <div class="title">{item.title}</div>
      <div class="subtitle">{subtitle(item)}</div>
    </div>
  </article>
{/snippet}

{#snippet remoteCard(item: RemoteWallpaper)}
  <article class="card">
    <div class={{ tile: true, selected: selectedRemote(item) }}>
      <button class="hit" aria-label={`Select ${item.title}; double-click for full preview`} onclick={() => store.selectRemote(item)} ondblclick={() => store.openPreview()}></button>
      <div class="thumb">
        <Thumb src={item.thumbUrl} alt={item.title} label={item.format} fit="cover" />
      </div>
      <div class="badges">
        {#if store.discover.providerId === "all"}<Badge tone="accent">{providerLabel(item.provider)}</Badge>{/if}
        {#if item.width && item.height}<Badge>{item.width}×{item.height}</Badge>{/if}
        <Badge>{item.format}</Badge>
      </div>
      <div class="quick">
        {#if !viewOf(item).download}
          <button
            class="action primary"
            onclick={(event) => {
              event.stopPropagation();
              void store.startDownload(item);
            }}>Download</button
          >
        {:else if viewOf(item).busy}
          <button class="action" disabled>Downloading</button>
        {:else if viewOf(item).download?.state === "done" && viewOf(item).wallpaper}
          <button
            class="action"
            onclick={(event) => {
              event.stopPropagation();
              const wallpaper = viewOf(item).wallpaper!;
              void runAction(wallpaper.id, () => setAndSelect(wallpaper));
            }}>Set</button
          >
        {:else}
          <button
            class="action"
            onclick={(event) => {
              event.stopPropagation();
              void store.startDownload(item);
            }}>Retry</button
          >
        {/if}
      </div>
      {#if viewOf(item).busy}
        <div class={{ progress: true, indeterminate: viewOf(item).percent === null }}>
          <div class="fill" style:width={viewOf(item).percent === null ? "35%" : `${viewOf(item).percent}%`}></div>
          <span class="progress-label">{viewOf(item).percent === null ? "…" : `${viewOf(item).percent}%`}</span>
        </div>
      {/if}
    </div>
    <div class="caption">
      <div class="title">{item.title}</div>
      <div class="subtitle">{item.author ?? providerLabel(item.provider)}</div>
    </div>
  </article>
{/snippet}

{#if isDiscover}
  <section class="discover">
    <div class="moods-wrap">
      <MoodChips />
    </div>
    <div class="discover-head">
      <div class="heading">{discoverHeading}</div>
      <div class="filters"><SearchFilters compact /></div>
    </div>

    {#if store.discover.error && store.discover.results.length === 0}
      <div class="panel error">
        <p>{store.discover.error}</p>
        <button class="btn" onclick={() => void store.search(true)}>Try again</button>
      </div>
    {:else}
      {#if store.discover.error && store.discover.results.length > 0}
        <div class="inline-error">
          <span>{store.discover.error}</span>
          <button onclick={() => void store.search(true)}>Try again</button>
        </div>
      {/if}
      {#if store.discover.partialError}
        <div class="inline-error">
          <span>{store.discover.partialError}</span>
          <button onclick={() => void store.search(true)}>Try again</button>
        </div>
      {/if}

      {#if store.discover.providerId === "all" && store.discover.text.trim() === ""}
        <div class="panel">
          Search all sources — type a query to search every enabled source.
        </div>
      {:else if store.discover.providerId === "wikimedia" && store.discover.text.trim() === ""}
        <div class="panel">
          Search Wikimedia Commons — type a subject like “alpine lake” or “art nouveau poster”.
        </div>
      {:else if activeNsfw && !store.discover.searched && store.discover.text.trim() === ""}
        <div class="panel">
          Search {providerLabel(store.discover.providerId)} — 18+ sources. Add API keys in Settings if the source requires them.
        </div>
      {:else if store.discover.loading && store.discover.results.length === 0}
        <div class="grid">
          {#each Array(12) as _}
            <div class="card skeleton"><div class="tile"></div></div>
          {/each}
        </div>
      {:else if store.discover.results.length === 0 && store.discover.searched}
        <div class="panel">No wallpapers match.</div>
      {:else}
        <div class="grid">
          {#each store.discover.results as item (remoteKey(item.provider, item.remoteId))}
            {@render remoteCard(item)}
          {/each}
        </div>
      {/if}

      {#if store.discover.hasMore}
        <div class="load-more">
          <button
            class="ghost"
            disabled={store.discover.loadingMore}
            onclick={() => void store.search(false)}
          >
            {store.discover.loadingMore ? "Loading…" : "Load more"}
          </button>
        </div>
      {/if}
    {/if}
  </section>
{:else}
  <section class="library">
    {#if view === "library"}
      <div class="tabs">
        {#each tabs as tab (tab.id)}
          <button
            class="tab"
            aria-pressed={store.libraryFilter === tab.id}
            onclick={() => (store.libraryFilter = tab.id)}
          >
            {tab.label}<span class="tab-count">{countFor(tab.id)}</span>
          </button>
        {/each}
      </div>
    {/if}

    {#if view === "library"}
      <div class="auto-rotation-wrap"><AutoRotationPanel /></div>
    {/if}

    {#if view === "library" && store.visibleItems.length === 0}
      <div class="empty">
        <h2>Your library is empty</h2>
        <button class="btn primary" onclick={() => void store.importViaPicker()}>Import wallpapers</button>
        <p>or drop files anywhere in this window</p>
      </div>
    {:else if view === "favorites" && list.length === 0}
      <div class="empty"><p>No favorites yet — star something you love.</p></div>
    {:else if view === "live" && list.length === 0}
      <div class="empty">
        <h2>No live wallpapers yet</h2>
        <button class="btn primary" onclick={() => void store.importViaPicker()}>Import video…</button>
        <p>MP4, WebM, or GIF · plays behind your desktop icons</p>
      </div>
    {:else if list.length === 0}
      <div class="empty"><p>No wallpapers match</p></div>
    {:else}
      <div class="grid">
        {#each list as item (item.id)}
          {@render libraryCard(item)}
        {/each}
      </div>
    {/if}
  </section>
{/if}

<style>
  .moods-wrap {
    display: flex;
    justify-content: center;
    padding: 22px 40px 0;
  }

  .moods-wrap :global(.moods) {
    max-width: none;
    margin-bottom: 8px;
    text-align: center;
  }

  .moods-wrap :global(.chips) {
    justify-content: center;
  }

  .discover-head {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 14px;
    padding: 14px 20px 4px;
    text-align: center;
  }

  .heading {
    color: var(--text, #e8ebef);
    font: 400 20px var(--font-display, Georgia, serif);
  }

  .filters {
    display: flex;
    justify-content: center;
  }

  .tabs {
    display: flex;
    gap: 4px;
    padding: 12px 20px 0;
    flex-wrap: wrap;
  }

  .auto-rotation-wrap {
    padding: 12px 20px 0;
  }

  .tab {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    border: 1px solid transparent;
    border-radius: 999px;
    padding: 5px 12px;
    background: transparent;
    color: var(--text-muted, #8d97a5);
    font-size: 12px;
    cursor: pointer;
  }

  .tab:hover {
    background: var(--surface-2, #1c2027);
    color: var(--text, #e8ebef);
  }

  .tab[aria-pressed="true"] {
    background: var(--chip, #1f252e);
    border-color: var(--border, #262c35);
    color: var(--accent, #e6b450);
  }

  .tab-count {
    font: 10px var(--font-mono, monospace);
    opacity: 0.75;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(212px, 1fr));
    gap: 12px;
    padding: 16px 20px 24px;
    align-content: start;
  }

  .card {
    min-width: 0;
  }

  .tile {
    position: relative;
    aspect-ratio: 16 / 10;
    border-radius: var(--radius, 8px);
    overflow: hidden;
    background: var(--surface-2, #1c2027);
    border: 1px solid var(--border, #262c35);
  }

  .tile.selected {
    outline: 2px solid var(--accent, #e6b450);
    outline-offset: -2px;
  }

  .hit {
    position: absolute;
    inset: 0;
    z-index: 1;
    width: 100%;
    height: 100%;
    border: 0;
    padding: 0;
    background: transparent;
    cursor: pointer;
  }

  .thumb,
  .thumb :global(img),
  .thumb :global(.fallback) {
    position: absolute;
    inset: 0;
  }

  .badges {
    position: absolute;
    left: 8px;
    bottom: 8px;
    z-index: 2;
    display: flex;
    gap: 4px;
    flex-wrap: wrap;
    pointer-events: none;
  }

  .star,
  .quick {
    position: absolute;
    z-index: 3;
  }

  .star {
    top: 6px;
    right: 6px;
    width: 26px;
    height: 26px;
    display: grid;
    place-items: center;
    border: 1px solid var(--border, #262c35);
    border-radius: 6px;
    background: color-mix(in srgb, var(--surface, #15181d) 80%, transparent);
    color: var(--accent, #e6b450);
    font-size: 16px;
    line-height: 1;
    cursor: pointer;
  }

  .quick {
    right: 8px;
    bottom: 8px;
    opacity: 0;
    transition: opacity 120ms ease;
  }

  .tile:hover .quick,
  .tile:focus-within .quick {
    opacity: 1;
  }

  .action {
    border: 1px solid var(--border, #262c35);
    border-radius: 6px;
    padding: 4px 10px;
    background: color-mix(in srgb, var(--surface, #15181d) 88%, transparent);
    color: var(--text, #e8ebef);
    font-size: 11px;
    cursor: pointer;
  }

  .action.primary {
    border-color: var(--accent, #e6b450);
    color: var(--accent, #e6b450);
  }

  .action:hover:not(:disabled) {
    border-color: var(--accent, #e6b450);
    color: var(--accent, #e6b450);
  }

  .action:disabled {
    opacity: 0.55;
    cursor: default;
  }

  .progress {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    z-index: 3;
    height: 4px;
    background: var(--surface-2, #1c2027);
  }

  .fill {
    display: block;
    height: 100%;
    border-radius: 999px;
    background: var(--accent, #e6b450);
  }

  .progress.indeterminate .fill {
    animation: slide 1.1s ease-in-out infinite;
  }

  .progress-label {
    position: absolute;
    right: 6px;
    bottom: 6px;
    font: 10px var(--font-mono, monospace);
    color: var(--text, #e8ebef);
    text-shadow: 0 1px 2px #000;
  }

  .caption {
    padding: 7px 2px 0;
  }

  .title {
    font-size: 13px;
    color: var(--text, #e8ebef);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .subtitle {
    font-size: 11.5px;
    color: var(--text-muted, #8d97a5);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .skeleton .tile {
    background: linear-gradient(
      100deg,
      var(--surface-2, #1c2027) 30%,
      var(--chip, #1f252e) 50%,
      var(--surface-2, #1c2027) 70%
    );
    background-size: 200% 100%;
    animation: shimmer 1.4s linear infinite;
  }

  @keyframes shimmer {
    to { background-position: -200% 0; }
  }

  @keyframes slide {
    0% { transform: translateX(-100%); }
    100% { transform: translateX(300%); }
  }

  .panel,
  .empty {
    margin: 24px 20px;
    padding: 28px;
    text-align: center;
    border: 1px dashed var(--border, #262c35);
    border-radius: var(--radius, 8px);
    color: var(--text-muted, #8d97a5);
    font-size: 13px;
  }

  .panel.error {
    border-color: var(--danger, #e5665c);
    color: var(--danger, #e5665c);
  }

  .panel p,
  .empty p {
    margin: 8px 0 0;
    font-size: 12px;
  }

  .empty h2 {
    margin: 0 0 12px;
    font: 500 17px var(--font-display, sans-serif);
    color: var(--text, #e8ebef);
  }

  .inline-error {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 8px 20px 0;
    padding: 8px 12px;
    border: 1px solid var(--danger, #e5665c);
    border-radius: var(--radius, 8px);
    color: var(--danger, #e5665c);
    font-size: 12px;
  }

  .inline-error button {
    margin-left: auto;
    border: 0;
    background: none;
    color: var(--accent, #e6b450);
    cursor: pointer;
    text-decoration: underline;
  }

  .btn {
    border: 1px solid var(--border, #262c35);
    border-radius: var(--radius, 8px);
    padding: 7px 14px;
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

  .load-more {
    display: flex;
    justify-content: center;
    padding: 0 20px 28px;
  }

  .ghost {
    width: 100%;
    padding: 10px;
    border: 1px dashed var(--border, #262c35);
    border-radius: var(--radius, 8px);
    background: transparent;
    color: var(--text-muted, #8d97a5);
    cursor: pointer;
  }

  .ghost:hover:not(:disabled) {
    color: var(--accent, #e6b450);
    border-color: var(--accent, #e6b450);
  }

  .ghost:disabled {
    opacity: 0.6;
    cursor: default;
  }

  @media (prefers-reduced-motion: reduce) {
    .skeleton .tile,
    .progress.indeterminate .fill { animation: none; }
    .quick { opacity: 1; }
  }
</style>
