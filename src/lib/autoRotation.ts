import type { AutoRotationSource, AutoRotationState, Wallpaper } from "./types";

export const ROTATION_INTERVALS = [
  { hours: 1, label: "Every hour" },
  { hours: 6, label: "Every 6 hours" },
  { hours: 12, label: "Every 12 hours" },
  { hours: 24, label: "Every day" },
  { hours: 72, label: "Every 3 days" },
  { hours: 168, label: "Every week" },
] as const;

export const DEFAULT_AUTO_ROTATION: AutoRotationState = {
  enabled: false,
  intervalHours: 24,
  source: "favorites",
  selectedIds: [],
  nextChangeAt: null,
  lastChangedAt: null,
};

export function rotationPool(
  items: Wallpaper[],
  source: AutoRotationSource,
  selectedIds: string[],
): Wallpaper[] {
  return items.filter(
    (item) =>
      item.kind === "image" &&
      (source === "favorites" ? item.favorite : selectedIds.includes(item.id)),
  );
}

export function formatNextRotation(nextChangeAt: number | null, now: number): string {
  if (nextChangeAt === null) return "Not scheduled";
  const diff = nextChangeAt - now;
  if (diff <= 0) return "Any moment now";
  const minutes = Math.floor(diff / 60000);
  if (minutes < 1) return "In less than a minute";
  const days = Math.floor(minutes / 1440);
  const hours = Math.floor((minutes % 1440) / 60);
  const mins = minutes % 60;
  if (days > 0) return `In ${days}d ${hours}h`;
  if (hours > 0) return `In ${hours}h ${mins}m`;
  return `In ${mins}m`;
}
