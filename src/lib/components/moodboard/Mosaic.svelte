<script lang="ts">
  import { fileUrl, remoteKey } from "../../api";
  import { previewPaths } from "../../preview";
  import { originLabel, providerLabel } from "../../providers";
  import { store } from "../../store.svelte";
  import type { DownloadEvent, DownloadState, RemoteWallpaper, Wallpaper } from "../../types";
  import Thumb from "../shared/Thumb.svelte";

  let {
    mode,
    items,
    loadingMore = false,
    hasMore = false,
    onLoadMore,
  }: {
    mode: "library" | "remote";
    items: (Wallpaper | RemoteWallpaper)[];
    loadingMore?: boolean;
    hasMore?: boolean;
    onLoadMore?: () => void;
  } = $props();

  const skeletons = [1.4, 1.0, 1.65, 1.2, 1.5, 0.95, 1.35, 1.1];

  const keyOf = (item: Wallpaper | RemoteWallpaper) =>
    "id" in item ? item.id : `${item.provider}:${item.remoteId}`;

  const ratioOf = (item: Wallpaper | RemoteWallpaper) =>
    item.width && item.height
      ? String(Math.min(1.85, Math.max(0.72, item.width / item.height)))
      : "4 / 3";

  const srcOf = (item: Wallpaper | RemoteWallpaper) => {
    if ("id" in item) {
      const path = previewPaths(item).imagePath;
      return path ? fileUrl(path) : null;
    }
    return item.thumbUrl;
  };

  const videoSrcOf = (item: Wallpaper | RemoteWallpaper) => {
    if (!("id" in item)) return null;
    const path = previewPaths(item).videoPath;
    return path ? fileUrl(path) : null;
  };

  const isSelected = (item: Wallpaper | RemoteWallpaper) =>
    "id" in item
      ? store.selectedId === item.id
      : store.remotePreview?.provider === item.provider &&
        store.remotePreview?.remoteId === item.remoteId;

  const isPlaying = (id: string) =>
    store.desktop.live.wallpaperId === id && store.desktop.mode === "live";

  const downloadOf = (item: RemoteWallpaper) =>
    store.visibleDownloads[remoteKey(item.provider, item.remoteId)];

  const downloadedOf = (item: RemoteWallpaper) =>
    store.downloadedWallpaperFor(item.provider, item.remoteId);

  const percent = (download: DownloadEvent) =>
    download.total && download.total > 0
      ? Math.min(100, Math.round((download.received / download.total) * 100))
      : 0;

  function select(item: Wallpaper | RemoteWallpaper) {
    if ("id" in item) store.selectLibraryItem(item.id);
    else store.selectRemote(item);
  }

  function libraryAction(item: Wallpaper) {
    if (item.kind === "image") {
      void store.setStatic(item.id);
    } else if (isPlaying(item.id)) {
      void store.stopLive();
    } else {
      void store.playLive(item.id);
    }
  }

  function remoteAction(
    item: RemoteWallpaper,
    state: DownloadState | undefined,
    downloadedId: string | undefined,
  ) {
    if (state === "queued" || state === "downloading") return;
    if (state === "failed") {
      void store.startDownload(item);
    } else if (downloadedId) {
      void store.setStatic(downloadedId);
    } else {
      void store.startDownload(item);
    }
  }
</script>

<div class="mosaic">
  {#if mode === "remote" && store.discover.loading && items.length === 0}
    {#each skeletons as ratio}
      <div class="card skeleton" style:aspect-ratio={ratio}></div>
    {/each}
  {:else}
    {#each items as item (keyOf(item))}
      <article class={["card", isSelected(item) && "selected"]}>
        <div class="visual" style:aspect-ratio={ratioOf(item)}>
          <Thumb
            src={srcOf(item)}
            videoSrc={videoSrcOf(item)}
            accent={"id" in item ? item.accentColor : null}
            kind={"id" in item ? item.kind : "image"}
            label={item.format}
            alt={item.title}
          />
        </div>

        {#if mode === "remote" && !("id" in item) && store.discover.providerId === "all"}
          <span class="source">{providerLabel(item.provider)}</span>
        {/if}

        <div class="caption">
          <span class="title">{item.title}</span>
          <span class="sub">
            {#if "id" in item}
              {originLabel(item.origin)} · {item.format}
            {:else}
              {providerLabel(item.provider)} · {item.format}
            {/if}
          </span>
        </div>

        <button class="hit" aria-label={`Select ${item.title}; double-click for full preview`} onclick={() => select(item)} ondblclick={() => store.openPreview()}></button>

        {#if "id" in item}
          <button
            class="fav"
            aria-label={item.favorite ? "Remove from favorites" : "Add to favorites"}
            onclick={() => void store.setFavorite(item.id, !item.favorite)}
          >
            {item.favorite ? "♥" : "♡"}
          </button>
          <button class="quick" onclick={() => libraryAction(item)}>
            {item.kind === "live" ? (isPlaying(item.id) ? "Stop" : "Play") : "Set"}
          </button>
        {:else}
          <button
            class="quick"
            disabled={downloadOf(item)?.state === "queued" || downloadOf(item)?.state === "downloading"}
            onclick={() => remoteAction(item, downloadOf(item)?.state, downloadedOf(item)?.id)}
          >
            {#if downloadOf(item)?.state === "queued" || downloadOf(item)?.state === "downloading"}
              {percent(downloadOf(item)!)}%
            {:else if downloadOf(item)?.state === "failed"}
              Retry
            {:else if downloadedOf(item)}
              Set
            {:else}
              Download
            {/if}
          </button>
          {#if downloadOf(item)?.state === "queued" || downloadOf(item)?.state === "downloading"}
            <div
              class={["progress", !downloadOf(item)!.total && "indeterminate"]}
              style:width={downloadOf(item)!.total ? `${percent(downloadOf(item)!)}%` : "35%"}
            ></div>
          {/if}
        {/if}
      </article>
    {/each}
  {/if}
</div>

{#if hasMore}
  <div class="footer">
    <button class="more" disabled={loadingMore} onclick={() => onLoadMore?.()}>
      {loadingMore ? "Loading…" : "Show more"}
    </button>
  </div>
{/if}

<style>
  .mosaic {
    column-width: 252px;
    column-gap: 16px;
    width: 100%;
    max-width: 1360px;
    margin: 0 auto;
  }

  .card {
    position: relative;
    break-inside: avoid;
    margin-bottom: 16px;
    border: 1px solid var(--border, #e0d6c6);
    border-radius: var(--radius-lg, 22px);
    overflow: hidden;
    background: var(--surface, #fbf8f2);
    box-shadow: 0 6px 18px rgb(74 52 30 / 0.08);
    transition:
      transform 160ms ease,
      box-shadow 160ms ease;
  }

  @media (prefers-reduced-motion: no-preference) {
    .card:hover {
      transform: translateY(-2px);
      box-shadow: 0 12px 26px rgb(74 52 30 / 0.14);
    }
  }

  .card.selected {
    outline: 2px solid var(--accent, #b4552d);
    outline-offset: 1px;
  }

  .visual {
    width: 100%;
    overflow: hidden;
    background: #1b1714;
  }

  .caption {
    position: absolute;
    inset: auto 0 0;
    z-index: 2;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 30px 14px 12px;
    background: linear-gradient(transparent, rgb(30 22 16 / 0.84));
    color: #fff8f0;
    opacity: 0;
    pointer-events: none;
    transition: opacity 160ms ease;
  }

  .card:hover .caption,
  .card:focus-within .caption {
    opacity: 1;
  }

  .source {
    position: absolute;
    top: 10px;
    left: 10px;
    z-index: 2;
    max-width: calc(100% - 64px);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    padding: 3px 8px;
    border-radius: 999px;
    background: rgb(30 22 16 / 0.78);
    color: #fff8f0;
    font-size: 10px;
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    pointer-events: none;
  }

  .title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 13px;
  }

  .sub {
    font-size: 11px;
    opacity: 0.8;
  }

  .hit {
    position: absolute;
    inset: 0;
    z-index: 1;
    border: 0;
    background: none;
    cursor: pointer;
  }

  .fav,
  .quick {
    position: absolute;
    z-index: 3;
    border: 1px solid var(--border, #e0d6c6);
    background: var(--surface, #fbf8f2);
    color: var(--text, #2a2520);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }

  .fav {
    top: 10px;
    right: 10px;
    width: 30px;
    height: 30px;
    border-radius: 50%;
    font-size: 16px;
  }

  .quick {
    right: 12px;
    bottom: 12px;
    padding: 5px 12px;
    border-radius: 999px;
    background: var(--accent, #b4552d);
    border-color: var(--accent, #b4552d);
    color: var(--accent-contrast, #fff8f0);
  }

  .quick:disabled {
    opacity: 0.8;
    cursor: default;
  }

  .progress {
    position: absolute;
    left: 0;
    bottom: 0;
    z-index: 3;
    height: 3px;
    background: var(--accent, #b4552d);
  }

  .indeterminate {
    animation: slide 1.1s ease-in-out infinite alternate;
  }

  .skeleton {
    aspect-ratio: 4 / 3;
    background: var(--surface-2, #efe8dc);
    animation: shimmer 1.3s ease-in-out infinite alternate;
  }

  .footer {
    display: flex;
    justify-content: center;
    padding: 22px 0 8px;
  }

  .more {
    padding: 9px 22px;
    border: 1px solid var(--border, #e0d6c6);
    border-radius: 999px;
    background: var(--surface, #fbf8f2);
    color: var(--text, #2a2520);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }

  .more:disabled {
    opacity: 0.6;
    cursor: default;
  }

  @keyframes shimmer {
    from {
      opacity: 0.5;
    }
    to {
      opacity: 1;
    }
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
    .skeleton,
    .indeterminate {
      animation: none;
    }
  }
</style>
