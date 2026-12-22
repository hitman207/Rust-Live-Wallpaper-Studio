import { describe, expect, it } from "vitest";
import { previewPaths } from "./preview";

describe("previewPaths", () => {
  it("uses the generated thumbnail when present", () => {
    expect(
      previewPaths({ path: "/wallpapers/clip.mp4", thumbPath: "/thumbs/clip.jpg", kind: "live" }),
    ).toEqual({ imagePath: "/thumbs/clip.jpg", videoPath: null });
  });

  it("uses the video itself for a live wallpaper without a thumbnail", () => {
    expect(
      previewPaths({ path: "/wallpapers/clip.mp4", thumbPath: null, kind: "live" }),
    ).toEqual({ imagePath: null, videoPath: "/wallpapers/clip.mp4" });
  });

  it("returns nothing when an image has no thumbnail", () => {
    expect(
      previewPaths({ path: "/wallpapers/photo.jpg", thumbPath: null, kind: "image" }),
    ).toEqual({ imagePath: null, videoPath: null });
  });
});
