import { describe, expect, it } from "vitest";
import { formatNextRotation, rotationPool } from "./autoRotation";
import type { Wallpaper } from "./types";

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

const items: Wallpaper[] = [
  wp({ id: "a", favorite: true }),
  wp({ id: "b", kind: "live", favorite: true }),
  wp({ id: "c" }),
  wp({ id: "d", favorite: true }),
  wp({ id: "e", kind: "live" }),
];

describe("rotationPool", () => {
  it("returns favorite static images in order", () => {
    expect(rotationPool(items, "favorites", []).map((w) => w.id)).toEqual(["a", "d"]);
  });

  it("returns selected static image ids and ignores unknown ids", () => {
    expect(rotationPool(items, "selected", ["c", "missing", "b", "a"]).map((w) => w.id)).toEqual([
      "a",
      "c",
    ]);
  });

  it("returns empty for empty input", () => {
    expect(rotationPool([], "favorites", ["a"])).toEqual([]);
    expect(rotationPool([], "selected", ["a"])).toEqual([]);
  });
});

describe("formatNextRotation", () => {
  const now = 1_700_000_000_000;

  it("handles unscheduled and past timestamps", () => {
    expect(formatNextRotation(null, now)).toBe("Not scheduled");
    expect(formatNextRotation(now, now)).toBe("Any moment now");
    expect(formatNextRotation(now - 5000, now)).toBe("Any moment now");
  });

  it("formats sub-minute, minute, hour, and day ranges", () => {
    expect(formatNextRotation(now + 30_000, now)).toBe("In less than a minute");
    expect(formatNextRotation(now + (5 * 60 + 12) * 60_000, now)).toBe("In 5h 12m");
    expect(formatNextRotation(now + (2 * 1440 + 3 * 60) * 60_000, now)).toBe("In 2d 3h");
    expect(formatNextRotation(now + 45 * 60_000, now)).toBe("In 45m");
    expect(formatNextRotation(now + 60_000, now)).toBe("In 1m");
  });
});
