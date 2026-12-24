import { describe, expect, it } from "vitest";
import { countsOf, filterItems, resolveDownloadEvent, sortByAddedDesc } from "./library";
import type { DownloadEvent, Origin, Wallpaper, WallpaperKind } from "./types";

function wp(over: Partial<Wallpaper> = {}): Wallpaper {
  return {
    id: "id",
    kind: "image",
    title: "Wallpaper",
    path: "C:/lib/a.png",
    thumbPath: "C:/lib/thumb/a.png",
    fileName: "a.png",
    format: "png",
    fileSize: 100,
    width: 1920,
    height: 1080,
    durationMs: 0,
    favorite: false,
    origin: "local",
    accentColor: "#ffffff",
    sourceId: null,
    sourceUrl: null,
    author: null,
    license: null,
    licenseUrl: null,
    creditText: null,
    addedAt: 1_704_067_200,
    ...over,
  };
}

function ev(over: Partial<DownloadEvent> = {}): DownloadEvent {
  return {
    taskId: "task",
    provider: "wallhaven",
    remoteId: "42",
    title: "Remote",
    received: 0,
    total: 100,
    state: "queued",
    error: null,
    wallpaperId: null,
    ...over,
  };
}

const items: Wallpaper[] = [
  wp({ id: "a", title: "Cozy Cabin", origin: "local" }),
  wp({ id: "b", title: "Misty Mountains", origin: "wallhaven", favorite: true }),
  wp({ id: "c", title: "Deep Space", origin: "wikimedia", kind: "live" }),
  wp({ id: "d", title: "cozy coast", origin: "local", kind: "live", favorite: true }),
];

describe("filterItems", () => {
  it("returns every item for the all filter", () => {
    expect(filterItems(items, "all", "")).toHaveLength(4);
  });

  it("filters by origin", () => {
    expect(filterItems(items, "local", "").map((w) => w.id)).toEqual(["a", "d"]);
    expect(filterItems(items, "downloaded", "").map((w) => w.id)).toEqual(["b", "c"]);
  });

  it("filters favorites and live wallpapers", () => {
    expect(filterItems(items, "favorites", "").map((w) => w.id)).toEqual(["b", "d"]);
    expect(filterItems(items, "live", "").map((w) => w.id)).toEqual(["c", "d"]);
  });

  it("matches the title case-insensitively", () => {
    expect(filterItems(items, "all", "COZY").map((w) => w.id)).toEqual(["a", "d"]);
    expect(filterItems(items, "local", "mountains")).toEqual([]);
  });
});

describe("countsOf", () => {
  it("mirrors every count from the library", () => {
    expect(countsOf(items)).toEqual({
      all: 4,
      local: 2,
      downloaded: 2,
      favorites: 2,
      live: 2,
    });
  });

  it("returns zeroes for an empty library", () => {
    expect(countsOf([])).toEqual({ all: 0, local: 0, downloaded: 0, favorites: 0, live: 0 });
  });
});

describe("sortByAddedDesc", () => {
  it("sorts newest first without mutating the input", () => {
    const input = [
      wp({ id: "old", addedAt: 1_640_995_200 }),
      wp({ id: "new", addedAt: 1_735_689_600 }),
      wp({ id: "mid", addedAt: 1_673_308_800 }),
    ];
    const sorted = sortByAddedDesc(input);
    expect(sorted.map((w) => w.id)).toEqual(["new", "mid", "old"]);
    expect(input.map((w) => w.id)).toEqual(["old", "new", "mid"]);
  });
});

describe("resolveDownloadEvent", () => {
  it("inserts a new event keyed by provider and remote id", () => {
    const next = resolveDownloadEvent({}, ev());
    expect(next).toEqual({ "wallhaven:42": ev() });
  });

  it("upserts immutably by remote key", () => {
    const first = ev({ state: "queued" });
    const map = resolveDownloadEvent({}, first);
    const update = ev({
      state: "downloading",
      received: 50,
      wallpaperId: "w1",
    });
    const next = resolveDownloadEvent(map, update);
    expect(next["wallhaven:42"]).toMatchObject({
      state: "downloading",
      received: 50,
      wallpaperId: "w1",
    });
    expect(map["wallhaven:42"].state).toBe("queued");
    expect(next).not.toBe(map);
  });

  it("keeps events from different providers separate", () => {
    const map = resolveDownloadEvent({}, ev({ provider: "wallhaven", remoteId: "7" }));
    const next = resolveDownloadEvent(
      map,
      ev({ provider: "wikimedia", remoteId: "7", title: "Other" }),
    );
    expect(Object.keys(next)).toEqual(["wallhaven:7", "wikimedia:7"]);
  });
});

// Keep the union imports exercised so future DTO drift is caught by the type checker.
const _origins: Origin[] = [
  "local",
  "wallhaven",
  "wikimedia",
  "danbooru",
  "e621",
  "yandere",
  "gelbooru",
  "rule34",
];
const _kinds: WallpaperKind[] = ["image", "live"];
void _origins;
void _kinds;
