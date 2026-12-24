<script lang="ts">
  import { fileUrl, remoteKey } from "../../api";
  import { formatAspectRatio, formatResolution } from "../../format";
  import { originLabel, providerLabel } from "../../providers";
  import { store } from "../../store.svelte";
  import Badge from "./Badge.svelte";

  const remoteItem = $derived(store.previewOpen ? store.remotePreview : null);
  const libraryItem = $derived(
    store.previewOpen && !store.remotePreview
      ? (store.visibleItems.find((item) => item.id === store.selectedId) ?? null)
      : null,
  );
  const active = $derived(
    remoteItem
      ? ({ kind: "remote", remote: remoteItem } as const)
      : libraryItem
        ? ({ kind: "library", item: libraryItem } as const)
        : null,
  );
  const activeKey = $derived(
    remoteItem
      ? `remote:${remoteItem.provider}:${remoteItem.remoteId}`
      : libraryItem
        ? `library:${libraryItem.id}`
        : null,
  );

  const title = $derived(remoteItem?.title ?? libraryItem?.title ?? "");
  const activeFormat = $derived((remoteItem?.format ?? libraryItem?.format ?? "").toUpperCase());

  const metaLine = $derived.by(() => {
    if (!active) return "";
    const item = active.kind === "remote" ? active.remote : active.item;
    const parts = [
      formatResolution(item.width, item.height),
      formatAspectRatio(item.width, item.height),
      activeFormat,
      active.kind === "remote"
        ? providerLabel(active.remote.provider)
        : originLabel(active.item.origin),
    ];
    return parts.filter(Boolean).join(" · ");
  });

  const remoteDownload = $derived(
    active?.kind === "remote"
      ? store.visibleDownloads[remoteKey(active.remote.provider, active.remote.remoteId)]
      : undefined,
  );
  const downloaded = $derived(
    active?.kind === "remote"
      ? store.downloadedWallpaperFor(active.remote.provider, active.remote.remoteId)
      : undefined,
  );
  const downloadPercent = $derived(
    remoteDownload?.total && remoteDownload.total > 0
      ? Math.min(100, Math.round((remoteDownload.received / remoteDownload.total) * 100))
      : null,
  );
  const playingThis = $derived(
    active?.kind === "library" &&
      active.item.kind === "live" &&
      store.desktop.live.wallpaperId === active.item.id &&
      store.desktop.live.phase !== "idle" &&
      store.desktop.live.phase !== "error",
  );

  let imageStage = $state<"full" | "thumb" | "failed">("full");
  let imageLoading = $state(true);
  let imageFailed = $state(false);
  let videoFailed = $state(false);
  let posterFailed = $state(false);
  let closeButton = $state<HTMLButtonElement | null>(null);
  let videoEl = $state<HTMLVideoElement | null>(null);
  let visible = $state(!document.hidden);

  const remoteSrc = $derived.by(() => {
    if (active?.kind !== "remote" || imageStage === "failed") return null;
    const { fullUrl, thumbUrl } = active.remote;
    return imageStage === "full" ? fullUrl || thumbUrl || null : thumbUrl || null;
  });

  const isImage = $derived(
    active === null ? false : active.kind === "remote" || active.item.kind === "image",
  );
  const hasImage = $derived(
    active === null
      ? false
      : active.kind === "remote"
        ? remoteSrc !== null
        : active.item.kind === "image" && !imageFailed,
  );
  const loadingLabel = $derived(
    active?.kind === "remote" && imageStage === "full" ? "Loading full image…" : "Loading image…",
  );

  function fallbackBackground(accent: string | null): string {
    return `linear-gradient(135deg, color-mix(in srgb, ${accent ?? "#5b6470"} 55%, #10131a), #10131a)`;
  }

  function handleImageLoad() {
    imageLoading = false;
  }

  function handleRemoteError() {
    if (active?.kind !== "remote") return;
    const { fullUrl, thumbUrl } = active.remote;
    if (imageStage === "full" && fullUrl && thumbUrl && thumbUrl !== fullUrl) {
      imageStage = "thumb";
      imageLoading = true;
      return;
    }
    imageStage = "failed";
    imageLoading = false;
  }

  function handleLibraryImageError() {
    imageFailed = true;
    imageLoading = false;
  }

  function handleBackdropClick(event: MouseEvent) {
    if (event.target === event.currentTarget) store.closePreview();
  }

  $effect(() => {
    const key = activeKey;
    if (!key) return;
    imageStage = "full";
    imageLoading = true;
    imageFailed = false;
    videoFailed = false;
    posterFailed = false;
  });

  $effect(() => {
    if (activeKey && closeButton) closeButton.focus();
  });

  $effect(() => {
    const onChange = () => (visible = !document.hidden);
    document.addEventListener("visibilitychange", onChange);
    return () => document.removeEventListener("visibilitychange", onChange);
  });

  $effect(() => {
    if (!videoEl) return;
    void activeKey;
    if (visible) void videoEl.play().catch(() => {});
    else videoEl.pause();
  });
</script>

{#if active}
  <div class="backdrop" role="presentation" onclick={handleBackdropClick}>
    <div
      class="dialog"
      role="dialog"
      aria-modal="true"
      aria-label={title || "Wallpaper preview"}
      tabindex="-1"
    >
      <button
        class="close"
        type="button"
        bind:this={closeButton}
        aria-label="Close preview"
        onclick={() => store.closePreview()}
      >
        ×
      </button>

      <div class="stage">
        {#if active.kind === "remote"}
          {#if remoteSrc}
            <img
              class="media"
              src={remoteSrc}
              alt={active.remote.title}
              onload={handleImageLoad}
              onerror={handleRemoteError}
            />
          {:else}
            <div
              class="fallback"
              style:background={fallbackBackground(null)}
              role="img"
              aria-label={`${active.remote.title} preview unavailable`}
            >
              <span class="glyph" aria-hidden="true">▧</span>
              <span class="label">{activeFormat}</span>
            </div>
          {/if}
        {:else if active.item.kind === "image"}
          {#if !imageFailed}
            <img
              class="media"
              src={fileUrl(active.item.path)}
              alt={active.item.title}
              onload={handleImageLoad}
              onerror={handleLibraryImageError}
            />
          {:else}
            <div
              class="fallback"
              style:background={fallbackBackground(active.item.accentColor)}
              role="img"
              aria-label={`${active.item.title} preview unavailable`}
            >
              <span class="glyph" aria-hidden="true">▧</span>
              <span class="label">{activeFormat}</span>
            </div>
          {/if}
        {:else}
          {#if !videoFailed}
            <!-- svelte-ignore a11y_media_has_caption -->
            <video
              bind:this={videoEl}
              class="media"
              src={fileUrl(active.item.path)}
              poster={active.item.thumbPath ? fileUrl(active.item.thumbPath) : undefined}
              controls
              autoplay
              loop
              muted
              playsinline
              onerror={() => (videoFailed = true)}
            ></video>
          {:else if active.item.thumbPath && !posterFailed}
            <img
              class="media"
              src={fileUrl(active.item.thumbPath)}
              alt={active.item.title}
              onerror={() => (posterFailed = true)}
            />
          {:else}
            <div
              class="fallback"
              style:background={fallbackBackground(active.item.accentColor)}
              role="img"
              aria-label={`${active.item.title} preview unavailable`}
            >
              <span class="glyph" aria-hidden="true">▶</span>
              <span class="label">{activeFormat}</span>
            </div>
          {/if}
        {/if}

        {#if isImage && imageLoading && hasImage}
          <div class="loading" role="status">{loadingLabel}</div>
        {/if}
      </div>

      <footer class="bar">
        <div class="info">
          <div class="title-row">
            <h2 title={title}>{title}</h2>
            {#if active.kind === "library" && active.item.kind === "live"}
              <Badge tone="live">Live</Badge>
            {/if}
          </div>
          <div class="meta">{metaLine}</div>
        </div>

        <div class="action-wrap">
          {#if active.kind === "remote"}
            {#if downloaded}
              <button
                class="action"
                type="button"
                onclick={() => void store.setStatic(downloaded.id)}
              >
                Set as wallpaper
              </button>
            {:else if remoteDownload?.state === "queued" || remoteDownload?.state === "downloading"}
              <button class="action" type="button" disabled>
                {downloadPercent !== null ? `Downloading ${downloadPercent}%` : "Downloading…"}
              </button>
            {:else}
              <button
                class="action"
                type="button"
                onclick={() => void store.startDownload(active.remote)}
              >
                Download
              </button>
            {/if}
          {:else if active.item.kind === "image"}
            <button
              class="action"
              type="button"
              onclick={() => void store.setStatic(active.item.id)}
            >
              Set as wallpaper
            </button>
          {:else if playingThis}
            <button class="action" type="button" onclick={() => void store.stopLive()}>
              Stop
            </button>
          {:else}
            <button
              class="action"
              type="button"
              onclick={() => void store.playLive(active.item.id)}
            >
              Play live wallpaper
            </button>
          {/if}
        </div>
      </footer>
    </div>
  </div>
{/if}

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 90;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 16px;
    background: rgb(0 0 0 / 0.72);
  }

  .dialog {
    position: relative;
    display: flex;
    flex-direction: column;
    width: min(1400px, 94vw);
    max-width: calc(100vw - 32px);
    height: min(calc(100vh - 32px), 900px);
    max-height: calc(100vh - 32px);
    overflow: hidden;
    background: var(--surface, #15181d);
    border: 1px solid var(--border, #262c35);
    border-radius: var(--radius, 8px);
    box-shadow: 0 24px 64px rgb(0 0 0 / 0.55);
    color: var(--text, #e8ebef);
  }

  .close {
    position: absolute;
    top: 10px;
    right: 10px;
    z-index: 2;
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    padding: 0;
    border: 1px solid var(--border, #262c35);
    border-radius: 999px;
    background: rgb(14 16 19 / 0.78);
    color: var(--text, #e8ebef);
    font-size: 22px;
    line-height: 1;
    cursor: pointer;
  }

  .close:hover {
    border-color: var(--accent, #e6b450);
    color: var(--accent, #e6b450);
  }

  .close:focus-visible,
  .action:focus-visible {
    outline: 2px solid var(--accent, #e6b450);
    outline-offset: 2px;
  }

  .stage {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    background: var(--bg, #0e1013);
  }

  .media {
    display: block;
    max-width: 100%;
    max-height: 100%;
    width: auto;
    height: auto;
    object-fit: contain;
  }

  .fallback {
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    color: #e8ebef;
  }

  .fallback .glyph {
    font-size: 34px;
    opacity: 0.85;
  }

  .fallback .label {
    font: 600 11px/1.5 var(--font-mono, monospace);
    letter-spacing: 0.14em;
    opacity: 0.75;
  }

  .loading {
    position: absolute;
    top: 50%;
    left: 50%;
    transform: translate(-50%, -50%);
    padding: 6px 12px;
    border: 1px solid var(--border, #262c35);
    border-radius: 999px;
    background: rgb(14 16 19 / 0.82);
    color: var(--text-muted, #8d97a5);
    font-size: 12px;
    line-height: 1.4;
    white-space: nowrap;
    pointer-events: none;
  }

  .bar {
    flex: 0 0 auto;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 12px 16px;
    padding: 12px 16px;
    border-top: 1px solid var(--border, #262c35);
    background: var(--surface, #15181d);
  }

  .info {
    flex: 1 1 220px;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .title-row {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  h2 {
    margin: 0;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text, #e8ebef);
    font: 500 16px/1.3 var(--font-display, sans-serif);
  }

  .meta {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text-muted, #8d97a5);
    font: 11px/1.4 var(--font-mono, monospace);
    letter-spacing: 0.02em;
  }

  .action-wrap {
    flex: 0 0 auto;
  }

  .action {
    padding: 9px 16px;
    border: 1px solid var(--accent, #e6b450);
    border-radius: var(--radius, 8px);
    background: var(--accent, #e6b450);
    color: var(--accent-contrast, #14110a);
    font-family: inherit;
    font-size: 12px;
    font-weight: 600;
    line-height: 1.2;
    white-space: nowrap;
    cursor: pointer;
  }

  .action:hover:not(:disabled) {
    filter: brightness(1.06);
  }

  .action:disabled {
    border-color: var(--border, #262c35);
    background: var(--surface-2, #1c2027);
    color: var(--text-muted, #8d97a5);
    cursor: default;
  }
</style>
