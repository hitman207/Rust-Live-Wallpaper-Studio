<script lang="ts">
  import type { WallpaperKind } from "../../types";

  let {
    src = null,
    kind = "image",
    accent = null,
    label = "",
    alt,
    fit = "cover",
  }: {
    src?: string | null;
    kind?: WallpaperKind;
    accent?: string | null;
    label?: string;
    alt: string;
    fit?: "cover" | "contain";
  } = $props();

  let failed = $state(false);
  $effect(() => {
    void src;
    failed = false;
  });
</script>

{#if src && !failed}
  <img {src} {alt} loading="lazy" decoding="async" style:object-fit={fit} onerror={() => (failed = true)} />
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
