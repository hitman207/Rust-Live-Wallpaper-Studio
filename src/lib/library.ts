import { remoteKey } from "./api";
import type { DownloadEvent, LibraryCounts, LibraryFilter, Wallpaper } from "./types";

export function filterItems(items: Wallpaper[], filter: LibraryFilter, search: string): Wallpaper[] {
  const query = search.trim().toLowerCase();
  return items.filter((item) => {
    if (filter === "local" && item.origin !== "local") return false;
    if (filter === "downloaded" && item.origin === "local") return false;
    if (filter === "favorites" && !item.favorite) return false;
    if (filter === "live" && item.kind !== "live") return false;
    return query === "" || item.title.toLowerCase().includes(query);
  });
}

export function countsOf(items: Wallpaper[]): LibraryCounts {
  return {
    all: items.length,
    local: items.filter((item) => item.origin === "local").length,
    downloaded: items.filter((item) => item.origin !== "local").length,
    favorites: items.filter((item) => item.favorite).length,
    live: items.filter((item) => item.kind === "live").length,
  };
}

export function sortByAddedDesc(items: Wallpaper[]): Wallpaper[] {
  return [...items].sort((a, b) =>
    a.addedAt === b.addedAt ? 0 : a.addedAt < b.addedAt ? 1 : -1,
  );
}

export function resolveDownloadEvent(
  map: Record<string, DownloadEvent>,
  event: DownloadEvent,
): Record<string, DownloadEvent> {
  const key = remoteKey(event.provider, event.remoteId);
  return { ...map, [key]: { ...map[key], ...event } };
}
