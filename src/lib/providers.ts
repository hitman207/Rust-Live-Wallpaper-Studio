import type { ProviderInfo } from "./types";

const PROVIDER_LABELS: Record<string, string> = {
  wallhaven: "Wallhaven",
  wikimedia: "Wikimedia Commons",
  danbooru: "Danbooru",
  e621: "e621",
  yandere: "yande.re",
  gelbooru: "Gelbooru",
  rule34: "Rule34",
};

export const NSFW_PROVIDER_IDS = [
  "danbooru",
  "e621",
  "yandere",
  "gelbooru",
  "rule34",
] as const;

const NSFW_IDS = new Set<string>(NSFW_PROVIDER_IDS);

export function providerLabel(id: string): string {
  return PROVIDER_LABELS[id] ?? id;
}

export function originLabel(origin: string): string {
  return origin === "local" ? "Local" : providerLabel(origin);
}

export function isNsfwProvider(provider: Pick<ProviderInfo, "id" | "filters">): boolean {
  return provider.filters.includes("nsfw");
}

export function isNsfwProviderId(
  id: string,
  providers: Pick<ProviderInfo, "id" | "filters">[] = [],
): boolean {
  const provider = providers.find((item) => item.id === id);
  return provider ? isNsfwProvider(provider) : NSFW_IDS.has(id);
}

export function isProviderVisible(
  provider: Pick<ProviderInfo, "id" | "filters">,
  nsfwEnabled: boolean,
): boolean {
  return nsfwEnabled || !isNsfwProvider(provider);
}

export function providerHint(provider: Pick<ProviderInfo, "id" | "filters">): string {
  if (isNsfwProvider(provider)) return "18+";
  return provider.id === "wallhaven" ? "SFW" : "CC";
}

export function providerSearchPlaceholder(
  id: string,
  providers: Pick<ProviderInfo, "id" | "filters">[] = [],
): string {
  if (id === "wallhaven") return "Search Wallhaven (SFW only)…";
  if (id === "wikimedia") return "Search Wikimedia Commons…";
  const name = providerLabel(id);
  return isNsfwProviderId(id, providers) ? `Search ${name} (18+)…` : `Search ${name}…`;
}
