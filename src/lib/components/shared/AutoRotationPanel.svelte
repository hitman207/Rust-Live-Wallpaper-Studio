<script lang="ts">
  import { onMount } from "svelte";
  import { ROTATION_INTERVALS, formatNextRotation, rotationPool } from "../../autoRotation";
  import { fileUrl } from "../../api";
  import { previewPaths } from "../../preview";
  import { store } from "../../store.svelte";
  import type { AutoRotationSource, Wallpaper } from "../../types";
  import Thumb from "./Thumb.svelte";

  let now = $state(Date.now());
  onMount(() => {
    const timer = setInterval(() => (now = Date.now()), 30_000);
    return () => clearInterval(timer);
  });

  const pool = $derived(
    rotationPool(store.visibleItems, store.autoRotation.source, store.autoRotation.selectedIds),
  );
  const candidates = $derived(store.visibleItems.filter((item) => item.kind === "image"));
  const summary = $derived(
    store.autoRotation.source === "favorites"
      ? `${pool.length} favorite${pool.length === 1 ? "" : "s"} in rotation`
      : `${pool.length} selected`,
  );

  function previewSrc(item: Wallpaper) {
    const path = previewPaths(item).imagePath;
    return path ? fileUrl(path) : null;
  }

  function poolSize(source: AutoRotationSource, selectedIds: string[]) {
    return rotationPool(store.visibleItems, source, selectedIds).length;
  }

  function toggleSelected(item: Wallpaper) {
    const ids = store.autoRotation.selectedIds;
    const next = ids.includes(item.id) ? ids.filter((id) => id !== item.id) : [...ids, item.id];
    const enabled =
      store.autoRotation.enabled && poolSize(store.autoRotation.source, next) > 0;
    void store.updateAutoRotation({ selectedIds: next, enabled });
  }

  function chooseSource(source: AutoRotationSource) {
    const enabled =
      store.autoRotation.enabled && poolSize(source, store.autoRotation.selectedIds) > 0;
    void store.updateAutoRotation({ source, enabled });
  }
</script>

{#snippet pickButton(item: Wallpaper, selected: boolean)}
  <button
    type="button"
    class="pick"
    aria-pressed={selected}
    aria-label={`${selected ? "Remove" : "Add"} ${item.title} ${selected ? "from" : "to"} auto rotation`}
    onclick={() => toggleSelected(item)}
  >
    <span class="pick-thumb">
      <Thumb
        src={previewSrc(item)}
        accent={item.accentColor}
        kind={item.kind}
        label={item.format}
        alt={item.title}
        fit="cover"
      />
    </span>
    {#if selected}<span class="check" aria-hidden="true">✓</span>{/if}
    <span class="pick-title">{item.title}</span>
  </button>
{/snippet}

<section class="auto-rotation" aria-label="Wallpaper rotation">
  <div class="head">
    <div class="titles">
      <h2>Wallpaper rotation</h2>
      <p class="muted">Rotate favorites or chosen wallpapers on a schedule.</p>
    </div>
    <label class="switch">
      <input
        type="checkbox"
        aria-label="Enable wallpaper rotation"
        checked={store.autoRotation.enabled}
        disabled={!store.autoRotation.enabled && pool.length === 0}
        onchange={(e) => void store.updateAutoRotation({ enabled: e.currentTarget.checked })}
      />
    </label>
  </div>

  <div class="row">
    <span class="row-label">Change from</span>
    <div class="pills" role="group" aria-label="Change from">
      <button
        type="button"
        class="pill"
        aria-pressed={store.autoRotation.source === "favorites"}
        onclick={() => chooseSource("favorites")}
      >
        Favorites
      </button>
      <button
        type="button"
        class="pill"
        aria-pressed={store.autoRotation.source === "selected"}
        onclick={() => chooseSource("selected")}
      >
        Selected wallpapers
      </button>
    </div>
  </div>

  <div class="row">
    <span class="row-label">Change every</span>
    <div class="pills" role="group" aria-label="Change every">
      {#each ROTATION_INTERVALS as option (option.hours)}
        <button
          type="button"
          class="pill"
          aria-pressed={store.autoRotation.intervalHours === option.hours}
          onclick={() => void store.updateAutoRotation({ intervalHours: option.hours })}
        >
          {option.label}
        </button>
      {/each}
    </div>
  </div>

  <div class="status">
    <span>{summary}</span>
    {#if store.autoRotation.enabled}
      <span>Next change: {formatNextRotation(store.autoRotation.nextChangeAt, now)}</span>
    {/if}
    {#if store.autoRotation.lastChangedAt !== null}
      <span>Last changed: {new Date(store.autoRotation.lastChangedAt).toLocaleString()}</span>
    {/if}
  </div>

  {#if pool.length === 0}
    <p class="muted hint">
      {store.autoRotation.source === "favorites"
        ? "Star a wallpaper below to add it to rotation."
        : "Pick at least one wallpaper below."}
    </p>
  {/if}

  {#if store.autoRotation.source === "selected"}
    {#if candidates.length === 0}
      <p class="muted hint">Import static wallpapers to pick from.</p>
    {:else}
      <div class="picker" role="group" aria-label="Wallpapers in rotation">
        {#each candidates as item (item.id)}
          {@render pickButton(item, store.autoRotation.selectedIds.includes(item.id))}
        {/each}
      </div>
    {/if}
  {/if}
</section>

<style>
  .auto-rotation {
    width: 100%;
    max-width: 1360px;
    margin: 0 auto 24px;
    padding: 26px 28px 28px;
    border: 1px solid var(--border, #262c35);
    border-radius: var(--radius-lg, 16px);
    background: var(--surface, #15181d);
    color: var(--text, #e8ebef);
  }

  .head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 20px;
  }

  .titles {
    min-width: 0;
  }

  h2 {
    margin: 0 0 4px;
    color: var(--text, #e8ebef);
    font: 400 26px var(--font-display, Georgia, serif);
  }

  .muted {
    margin: 0;
    color: var(--text-muted, #8d97a5);
    font-size: 13px;
  }

  .row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px 16px;
    margin-top: 22px;
  }

  .row-label {
    flex: none;
    min-width: 132px;
    color: var(--text-muted, #8d97a5);
    font-size: 13px;
  }

  .pills {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .pill {
    padding: 9px 18px;
    border: 1px solid var(--border, #262c35);
    border-radius: 999px;
    background: var(--chip, #1f252e);
    color: var(--text, #e8ebef);
    font: inherit;
    font-size: 13px;
    cursor: pointer;
  }

  .pill[aria-pressed="true"] {
    border-color: var(--accent, #e6b450);
    background: color-mix(in srgb, var(--accent, #e6b450) 12%, var(--chip, #1f252e));
    color: var(--accent, #e6b450);
  }

  .switch {
    position: relative;
    flex: none;
    display: inline-flex;
    align-items: center;
    margin-top: 4px;
    cursor: pointer;
  }

  .switch input {
    appearance: none;
    position: relative;
    width: 50px;
    height: 28px;
    margin: 0;
    border: 1px solid var(--border, #262c35);
    border-radius: 999px;
    background: var(--chip, #1f252e);
    cursor: pointer;
  }

  .switch input::after {
    content: "";
    position: absolute;
    top: 3px;
    left: 3px;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    background: var(--text-muted, #8d97a5);
    transition:
      transform 140ms ease,
      background 140ms ease;
  }

  .switch input:checked {
    border-color: var(--accent, #e6b450);
    background: var(--accent, #e6b450);
  }

  .switch input:checked::after {
    background: var(--accent-contrast, #14110a);
    transform: translateX(22px);
  }

  .switch input:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .status {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 18px;
    margin-top: 22px;
    color: var(--text-muted, #8d97a5);
    font-size: 13px;
  }

  .hint {
    margin-top: 12px;
    font-size: 13px;
  }

  .picker {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(176px, 1fr));
    gap: 14px;
    margin-top: 16px;
    padding: 2px;
  }

  .pick {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    padding: 6px;
    border: 1px solid var(--border, #262c35);
    border-radius: var(--radius, 10px);
    background: var(--surface-2, #1c2027);
    color: var(--text, #e8ebef);
    font: inherit;
    font-size: 13px;
    text-align: left;
    cursor: pointer;
  }

  .pick[aria-pressed="true"] {
    border-color: var(--accent, #e6b450);
    outline: 2px solid var(--accent, #e6b450);
    outline-offset: -2px;
  }

  .pick-thumb {
    display: block;
    aspect-ratio: 16 / 10;
    overflow: hidden;
    border-radius: calc(var(--radius, 10px) - 3px);
    background: var(--bg, #0e1013);
  }

  .pick-title {
    overflow: hidden;
    padding: 0 3px 3px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .check {
    position: absolute;
    top: 12px;
    right: 12px;
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: 50%;
    background: var(--accent, #e6b450);
    color: var(--accent-contrast, #14110a);
    font-size: 13px;
    font-weight: 700;
    line-height: 1;
  }

  button:focus-visible,
  input:focus-visible {
    outline: 2px solid var(--accent, #e6b450);
    outline-offset: 2px;
  }

  @media (prefers-reduced-motion: reduce) {
    .switch input::after {
      transition: none;
    }
  }
</style>
