<script lang="ts">
  import { store } from "../../store.svelte";
  import type { AspectFilter, SortOrder } from "../../types";

  let { compact = false }: { compact?: boolean } = $props();

  const provider = $derived(store.providers.find((p) => p.id === store.discover.providerId));
  const supports = (filter: string) => {
    if (store.discover.providerId === "all") {
      const visible = store.visibleProviders;
      return visible.length === 0 || visible.every((p) => p.filters.includes(filter));
    }
    return provider?.filters.includes(filter) ?? true;
  };

  const widths = [
    { value: null, label: "Any" },
    { value: 1920, label: "1920+" },
    { value: 2560, label: "2560+" },
    { value: 3840, label: "3840+" },
  ];

  function setWidth(value: number | null) {
    store.discover.minWidth = value;
    void store.search(true);
  }

  function setAspect(value: AspectFilter) {
    store.discover.aspect = value;
    void store.search(true);
  }

  function setSort(value: SortOrder) {
    store.discover.sort = value;
    void store.search(true);
  }
</script>

<div class={compact ? "filters compact" : "filters"}>
  <div class="group">
    <span class="label">MIN WIDTH</span>
    <div class="row">
      {#each widths as width}
        <button
          class="chip"
          aria-pressed={store.discover.minWidth === width.value}
          onclick={() => setWidth(width.value)}>{width.label}</button
        >
      {/each}
    </div>
  </div>

  {#if supports("aspect")}
    <div class="group">
      <span class="label">ASPECT</span>
      <div class="row">
        {#each ["any", "16x9", "16x10", "21x9"] as aspect}
          <button
            class="chip"
            aria-pressed={store.discover.aspect === aspect}
            onclick={() => setAspect(aspect as AspectFilter)}>{aspect}</button
          >
        {/each}
      </div>
    </div>
  {/if}

  {#if supports("sort")}
    <div class="group">
      <span class="label">SORT</span>
      <div class="row">
        {#each ["relevance", "latest", "popular"] as sort}
          <button
            class="chip"
            aria-pressed={store.discover.sort === sort}
            onclick={() => setSort(sort as SortOrder)}>{sort}</button
          >
        {/each}
      </div>
    </div>
  {/if}
</div>

<style>
  .filters {
    display: flex;
    flex-wrap: wrap;
    gap: 12px 20px;
  }
  .compact {
    gap: 6px 12px;
  }
  .group {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .label {
    font: 600 10px/1 var(--font-mono, monospace);
    letter-spacing: 0.12em;
    color: var(--text-muted, #8d97a5);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .chip {
    border: 1px solid var(--border, #262c35);
    background: var(--chip, #1f252e);
    color: var(--text-muted, #8d97a5);
    border-radius: 999px;
    padding: 3px 9px;
    font-size: 11px;
    cursor: pointer;
  }
  .chip[aria-pressed="true"] {
    color: var(--accent-contrast, #14110a);
    background: var(--accent, #e6b450);
    border-color: var(--accent, #e6b450);
  }
</style>
