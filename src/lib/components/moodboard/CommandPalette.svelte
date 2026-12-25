<script lang="ts">
  import { MOODS, type Mood } from "../../mood";
  import { isNsfwProvider } from "../../providers";
  import { store } from "../../store.svelte";

  let {
    open,
    onClose,
  }: {
    open: boolean;
    onClose: () => void;
  } = $props();

  let text = $state("");
  let active = $state(0);
  let input: HTMLInputElement | undefined = $state();

  type Row =
    | { kind: "provider"; providerId: string; label: string }
    | { kind: "mood"; mood: Mood; label: string };

  const query = $derived(text.trim().toLowerCase());
  const rows = $derived<Row[]>([
    ...(query
      ? [
          {
            kind: "provider",
            providerId: "all",
            label: `Search all sources for “${text.trim()}”`,
          } as Row,
          ...store.visibleProviders.map(
            (provider): Row => ({
              kind: "provider",
              providerId: provider.id,
              label: `Search ${provider.name}${isNsfwProvider(provider) ? " (18+)" : ""} for “${text.trim()}”`,
            }),
          ),
        ]
      : []),
    ...MOODS.filter((mood) => !query || mood.label.toLowerCase().includes(query)).map(
      (mood): Row => ({ kind: "mood", mood, label: mood.label }),
    ),
  ]);

  $effect(() => {
    void text;
    active = 0;
  });

  $effect(() => {
    if (open) input?.focus();
  });

  function onKeydown(event: KeyboardEvent) {
    if (event.key === "Escape") {
      event.preventDefault();
      onClose();
    } else if (event.key === "ArrowDown") {
      event.preventDefault();
      active = rows.length ? (active + 1) % rows.length : 0;
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      active = rows.length ? (active - 1 + rows.length) % rows.length : 0;
    } else if (event.key === "Enter") {
      event.preventDefault();
      const row = rows[active];
      if (row) void run(row);
    }
  }

  async function run(row: Row) {
    if (row.kind === "mood") {
      onClose();
      await store.runMood(row.mood);
      return;
    }
    if (
      row.providerId !== "all" &&
      !store.visibleProviders.some((p) => p.id === row.providerId)
    )
      return;

    store.resetDiscover(row.providerId);
    store.discover.text = text.trim();
    store.discover.sort = "relevance";
    store.discover.minWidth = null;
    store.discover.aspect = "any";
    store.route = { view: "discover" };
    onClose();
    await store.search(true);
  }
</script>

{#if open}
  <div class="overlay" role="presentation">
    <button class="scrim" aria-label="Close search" onclick={onClose}></button>
    <div class="card" role="dialog" aria-modal="true" aria-label="Search wallpapers">
      <div class="search-row">
        <span class="magnifier" aria-hidden="true">⌕</span>
        <input
          bind:this={input}
          bind:value={text}
          onkeydown={onKeydown}
          placeholder="Search all sources or browse a mood…"
          aria-label="Search wallpapers"
        />
        <kbd>ESC</kbd>
      </div>

      <div class="results">
        {#if rows.length === 0}
          <p class="empty muted">No matching moods — press Enter to search.</p>
        {:else}
          {#each rows as row, index}
            <button
              class={["row", index === active && "active"]}
              onmouseenter={() => (active = index)}
              onclick={() => void run(row)}
            >
              <span class="row-icon" aria-hidden="true">{row.kind === "provider" ? "⌕" : "●"}</span>
              <span class="row-label">{row.label}</span>
              {#if index === active}<span class="enter" aria-hidden="true">↵</span>{/if}
            </button>
          {/each}
        {/if}
      </div>
    </div>
  </div>
{/if}

<style>
  .overlay {
    position: fixed;
    inset: 0;
    z-index: 100;
    display: flex;
    justify-content: center;
    align-items: flex-start;
    background: var(--scrim, rgb(42 37 32 / 0.28));
    backdrop-filter: blur(6px);
  }

  .scrim {
    position: absolute;
    inset: 0;
    border: 0;
    background: none;
    cursor: default;
  }

  .card {
    position: relative;
    width: calc(100% - 32px);
    max-width: 620px;
    margin-top: 18vh;
    padding: 10px;
    border: 1px solid var(--border, #e0d6c6);
    border-radius: var(--radius-lg, 22px);
    background: var(--surface, #fbf8f2);
    box-shadow: var(--shadow, 0 18px 44px rgb(74 52 30 / 0.14));
  }

  .search-row {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 10px 14px;
    border-bottom: 1px solid var(--border, #e0d6c6);
  }

  .magnifier {
    color: var(--accent, #b4552d);
    font-size: 22px;
  }

  input {
    flex: 1;
    min-width: 0;
    border: 0;
    outline: 0;
    background: none;
    color: var(--text, #2a2520);
    font: 400 18px var(--font-display, Georgia, serif);
  }

  input::placeholder {
    color: var(--text-muted, #7b6f62);
  }

  kbd {
    padding: 2px 6px;
    border: 1px solid var(--border, #e0d6c6);
    border-radius: 5px;
    color: var(--text-muted, #7b6f62);
    font: 10px var(--font-mono, Consolas, monospace);
  }

  .results {
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-height: 50vh;
    overflow-y: auto;
    padding-top: 8px;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 10px 12px;
    border: 0;
    border-radius: var(--radius, 14px);
    background: none;
    color: var(--text, #2a2520);
    font: inherit;
    font-size: 14px;
    text-align: left;
    cursor: pointer;
  }

  .row.active {
    background: var(--chip, #ece3d5);
  }

  .row-icon {
    width: 16px;
    color: var(--accent, #b4552d);
    text-align: center;
  }

  .row-label {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .enter {
    color: var(--text-muted, #7b6f62);
  }

  .empty {
    padding: 12px;
    font-size: 13px;
  }

  .muted {
    color: var(--text-muted, #7b6f62);
  }
</style>
