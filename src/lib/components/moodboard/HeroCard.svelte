<script lang="ts">
  import { heroModel } from "../../mood";
  import { originLabel } from "../../providers";
  import { store } from "../../store.svelte";
  import Badge from "../shared/Badge.svelte";
  import Thumb from "../shared/Thumb.svelte";

  const model = $derived(heroModel(store.desktop, store.visibleItems));
  const phase = $derived(store.desktop.live.phase);
  const paused = $derived(phase.startsWith("paused"));

  let video: HTMLVideoElement | undefined = $state();
  let visible = $state(!document.hidden);

  $effect(() => {
    const onChange = () => (visible = !document.hidden);
    document.addEventListener("visibilitychange", onChange);
    return () => document.removeEventListener("visibilitychange", onChange);
  });

  $effect(() => {
    if (!video || model.kind !== "live" || !model.videoSrc) return;
    if (!visible || paused || phase !== "playing") video.pause();
    else void video.play().catch(() => {});
  });

  const heading = $derived(model.kind === "none" ? "A desktop worth looking at." : model.item.title);

  const bodyText = $derived.by(() => {
    if (model.kind === "live") {
      switch (phase) {
        case "playing":
          return "Live wallpaper playing behind your icons.";
        case "paused_fullscreen":
          return "Paused while you focus.";
        case "paused_battery":
          return "Paused on battery.";
        case "paused_user":
          return "Paused.";
        case "error":
          return store.desktop.live.message ?? "Live wallpaper stopped.";
        case "starting":
          return "Starting live wallpaper…";
        default:
          return "Live wallpaper.";
      }
    }
    if (model.kind === "static") {
      const item = model.item;
      const origin = originLabel(item.origin);
      return `${item.width ?? "—"}×${item.height ?? "—"} · ${origin}`;
    }
    return "Choose something from your library or explore the collections below.";
  });
</script>

<section class="hero" aria-label="Now on your desktop">
  <div class="copy">
    <span class="eyebrow">NOW ON YOUR DESKTOP</span>
    <h1>{heading}</h1>
    <p>{bodyText}</p>

    <div class="actions">
      {#if model.kind === "live"}
        <button class="pill primary" onclick={() => void store.pauseLive(!paused)}>
          {paused ? "Resume" : "Pause"}
        </button>
        <button class="pill ghost" onclick={() => void store.stopLive()}>Stop</button>
      {:else if model.kind === "static"}
        <button class="pill primary" onclick={() => (store.route = { view: "library" })}>
          Open library
        </button>
      {:else}
        <button class="pill primary" onclick={() => (store.route = { view: "discover" })}>
          Explore Discover
        </button>
        <button class="pill ghost" onclick={() => void store.importViaPicker()}>Import</button>
      {/if}
    </div>
  </div>

  <div class="preview">
    {#if model.kind === "live" && model.videoSrc}
      <!-- svelte-ignore a11y_media_has_caption -->
      <video
        bind:this={video}
        src={model.videoSrc}
        poster={model.posterSrc ?? undefined}
        muted
        loop
        autoplay
        playsinline
      ></video>
    {:else if model.kind === "live" && model.posterSrc}
      <img src={model.posterSrc} alt={model.item.title} />
    {:else if model.kind === "static"}
      <Thumb
        src={model.imageSrc}
        alt={model.item.title}
        accent={model.item.accentColor}
        label={model.item.format}
      />
    {:else}
      <div class="decor" aria-hidden="true">
        <span class="mark">W</span>
        <small>Wallpaper Studio</small>
      </div>
    {/if}

    {#if model.kind !== "none"}
      <div class="caption">
        <span class="title">{model.item.title}</span>
        <span class="badges">
          {#if model.kind === "live"}<Badge tone="live">Live</Badge>{/if}
          <Badge>{model.item.format}</Badge>
        </span>
      </div>
    {/if}
  </div>
</section>

<style>
  .hero {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.05fr);
    gap: 28px;
    align-items: center;
    width: 100%;
    max-width: 1360px;
    margin: 0 auto 34px;
    padding: 28px;
    border: 1px solid var(--border, #e0d6c6);
    border-radius: var(--radius-lg, 22px);
    background: var(--surface, #fbf8f2);
    box-shadow: var(--shadow, 0 18px 44px rgb(74 52 30 / 0.14));
  }

  .copy {
    min-width: 0;
  }

  .eyebrow {
    color: var(--accent, #b4552d);
    font: 600 11px/1 var(--font-mono, Consolas, monospace);
    letter-spacing: 0.16em;
  }

  h1 {
    margin: 14px 0 10px;
    color: var(--text, #2a2520);
    font: 400 40px/1.1 var(--font-display, Georgia, serif);
    overflow-wrap: anywhere;
  }

  p {
    margin: 0;
    max-width: 46ch;
    color: var(--text-muted, #7b6f62);
    font-size: 14px;
    line-height: 1.5;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    margin-top: 22px;
  }

  .pill {
    padding: 9px 20px;
    border-radius: 999px;
    font: inherit;
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
  }

  .primary {
    border: 1px solid var(--accent, #b4552d);
    background: var(--accent, #b4552d);
    color: var(--accent-contrast, #fff8f0);
  }

  .ghost {
    border: 1px solid var(--border, #e0d6c6);
    background: none;
    color: var(--text, #2a2520);
  }

  .preview {
    position: relative;
    min-width: 0;
    aspect-ratio: 16 / 10;
    border-radius: 16px;
    overflow: hidden;
    background: #1b1714;
  }

  .preview video,
  .preview img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .decor {
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 12px;
    background:
      radial-gradient(circle at 28% 24%, color-mix(in srgb, var(--accent, #b4552d) 42%, transparent), transparent 58%),
      linear-gradient(135deg, #3a2b22, #191512 70%);
    color: #f4efe6;
  }

  .mark {
    font: 400 76px/1 var(--font-display, Georgia, serif);
    opacity: 0.9;
  }

  .decor small {
    font: 11px var(--font-mono, Consolas, monospace);
    letter-spacing: 0.18em;
    text-transform: uppercase;
    opacity: 0.7;
  }

  .caption {
    position: absolute;
    inset: auto 0 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 26px 16px 12px;
    background: linear-gradient(transparent, rgb(27 23 20 / 0.86));
    color: #fff8f0;
  }

  .title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 13px;
  }

  .badges {
    display: flex;
    flex: none;
    gap: 6px;
  }

  @media (max-width: 900px) {
    .hero {
      grid-template-columns: minmax(0, 1fr);
      padding: 22px;
    }
    h1 {
      font-size: 32px;
    }
  }
</style>
