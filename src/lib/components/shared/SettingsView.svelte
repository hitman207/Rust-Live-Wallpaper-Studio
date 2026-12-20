<script lang="ts">
  import { store } from "../../store.svelte";
  import type { Appearance } from "../../types";

  let { variant = "embedded" }: { variant?: "embedded" } = $props();
</script>

<div class={variant === "embedded" ? "settings embedded" : "settings"}>
  <section>
    <h2>Appearance</h2>
    <p class="muted">Switch instantly without interrupting live playback.</p>
    <div class="cards">
      {#each [{ id: "darkroom", title: "Darkroom", subtitle: "Dark, focused workspace" }, { id: "moodboard", title: "Moodboard", subtitle: "Warm, editorial canvas" }] as option}
        <button
          class="preview"
          data-appearance={option.id}
          aria-pressed={store.settings.appearance === option.id}
          onclick={() => void store.updateSettings({ appearance: option.id as Appearance })}
        >
          <span class="swatch"></span>
          <strong>{option.title}</strong>
          <span class="muted">{option.subtitle}</span>
        </button>
      {/each}
    </div>
  </section>

  <section>
    <h2>Live wallpapers</h2>
    <label class="switch">
      <input
        type="checkbox"
        checked={store.settings.pauseOnFullscreen}
        onchange={(e) => void store.updateSettings({ pauseOnFullscreen: e.currentTarget.checked })}
      />
      <span>Pause while a full-screen app is open</span>
    </label>
    <label class="switch">
      <input
        type="checkbox"
        checked={store.settings.pauseOnBattery}
        onchange={(e) => void store.updateSettings({ pauseOnBattery: e.currentTarget.checked })}
      />
      <span>Pause on battery</span>
    </label>
    <p class="muted">Changes apply to the running live wallpaper immediately.</p>
  </section>

  <section>
    <h2>Library</h2>
    <div class="path">{store.appInfo?.libraryRoot ?? "—"}</div>
    <button class="btn" onclick={() => void store.openLibraryFolder()}>Open folder</button>
    <div class="path muted">Database: {store.appInfo?.dbPath ?? "—"}</div>
    <p class="muted">Files you import are copied into this folder. Originals are never changed.</p>
  </section>

  <section>
    <h2>About</h2>
    <p>Version {store.appInfo?.version ?? "0.1.0"}</p>
    <p class="muted">
      Wallpapers from Wallhaven and Wikimedia Commons keep their source and license information.
    </p>
  </section>
</div>

<style>
  .settings {
    display: flex;
    flex-direction: column;
    gap: 20px;
    padding: 20px 24px;
    max-width: 760px;
  }
  section {
    border-bottom: 1px solid var(--border, #262c35);
    padding-bottom: 18px;
  }
  h2 {
    margin: 0 0 8px;
    font: 500 16px var(--font-display, sans-serif);
  }
  .muted {
    color: var(--text-muted, #8d97a5);
    font-size: 12px;
  }
  .cards {
    display: flex;
    gap: 12px;
    margin-top: 12px;
  }
  .preview {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 200px;
    padding: 12px;
    text-align: left;
    border-radius: var(--radius, 8px);
    border: 1px solid var(--border, #262c35);
    background: var(--surface-2, #1c2027);
    color: var(--text, #e8ebef);
    cursor: pointer;
  }
  .preview[aria-pressed="true"] {
    border-color: var(--accent, #e6b450);
  }
  .swatch {
    height: 44px;
    border-radius: 6px;
    background: linear-gradient(135deg, #0e1013, #2b313b);
  }
  .preview[data-appearance="moodboard"] .swatch {
    background: linear-gradient(135deg, #f4efe6, #d9c9b2);
  }
  .switch {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 0;
    font-size: 13px;
  }
  .path {
    font: 12px var(--font-mono, monospace);
    margin: 6px 0;
  }
  .btn {
    padding: 6px 12px;
    border-radius: var(--radius, 8px);
    border: 1px solid var(--border, #262c35);
    background: var(--surface-2, #1c2027);
    color: var(--text, #e8ebef);
    cursor: pointer;
  }
</style>
