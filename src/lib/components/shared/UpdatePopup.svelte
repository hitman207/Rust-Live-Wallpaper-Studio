<script lang="ts">
  import { store } from "../../store.svelte";

  function download() {
    const url = store.updatePrompt?.url;
    store.dismissUpdatePrompt();
    if (url) void store.openExternal(url);
  }

  function onKey(event: KeyboardEvent) {
    if (event.key === "Escape" && store.updatePrompt) store.dismissUpdatePrompt();
  }
</script>

<svelte:window onkeydown={onKey} />

{#if store.updatePrompt}
  {@const update = store.updatePrompt}
  <div class="update-popup" role="dialog" aria-modal="false" aria-label="Update available">
    <div class="update-copy">
      <span class="eyebrow">Update available</span>
      <strong>Version {update.latestVersion} is ready</strong>
      <span class="muted">You're on v{update.currentVersion}.</span>
    </div>
    <div class="update-actions">
      <button class="btn primary" type="button" onclick={download}>Download update</button>
      <button
        class="dismiss"
        type="button"
        aria-label="Dismiss update notification"
        onclick={() => store.dismissUpdatePrompt()}
      >
        ×
      </button>
    </div>
  </div>
{/if}

<style>
  .update-popup {
    position: fixed;
    right: 20px;
    bottom: 52px;
    z-index: 150;
    display: flex;
    flex-direction: column;
    gap: 12px;
    width: min(320px, calc(100vw - 32px));
    padding: 14px;
    border-radius: var(--radius-lg, 12px);
    border: 1px solid color-mix(in srgb, var(--accent, #e6b450) 55%, var(--border, #262c35));
    background: var(--surface-2, #1c2027);
    background: linear-gradient(
      135deg,
      color-mix(in srgb, var(--accent, #e6b450) 10%, var(--surface-2, #1c2027)),
      var(--surface-2, #1c2027)
    );
    color: var(--text, #e8ebef);
    box-shadow: var(--shadow, 0 12px 32px rgb(0 0 0 / 0.45));
    animation: rise 0.22s ease-out;
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
    to {
      opacity: 1;
      transform: translateY(0);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .update-popup {
      animation: none;
    }
  }
  .update-copy {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .eyebrow {
    font: 600 10px/1 var(--font-mono, monospace);
    letter-spacing: 0.12em;
    text-transform: uppercase;
    color: var(--accent, #e6b450);
  }
  .update-copy strong {
    font: 600 15px/1.3 var(--font-display, sans-serif);
  }
  .muted {
    color: var(--text-muted, #8d97a5);
    font-size: 12px;
  }
  .update-actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .btn {
    padding: 6px 12px;
    border-radius: var(--radius, 8px);
    border: 1px solid var(--border, #262c35);
    background: var(--surface-2, #1c2027);
    color: var(--text, #e8ebef);
    font-size: 12px;
    cursor: pointer;
  }
  .btn.primary {
    flex: 1;
    border-color: var(--accent, #e6b450);
    background: var(--accent, #e6b450);
    color: var(--accent-contrast, #14110a);
    font-weight: 600;
  }
  .btn.primary:hover {
    filter: brightness(1.06);
  }
  .dismiss {
    width: 26px;
    height: 26px;
    display: grid;
    place-items: center;
    border-radius: 999px;
    border: 1px solid transparent;
    background: transparent;
    color: var(--text-muted, #8d97a5);
    font-size: 18px;
    line-height: 1;
    cursor: pointer;
  }
  .dismiss:hover {
    background: var(--surface, #15181d);
    color: var(--text, #e8ebef);
  }
  .btn:focus-visible,
  .dismiss:focus-visible {
    outline: 2px solid var(--accent, #e6b450);
    outline-offset: 2px;
  }
</style>
