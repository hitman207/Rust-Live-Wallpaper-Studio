<script lang="ts">
  import { store } from "../../store.svelte";
</script>

<div class="toasts" role="status" aria-live="polite">
  {#each store.toasts as toast (toast.id)}
    <div class="toast {toast.kind}" role={toast.kind === "error" ? "alert" : "status"}>
      <span>{toast.message}</span>
      <button
        class="icon-btn"
        aria-label="Dismiss notification"
        onclick={() => (store.toasts = store.toasts.filter((t) => t.id !== toast.id))}>×</button
      >
    </div>
  {/each}
</div>

<style>
  .toasts {
    position: fixed;
    bottom: 52px;
    left: 50%;
    transform: translateX(-50%);
    display: flex;
    flex-direction: column;
    gap: 8px;
    z-index: 100;
    max-width: min(540px, 90vw);
  }

  .toast {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 12px;
    border-radius: var(--radius, 8px);
    border: 1px solid var(--border, #262c35);
    background: var(--surface-2, #1c2027);
    color: var(--text, #e8ebef);
    box-shadow: var(--shadow, 0 12px 32px rgb(0 0 0 / 0.45));
    font-size: 12px;
  }

  .toast.error {
    border-color: var(--danger, #e5665c);
  }

  .toast.success {
    border-color: var(--success, #62c08a);
  }

  .icon-btn {
    margin-left: auto;
    background: none;
    border: 0;
    color: inherit;
    cursor: pointer;
    font-size: 16px;
  }
</style>
