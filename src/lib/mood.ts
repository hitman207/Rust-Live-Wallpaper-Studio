import { fileUrl } from "./api";
import type { AspectFilter, DesktopState, SearchQuery, Wallpaper } from "./types";

export interface Mood {
  id: string;
  label: string;
  query: string;
  aspect?: AspectFilter;
  minWidth?: number;
}

export const MOODS: Mood[] = [
  { id: "cozy-cabin", label: "Cozy cabin", query: "cabin interior", aspect: "16x9", minWidth: 2560 },
  {
    id: "misty-mountains",
    label: "Misty mountains",
    query: "misty mountains",
    aspect: "16x9",
    minWidth: 2560,
  },
  { id: "deep-space", label: "Deep space", query: "galaxy nebula", aspect: "16x9", minWidth: 2560 },
  { id: "quiet-coast", label: "Quiet coast", query: "ocean coast", aspect: "21x9", minWidth: 2560 },
  {
    id: "city-after-dark",
    label: "City after dark",
    query: "city night",
    aspect: "16x9",
    minWidth: 3840,
  },
  {
    id: "botanical-calm",
    label: "Botanical calm",
    query: "botanical leaves",
    aspect: "16x9",
    minWidth: 2560,
  },
  {
    id: "anime-style",
    label: "Anime style",
    query: "anime landscape",
    aspect: "16x9",
    minWidth: 2560,
  },
  {
    id: "cyberpunk-neon",
    label: "Cyberpunk neon",
    query: "cyberpunk neon",
    aspect: "16x9",
    minWidth: 2560,
  },
  {
    id: "fantasy-realms",
    label: "Fantasy realms",
    query: "fantasy landscape",
    aspect: "16x9",
    minWidth: 2560,
  },
  {
    id: "pixel-art",
    label: "Pixel art",
    query: "pixel art",
    aspect: "16x9",
    minWidth: 2560,
  },
  {
    id: "rainy-window",
    label: "Rainy window",
    query: "rain window",
    aspect: "16x9",
    minWidth: 2560,
  },
  {
    id: "retro-synthwave",
    label: "Retro synthwave",
    query: "synthwave",
    aspect: "16x9",
    minWidth: 2560,
  },
  {
    id: "cherry-blossom",
    label: "Cherry blossom",
    query: "cherry blossom",
    aspect: "16x9",
    minWidth: 2560,
  },
  {
    id: "golden-desert",
    label: "Golden desert",
    query: "desert",
    aspect: "16x9",
    minWidth: 2560,
  },
  {
    id: "lush-waterfall",
    label: "Lush waterfall",
    query: "waterfall",
    aspect: "16x9",
    minWidth: 2560,
  },
  {
    id: "abstract-shapes",
    label: "Abstract shapes",
    query: "abstract",
    aspect: "16x9",
    minWidth: 2560,
  },
];

export function moodQuery(mood: Mood): SearchQuery {
  return {
    text: mood.query,
    page: 1,
    minWidth: mood.minWidth ?? null,
    aspect: mood.aspect ?? "any",
    sort: "relevance",
  };
}

export type HeroModel =
  | { kind: "none" }
  | { kind: "live"; item: Wallpaper; videoSrc: string | null; posterSrc: string | null }
  | { kind: "static"; item: Wallpaper; imageSrc: string | null };

const thumbUrl = (item: Wallpaper): string | null =>
  item.thumbPath ? fileUrl(item.thumbPath) : null;

/** Pure view model for the Moodboard hero: what the desktop is actually showing. */
export function heroModel(desktop: DesktopState, items: Wallpaper[]): HeroModel {
  const liveId = desktop.live.wallpaperId;
  if (desktop.mode === "live" && liveId) {
    const item = items.find((candidate) => candidate.id === liveId);
    if (item) {
      const isVideo = item.format === "mp4" || item.format === "webm";
      return {
        kind: "live",
        item,
        videoSrc: isVideo ? fileUrl(item.path) : null,
        // Videos show a still poster; GIFs animate through the image itself.
        posterSrc: isVideo ? thumbUrl(item) : fileUrl(item.path),
      };
    }
  }

  if (desktop.mode === "static" && desktop.staticWallpaperId) {
    const item = items.find((candidate) => candidate.id === desktop.staticWallpaperId);
    if (item) return { kind: "static", item, imageSrc: thumbUrl(item) };
  }

  return { kind: "none" };
}
