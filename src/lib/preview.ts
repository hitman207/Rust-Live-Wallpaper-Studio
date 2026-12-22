import type { Wallpaper } from "./types";

export function previewPaths(
  item: Pick<Wallpaper, "path" | "thumbPath" | "kind">,
): { imagePath: string | null; videoPath: string | null } {
  if (item.thumbPath) return { imagePath: item.thumbPath, videoPath: null };
  if (item.kind === "live") return { imagePath: null, videoPath: item.path };
  return { imagePath: null, videoPath: null };
}
