<script lang="ts">
  import { store } from "../../store.svelte";

  const live = $derived(store.desktop.live);

  const phaseText = $derived.by(() => {
    switch (live.phase) {
      case "idle":
        return "No live wallpaper";
      case "starting":
        return `Starting ${live.title ?? "live wallpaper"}…`;
      case "playing":
        return live.title ?? "Live wallpaper";
      case "paused_fullscreen":
        return "Paused — full-screen app";
      case "paused_battery":
        return "Paused — on battery";
      case "paused_user":
        return "Paused";
      case "error":
        return live.message ?? "Live wallpaper stopped";
    }
  });

  const dotTone = $derived.by(() => {
    if (live.phase === "error") return "danger";
    if (live.phase === "idle") return "muted";
    if (live.phase === "playing") return "success";
    return "accent";
  });

  const paused = $derived(live.phase.startsWith("paused"));
  const canPause = $derived(live.phase !== "idle" && live.phase !== "error" && live.phase !== "starting");

  const active = $derived(
    Object.values(store.downloads).filter(
      (d) => d.state === "queued" || d.state === "downloading",
    ),
  );

  const firstDownload = $derived(active[0]);
  const percent = $derived(
    firstDownload && firstDownload.total
      ? Math.min(100, Math.round((firstDownload.received / firstDownload.total) * 100))
      : null,
  );
</script>

<footer class="status">
  <div class="cluster live">
    <span class="dot {dotTone}"></span>
    <span class={{ "live-text": true, "text-danger": live.phase === "error" }}>{phaseText}</span>
    {#if live.phase !== "idle" && live.phase !== "error"}
      <button
        class="mini"
        disabled={!canPause}
        onclick={() => void store.pauseLive(!paused)}
      >
        {paused ? "Resume" : "Pause"}
      </button>
      <button class="mini" onclick={() => void store.stopLive()}>Stop</button>
    {/if}
  </div>

  <div class="cluster downloads">
    {#if firstDownload}
      <span class="download-title" title={firstDownload.title}>{firstDownload.title}</span>
      <span class={{ bar: true, indeterminate: percent === null }}>
        <span class="fill" style:width={percent === null ? "35%" : `${percent}%`}></span>
      </span>
      {#if percent !== null}<span class="percent">{percent}%</span>{/if}
      {#if active.length > 1}<span class="more">+{active.length - 1} more</span>{/if}
    {:else}
      <span class="muted">No active downloads</span>
    {/if}
  </div>

  <div class="cluster right">
    {store.counts.all} wallpapers · {store.counts.favorites} favorites
  </div>
</footer>

<style>
  .status {
    height: 100%;
    display: flex;
    align-items: center;
    gap: 24px;
    padding: 0 16px;
    background: var(--surface, #15181d);
    border-top: 1px solid var(--border, #262c35);
    font-size: 12px;
  }

  .cluster {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .right {
    margin-left: auto;
    color: var(--text-muted, #8d97a5);
    white-space: nowrap;
  }

  .dot {
    width: 7px;
    height: 7px;
    flex: none;
    border-radius: 50%;
  }

  .dot.muted { background: var(--text-muted, #8d97a5); }
  .dot.success { background: var(--success, #62c08a); }
  .dot.accent { background: var(--accent, #e6b450); }
  .dot.danger { background: var(--danger, #e5665c); }

  .live-text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 320px;
  }

  .text-danger {
    color: var(--danger, #e5665c);
  }

  .mini,
  .more,
  .percent,
  .muted {
    font-size: 11px;
    color: var(--text-muted, #8d97a5);
  }

  .mini {
    border: 1px solid var(--border, #262c35);
    border-radius: 5px;
    background: var(--surface-2, #1c2027);
    padding: 2px 8px;
    cursor: pointer;
  }

  .mini:hover:not(:disabled) {
    color: var(--accent, #e6b450);
    border-color: var(--accent, #e6b450);
  }

  .mini:disabled {
    opacity: 0.5;
    cursor: default;
  }

  .downloads {
    flex: 1;
    max-width: 360px;
  }

  .download-title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 140px;
  }

  .bar {
    position: relative;
    width: 80px;
    height: 5px;
    flex: none;
    border-radius: 999px;
    background: var(--surface-2, #1c2027);
    overflow: hidden;
  }

  .fill {
    display: block;
    height: 100%;
    border-radius: 999px;
    background: var(--accent, #e6b450);
  }

  .bar.indeterminate .fill {
    animation: slide 1.1s ease-in-out infinite;
  }

  @keyframes slide {
    0% { transform: translateX(-100%); }
    100% { transform: translateX(300%); }
  }

  @media (prefers-reduced-motion: reduce) {
    .bar.indeterminate .fill { animation: none; }
  }
</style>
