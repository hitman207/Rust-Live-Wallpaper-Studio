<script lang="ts">
  import { MOODS } from "../../mood";
  import { ALL_SOURCES_ID } from "../../providers";
  import { store } from "../../store.svelte";
  import type { Mood } from "../../mood";

  const swatches: Record<string, string> = {
    "cozy-cabin": "#b4552d",
    "misty-mountains": "#7d8a8b",
    "deep-space": "#4c4a83",
    "quiet-coast": "#50869b",
    "city-after-dark": "#8a5a80",
    "botanical-calm": "#6e8a5a",
    "anime-style": "#e07a9a",
    "cyberpunk-neon": "#2fb7b0",
    "fantasy-realms": "#8b6fc9",
    "pixel-art": "#d0a43c",
    "rainy-window": "#5f86a6",
    "retro-synthwave": "#b23a8a",
    "cherry-blossom": "#f2b8c6",
    "golden-desert": "#c98a4b",
    "lush-waterfall": "#4a90c2",
    "abstract-shapes": "#9aa35c",
  };

  const isActive = (mood: Mood) =>
    store.discover.providerId === ALL_SOURCES_ID && store.discover.text === mood.query;
</script>

<section class="moods" aria-label="Browse by mood">
  <h2>Browse by mood</h2>
  <div class="chips">
    {#each MOODS as mood (mood.id)}
      <button
        class="chip"
        aria-pressed={isActive(mood)}
        disabled={store.discover.loading}
        onclick={() => void store.runMood(mood)}
      >
        <span class="dot" style:background={swatches[mood.id] ?? "var(--accent, #b4552d)"}></span>
        {mood.label}
      </button>
    {/each}
  </div>
</section>

<style>
  .moods {
    width: 100%;
    max-width: 1360px;
    margin: 0 auto 34px;
  }

  h2 {
    margin: 0 0 12px;
    color: var(--text, #2a2520);
    font: 400 20px var(--font-display, Georgia, serif);
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .chip {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 8px 14px;
    border: 1px solid var(--border, #e0d6c6);
    border-radius: 999px;
    background: var(--chip, #ece3d5);
    color: var(--text, #2a2520);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }

  .chip[aria-pressed="true"] {
    border-color: var(--accent, #b4552d);
    color: var(--accent, #b4552d);
  }

  .chip:disabled {
    opacity: 0.55;
    cursor: default;
  }

  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
  }
</style>
