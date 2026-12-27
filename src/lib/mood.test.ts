import { describe, expect, it } from "vitest";
import { fileUrl } from "./api";
import { heroModel, MOODS, moodQuery } from "./mood";
import type { DesktopState, Wallpaper } from "./types";

// convertFileSrc normally comes from the webview; stub it for node tests.
(globalThis as { window?: unknown }).window = {
  __TAURI_INTERNALS__: {
    convertFileSrc: (path: string) => `asset://localhost${path.replace(/\\/g, "/")}`,
  },
};

function wallpaper(patch: Partial<Wallpaper> = {}): Wallpaper {
  return {
    id: "w",
    kind: "image",
    title: "Test wallpaper",
    path: "C:\\lib\\Images\\w.jpg",
    thumbPath: null,
    fileName: "w.jpg",
    format: "jpg",
    fileSize: 1000,
    width: 1920,
    height: 1080,
    durationMs: null,
    favorite: false,
    origin: "local",
    accentColor: null,
    sourceId: null,
    sourceUrl: null,
    author: null,
    license: null,
    licenseUrl: null,
    creditText: null,
    addedAt: 1,
    ...patch,
  };
}

function desktop(
  mode: DesktopState["mode"],
  liveId: string | null = null,
  staticId: string | null = null,
): DesktopState {
  return {
    mode,
    staticWallpaperId: staticId,
    live: {
      phase: liveId ? "playing" : "idle",
      wallpaperId: liveId,
      title: liveId ? "Live" : null,
      message: null,
    },
  };
}

describe("MOODS", () => {
  it("has sixteen chips with unique ids", () => {
    expect(MOODS).toHaveLength(16);
    expect(new Set(MOODS.map((m) => m.id)).size).toBe(MOODS.length);
  });

  it("has a non-empty search query for every mood", () => {
    for (const mood of MOODS) {
      expect(mood.query.trim().length).toBeGreaterThan(0);
    }
  });

  it("covers the expected moods", () => {
    expect(MOODS.map((m) => m.id)).toEqual([
      "cozy-cabin",
      "misty-mountains",
      "deep-space",
      "quiet-coast",
      "city-after-dark",
      "botanical-calm",
      "anime-style",
      "cyberpunk-neon",
      "fantasy-realms",
      "pixel-art",
      "rainy-window",
      "retro-synthwave",
      "cherry-blossom",
      "golden-desert",
      "lush-waterfall",
      "abstract-shapes",
    ]);
  });
});

describe("moodQuery", () => {
  it("builds a page-one relevance query", () => {
    const mood = MOODS[0];
    expect(moodQuery(mood)).toEqual({
      text: mood.query,
      page: 1,
      minWidth: mood.minWidth,
      aspect: mood.aspect,
      sort: "relevance",
    });
  });

  it("maps the ultrawide coast mood", () => {
    const coast = MOODS.find((m) => m.id === "quiet-coast")!;
    expect(moodQuery(coast)).toMatchObject({
      text: "ocean coast",
      aspect: "21x9",
      minWidth: 2560,
      page: 1,
    });
  });
});

describe("heroModel", () => {
  it("live_active_video_uses_original_file_and_poster", () => {
    const item = wallpaper({
      id: "v1",
      kind: "live",
      format: "mp4",
      path: "C:\\lib\\Live\\v1.mp4",
      thumbPath: "C:\\cache\\thumbs\\v1.jpg",
    });
    const model = heroModel(desktop("live", "v1"), [item]);
    expect(model.kind).toBe("live");
    if (model.kind !== "live") return;
    expect(model.item).toBe(item);
    expect(model.videoSrc).toBe(fileUrl(item.path));
    expect(model.posterSrc).toBe(fileUrl(item.thumbPath!));

    const webm = { ...item, id: "v2", format: "webm", path: "C:\\lib\\Live\\v2.webm" };
    expect(heroModel(desktop("live", "v2"), [webm])).toMatchObject({
      kind: "live",
      videoSrc: fileUrl(webm.path),
      posterSrc: fileUrl(item.thumbPath!),
    });
  });

  it("live_active_gif_uses_animated_original_as_image", () => {
    const item = wallpaper({
      id: "g1",
      kind: "live",
      format: "gif",
      path: "C:\\lib\\Live\\g1.gif",
      thumbPath: "C:\\cache\\thumbs\\g1.jpg",
    });
    expect(heroModel(desktop("live", "g1"), [item])).toMatchObject({
      kind: "live",
      item,
      videoSrc: null,
      posterSrc: fileUrl(item.path),
    });
  });

  it("static_uses_thumbnail", () => {
    const item = wallpaper({ id: "s1", thumbPath: "C:\\cache\\thumbs\\s1.jpg" });
    const model = heroModel(desktop("static", null, "s1"), [item]);
    expect(model).toMatchObject({
      kind: "static",
      item,
      imageSrc: fileUrl(item.thumbPath!),
    });

    const noThumb = wallpaper({ id: "s2", thumbPath: null });
    expect(heroModel(desktop("static", null, "s2"), [noThumb])).toMatchObject({
      kind: "static",
      imageSrc: null,
    });
  });

  it("none_when_no_desktop_item_or_item_missing", () => {
    expect(heroModel(desktop("none"), [])).toEqual({ kind: "none" });
    expect(heroModel(desktop("live", "missing"), [wallpaper()])).toEqual({ kind: "none" });
    expect(heroModel(desktop("static", null, "missing"), [wallpaper()])).toEqual({
      kind: "none",
    });
    expect(heroModel(desktop("live"), [wallpaper({ id: "v", kind: "live" })])).toEqual({
      kind: "none",
    });
  });
});
