<script lang="ts">
  import type { WallpaperKind } from "../../types";

  let {
    src = null,
    videoSrc = null,
    kind = "image",
    accent = null,
    label = "",
    alt,
    fit = "cover",
  }: {
    src?: string | null;
    videoSrc?: string | null;
    kind?: WallpaperKind;
    accent?: string | null;
    label?: string;
    alt: string;
    fit?: "cover" | "contain";
  } = $props();

  let imageFailed = $state(false);
  let videoFailed = $state(false);
  $effect(() => {
    void src;
    void videoSrc;
    imageFailed = false;
    videoFailed = false;
  });

  function seekFirstFrame(event: Event & { currentTarget: HTMLVideoElement }) {
    const video = event.currentTarget;
    if (Number.isFinite(video.duration) && video.duration > 0) {
      video.currentTime = Math.min(0.1, video.duration / 2);
    }
  }
</script>

{#if src && !imageFailed}
  <img {src} {alt} loading="lazy" decoding="async" style:object-fit={fit} onerror={() => (imageFailed = true)} />
{:else if videoSrc && !videoFailed}
  <!-- svelte-ignore a11y_media_has_caption -->
  <video
    src={videoSrc}
    muted
    playsinline
    preload="metadata"
    style:object-fit={fit}
    onloadedmetadata={seekFirstFrame}
    onerror={() => (videoFailed = true)}
  ></video>
{:else}
  <div
    class="fallback"
    style:background={`linear-gradient(135deg, color-mix(in srgb, ${accent ?? "#5b6470"} 55%, #10131a), #10131a)`}
  >
    <span class="glyph">{kind === "live" ? "▶" : "▧"}</span>
    <span class="label">{label.toUpperCase()}</span>
  </div>
{/if}

<style>
  img,
  video,
  .fallback {
    width: 100%;
    height: 100%;
    display: block;
  }

  .fallback {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    color: #e8ebef;
  }

  .glyph {
    font-size: 30px;
    opacity: 0.85;
  }

  .label {
    font-family: var(--font-mono, monospace);
    font-size: 10px;
    letter-spacing: 0.14em;
    opacity: 0.7;
  }
</style>
