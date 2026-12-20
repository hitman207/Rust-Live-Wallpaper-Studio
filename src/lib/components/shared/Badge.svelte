<script lang="ts">
  import type { Snippet } from "svelte";

  let {
    children,
    tone = "neutral",
  }: {
    children: Snippet;
    tone?: "neutral" | "accent" | "live" | "muted";
  } = $props();
</script>

<span class="badge {tone}">{@render children()}</span>

<style>
  .badge {
    display: inline-flex;
    align-items: center;
    border-radius: var(--radius, 8px);
    padding: 2px 7px;
    font: 600 10px/1.5 var(--font-mono, monospace);
    letter-spacing: 0.08em;
    text-transform: uppercase;
    border: 1px solid var(--border, #262c35);
    background: var(--chip, #1f252e);
    color: var(--text-muted, #8d97a5);
  }

  .accent {
    color: var(--accent, #e6b450);
    border-color: var(--accent, #e6b450);
  }

  .live {
    color: var(--success, #62c08a);
    border-color: var(--success, #62c08a);
  }

  .muted {
    opacity: 0.7;
  }
</style>
