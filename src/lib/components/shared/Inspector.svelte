<script lang="ts">
  import { store } from "../../store.svelte";
  import { fileUrl, remoteKey } from "../../api";
  import { formatBytes, formatDuration } from "../../format";
  import Thumb from "./Thumb.svelte";
  import Badge from "./Badge.svelte";

  let { variant }: { variant: "library" | "remote" } = $props();

  const libraryItem = $derived(
    store.items.find((item) => item.id === store.selectedId) ?? null,
  );
  const remoteItem = $derived(store.remotePreview);
  const downloaded = $derived(
    remoteItem ? store.downloadedWallpaperFor(remoteItem.provider, remoteItem.remoteId) : null,
  );
  const download = $derived(
    remoteItem ? store.downloads[remoteKey(remoteItem.provider, remoteItem.remoteId)] : null,
  );
  const playingThis = $derived(
    libraryItem?.kind === "live" && store.desktop.live.wallpaperId === libraryItem.id,
  );
</script>

<aside class="inspector">
  {#if variant === "library" && libraryItem}
    <Thumb
      src={libraryItem.thumbPath ? fileUrl(libraryItem.thumbPath) : null}
      accent={libraryItem.accentColor}
      kind={libraryItem.kind}
      label={libraryItem.format}
      alt={libraryItem.title}
    />
    <h2>{libraryItem.title}</h2>
    <div class="badges">
      {#if libraryItem.kind === "live"}<Badge tone="live">Live</Badge>{/if}
      <Badge>{libraryItem.format}</Badge>
      {#if libraryItem.origin !== "local"}<Badge tone="accent">{libraryItem.origin}</Badge>{/if}
    </div>
    <dl class="meta">
      <dt>Size</dt><dd>{libraryItem.width ?? "—"}×{libraryItem.height ?? "—"}</dd>
      <dt>File size</dt><dd>{formatBytes(libraryItem.fileSize)}</dd>
      {#if libraryItem.durationMs}<dt>Duration</dt><dd>{formatDuration(libraryItem.durationMs)}</dd>{/if}
      <dt>Added</dt><dd>{new Date(libraryItem.addedAt * 1000).toLocaleDateString()}</dd>
    </dl>
    {#if libraryItem.author || libraryItem.license}
      <div class="credits">
        <div>{libraryItem.author ?? "Unknown author"}</div>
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
    <Thumb src={remoteItem.thumbUrl} alt={remoteItem.title} label={remoteItem.format} />
    <h2>{remoteItem.title}</h2>
    <div class="badges">
      <Badge tone="accent">{remoteItem.provider}</Badge>
      {#if remoteItem.width}<Badge>{remoteItem.width}×{remoteItem.height}</Badge>{/if}
    </div>
    {#if remoteItem.author || remoteItem.license}
      <div class="credits">
        <div>{remoteItem.author ?? "Unknown author"}</div>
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
        <div class="progress">{download.received} / {download.total ?? "?"} bytes</div>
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
  }
  h2 {
    margin: 0;
    font: 500 16px var(--font-display, sans-serif);
  }
  .badges {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }
  .meta {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 4px 12px;
    margin: 0;
  }
  .meta dt {
    color: var(--text-muted, #8d97a5);
  }
  .meta dd {
    margin: 0;
  }
  .credits {
    border-top: 1px solid var(--border, #262c35);
    padding-top: 10px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .muted {
    color: var(--text-muted, #8d97a5);
  }
  .actions {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-top: auto;
  }
  .btn {
    padding: 7px 10px;
    border-radius: var(--radius, 8px);
    border: 1px solid var(--border, #262c35);
    background: var(--surface-2, #1c2027);
    color: var(--text, #e8ebef);
    cursor: pointer;
    text-align: left;
  }
  .primary {
    border-color: var(--accent, #e6b450);
    color: var(--accent, #e6b450);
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
    text-align: left;
    cursor: pointer;
    text-decoration: underline;
  }
  .progress {
    color: var(--text-muted, #8d97a5);
  }
</style>
