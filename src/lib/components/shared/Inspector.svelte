<script lang="ts">
  import { store } from "../../store.svelte";
  import { remoteKey } from "../../api";
  import {
    formatAspectRatio,
    formatBytes,
    formatDuration,
    formatResolution,
  } from "../../format";
  import { originLabel, providerLabel } from "../../providers";
  import Badge from "./Badge.svelte";

  let { variant }: { variant: "library" | "remote" } = $props();

  const libraryItem = $derived(
    store.visibleItems.find((item) => item.id === store.selectedId) ?? null,
  );
  const remoteItem = $derived(store.remotePreview);
  const downloaded = $derived(
    remoteItem ? store.downloadedWallpaperFor(remoteItem.provider, remoteItem.remoteId) : null,
  );
  const download = $derived(
    remoteItem ? store.visibleDownloads[remoteKey(remoteItem.provider, remoteItem.remoteId)] : null,
  );
  const playingThis = $derived(
    libraryItem?.kind === "live" && store.desktop.live.wallpaperId === libraryItem.id,
  );
  const progressPercent = $derived.by(() => {
    if (!download || !download.total) return null;
    return Math.min(100, Math.round((download.received / download.total) * 100));
  });
</script>

<aside class="inspector">
  {#if variant === "library" && libraryItem}
    <header class="head">
      <div class="eyebrow">Wallpaper details</div>
      <h2>{libraryItem.title}</h2>
      <div class="badges">
        {#if libraryItem.kind === "live"}<Badge tone="live">Live</Badge>{/if}
        <Badge>{libraryItem.format}</Badge>
        {#if libraryItem.origin !== "local"}<Badge tone="accent">{originLabel(libraryItem.origin)}</Badge>{/if}
      </div>
    </header>
    <button class="btn preview-btn" title="Full preview" onclick={() => store.openPreview()}>
      <span>Open full preview</span>
      <span class="glyph" aria-hidden="true">⤢</span>
    </button>
    <dl class="info">
      <dt>Resolution</dt>
      <dd>{formatResolution(libraryItem.width, libraryItem.height)}</dd>
      <dt>Aspect ratio</dt>
      <dd>{formatAspectRatio(libraryItem.width, libraryItem.height)}</dd>
      <dt>File size</dt>
      <dd>{formatBytes(libraryItem.fileSize)}</dd>
      <dt>Format</dt>
      <dd>{libraryItem.format ? libraryItem.format.toUpperCase() : "—"}</dd>
      <dt>Type</dt>
      <dd>{libraryItem.kind === "live" ? "Live" : "Image"}</dd>
      {#if libraryItem.durationMs != null}
        <dt>Duration</dt>
        <dd>{formatDuration(libraryItem.durationMs)}</dd>
      {/if}
      <dt>Added</dt>
      <dd>{new Date(libraryItem.addedAt * 1000).toLocaleDateString()}</dd>
      <dt>File name</dt>
      <dd>{libraryItem.fileName}</dd>
    </dl>
    {#if libraryItem.author || libraryItem.license}
      <div class="credits">
        <div class="eyebrow">Credit</div>
        <div class="credit-author">{libraryItem.author ?? "Unknown author"}</div>
        <div>
          {#if libraryItem.licenseUrl}
            <button class="link" onclick={() => void store.openExternal(libraryItem.licenseUrl!)}
              >{libraryItem.license ?? "License"}</button
            >
          {:else}
            {libraryItem.license ?? "See source for license"}
          {/if}
        </div>
        {#if libraryItem.creditText}<div class="muted">{libraryItem.creditText}</div>{/if}
        {#if libraryItem.sourceUrl}
          <button class="link" onclick={() => void store.openExternal(libraryItem.sourceUrl!)}
            >View source</button
          >
        {/if}
      </div>
    {/if}
    <div class="actions">
      {#if libraryItem.kind === "image"}
        <button class="btn primary" onclick={() => void store.setStatic(libraryItem.id)}
          >Set as wallpaper</button
        >
      {:else if playingThis}
        <button class="btn" onclick={() => void store.pauseLive(!store.desktop.live.phase.startsWith("paused"))}
          >{store.desktop.live.phase.startsWith("paused") ? "Resume" : "Pause"}</button
        >
        <button class="btn" onclick={() => void store.stopLive()}>Stop</button>
      {:else}
        <button class="btn primary" onclick={() => void store.playLive(libraryItem.id)}
          >Play live wallpaper</button
        >
      {/if}
      <button class="btn" onclick={() => store.setFavorite(libraryItem.id, !libraryItem.favorite)}>
        {libraryItem.favorite ? "★ Favorited" : "☆ Favorite"}
      </button>
      <button class="btn" onclick={() => void store.reveal(libraryItem.id)}>Reveal in Explorer</button>
      <button class="btn danger" onclick={() => store.requestRemove(libraryItem.id)}>Remove…</button>
    </div>
  {:else if variant === "remote" && remoteItem}
    <header class="head">
      <div class="eyebrow">Remote wallpaper</div>
      <h2>{remoteItem.title}</h2>
      <div class="badges">
        <Badge tone="accent">{providerLabel(remoteItem.provider)}</Badge>
        <Badge>{remoteItem.format}</Badge>
        {#if remoteItem.width && remoteItem.height}
          <Badge>{formatResolution(remoteItem.width, remoteItem.height)}</Badge>
        {/if}
      </div>
    </header>
    <button class="btn preview-btn" title="Full preview" onclick={() => store.openPreview()}>
      <span>Open full preview</span>
      <span class="glyph" aria-hidden="true">⤢</span>
    </button>
    <dl class="info">
      <dt>Resolution</dt>
      <dd>{formatResolution(remoteItem.width, remoteItem.height)}</dd>
      <dt>Aspect ratio</dt>
      <dd>{formatAspectRatio(remoteItem.width, remoteItem.height)}</dd>
      <dt>File size</dt>
      <dd>{remoteItem.fileSize != null ? formatBytes(remoteItem.fileSize) : "—"}</dd>
      <dt>Format</dt>
      <dd>{remoteItem.format ? remoteItem.format.toUpperCase() : "—"}</dd>
      <dt>Provider</dt>
      <dd class="cap">{providerLabel(remoteItem.provider)}</dd>
      <dt>Wallpaper ID</dt>
      <dd>{remoteItem.remoteId || "—"}</dd>
    </dl>
    {#if remoteItem.author || remoteItem.license}
      <div class="credits">
        <div class="eyebrow">Credit</div>
        <div class="credit-author">{remoteItem.author ?? "Unknown author"}</div>
        <div>{remoteItem.license ?? "See source for license"}</div>
        {#if remoteItem.creditText}<div class="muted">{remoteItem.creditText}</div>{/if}
        <button class="link" onclick={() => void store.openExternal(remoteItem.sourceUrl)}
          >View source</button
        >
      </div>
    {/if}
    <div class="actions">
      {#if downloaded}
        <button class="btn primary" onclick={() => void store.setStatic(downloaded.id)}
          >Set as wallpaper</button
        >
      {:else if download?.state === "downloading" || download?.state === "queued"}
        <div class="progress">
          {#if progressPercent != null}
            {progressPercent}% · {formatBytes(download.received)} / {formatBytes(download.total!)}
          {:else}
            {formatBytes(download.received)}
          {/if}
        </div>
      {:else}
        <button class="btn primary" onclick={() => void store.startDownload(remoteItem)}
          >Download</button
        >
      {/if}
    </div>
  {:else}
    <p class="muted">Select something to see its details.</p>
  {/if}
</aside>

<style>
  .inspector {
    height: 100%;
    overflow-y: auto;
    padding: 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    font-size: 12px;
    line-height: 1.45;
  }
  .head {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  .eyebrow {
    font: 600 10px/1.2 var(--font-mono, monospace);
    letter-spacing: 0.14em;
    text-transform: uppercase;
    color: var(--text-muted, #8d97a5);
  }
  h2 {
    margin: 0;
    font: 500 16px/1.3 var(--font-display, sans-serif);
    overflow-wrap: anywhere;
  }
  .badges {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }
  .preview-btn {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    border-color: var(--accent, #e6b450);
    background: transparent;
    color: var(--accent, #e6b450);
    font-weight: 500;
  }
  .preview-btn:hover {
    background: color-mix(in srgb, var(--accent, #e6b450) 12%, transparent);
  }
  .preview-btn .glyph {
    font-family: var(--font-mono, monospace);
    opacity: 0.8;
  }
  .info {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    gap: 6px 12px;
    margin: 0;
    padding: 10px 0;
    border-top: 1px solid var(--border, #262c35);
    border-bottom: 1px solid var(--border, #262c35);
  }
  .info dt {
    color: var(--text-muted, #8d97a5);
  }
  .info dd {
    margin: 0;
    min-width: 0;
    text-align: right;
    font: 11px/1.45 var(--font-mono, monospace);
    font-variant-numeric: tabular-nums;
    overflow-wrap: anywhere;
  }
  .info dd.cap {
    text-transform: capitalize;
  }
  .credits {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .credit-author {
    font-weight: 500;
  }
  .muted {
    color: var(--text-muted, #8d97a5);
  }
  .actions {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-top: auto;
    padding-top: 2px;
  }
  .btn {
    padding: 7px 10px;
    border-radius: var(--radius, 8px);
    border: 1px solid var(--border, #262c35);
    background: var(--surface-2, #1c2027);
    color: var(--text, #e8ebef);
    font: inherit;
    cursor: pointer;
    text-align: left;
  }
  .btn:hover {
    border-color: var(--text-muted, #8d97a5);
  }
  .primary {
    border-color: var(--accent, #e6b450);
    background: var(--accent, #e6b450);
    color: var(--accent-contrast, #14110a);
    font-weight: 600;
  }
  .primary:hover {
    border-color: var(--accent, #e6b450);
  }
  .danger {
    border-color: var(--danger, #e5665c);
    color: var(--danger, #e5665c);
  }
  .link {
    background: none;
    border: 0;
    padding: 0;
    color: var(--accent, #e6b450);
    font: inherit;
    text-align: left;
    cursor: pointer;
    text-decoration: underline;
  }
  .progress {
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 7px 10px;
    border: 1px solid var(--border, #262c35);
    border-radius: var(--radius, 8px);
    background: var(--surface-2, #1c2027);
    color: var(--text-muted, #8d97a5);
    font: 11px/1.4 var(--font-mono, monospace);
    font-variant-numeric: tabular-nums;
  }
</style>
