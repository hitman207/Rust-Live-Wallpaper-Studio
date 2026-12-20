<script lang="ts">
  import { store } from "../../store.svelte";

  function onKey(event: KeyboardEvent) {
    if (event.key === "Escape") store.confirm = null;
  }
</script>

<svelte:window onkeydown={onKey} />

{#if store.confirm}
  <div
    class="backdrop"
    role="presentation"
    onclick={(event) => event.target === event.currentTarget && (store.confirm = null)}
    onkeydown={(event) => event.key === "Escape" && (store.confirm = null)}
  >
    <div class="dialog" role="alertdialog" aria-modal="true" tabindex="-1">
      <h2>Remove “{store.confirm.title}”?</h2>
      <p>This deletes the app's copy from your library. Your original file is not affected.</p>
      <div class="actions">
        <button class="btn" onclick={() => (store.confirm = null)}>Cancel</button>
        <button class="btn danger" onclick={() => void store.confirmRemove()}>Remove</button>
      </div>
    </div>
  </div>
{/if}

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: rgb(0 0 0 / 0.55);
    display: grid;
    place-items: center;
    z-index: 200;
  }
  .dialog {
    width: min(420px, 90vw);
    padding: 20px;
    border-radius: var(--radius-lg, 12px);
    background: var(--surface, #15181d);
    border: 1px solid var(--border, #262c35);
    box-shadow: var(--shadow, 0 12px 32px rgb(0 0 0 / 0.45));
  }
  h2 {
    margin: 0 0 8px;
    font: 500 18px var(--font-display, sans-serif);
  }
  p {
    margin: 0 0 18px;
    font-size: 13px;
    color: var(--text-muted, #8d97a5);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
  .btn {
    padding: 7px 14px;
    border-radius: var(--radius, 8px);
    border: 1px solid var(--border, #262c35);
    background: var(--surface-2, #1c2027);
    color: var(--text, #e8ebef);
    cursor: pointer;
  }
  .danger {
    border-color: var(--danger, #e5665c);
    color: var(--danger, #e5665c);
  }
</style>
