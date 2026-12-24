import { describe, expect, it } from "vitest";
import {
  isNsfwProvider,
  isNsfwProviderId,
  isProviderVisible,
  originLabel,
  providerHint,
  providerLabel,
  providerSearchPlaceholder,
} from "./providers";
import type { ProviderInfo } from "./types";

const provider = (overrides: Partial<ProviderInfo>): ProviderInfo => ({
  id: "wallhaven",
  name: "Wallhaven",
  staticOnly: false,
  filters: ["minWidth", "sort"],
  ...overrides,
});

describe("providers", () => {
  it("labels known providers and falls back to the id", () => {
    expect(providerLabel("wallhaven")).toBe("Wallhaven");
    expect(providerLabel("wikimedia")).toBe("Wikimedia Commons");
    expect(providerLabel("danbooru")).toBe("Danbooru");
    expect(providerLabel("e621")).toBe("e621");
    expect(providerLabel("yandere")).toBe("yande.re");
    expect(providerLabel("gelbooru")).toBe("Gelbooru");
    expect(providerLabel("rule34")).toBe("Rule34");
    expect(providerLabel("unknown")).toBe("unknown");
    expect(originLabel("local")).toBe("Local");
    expect(originLabel("wallhaven")).toBe("Wallhaven");
    expect(originLabel("wikimedia")).toBe("Wikimedia Commons");
    expect(originLabel("danbooru")).toBe("Danbooru");
    expect(originLabel("e621")).toBe("e621");
    expect(originLabel("yandere")).toBe("yande.re");
    expect(originLabel("gelbooru")).toBe("Gelbooru");
    expect(originLabel("rule34")).toBe("Rule34");
  });

  it("gates providers by the nsfw filter", () => {
    const nsfw = provider({ id: "danbooru", filters: ["minWidth", "sort", "nsfw"] });
    const sfw = provider({ id: "wallhaven" });
    const gelbooru = provider({ id: "gelbooru", filters: ["minWidth", "sort", "nsfw"] });
    const rule34 = provider({ id: "rule34", filters: ["minWidth", "sort", "nsfw"] });
    expect(isNsfwProvider(nsfw)).toBe(true);
    expect(isNsfwProvider(sfw)).toBe(false);
    expect(isProviderVisible(nsfw, false)).toBe(false);
    expect(isProviderVisible(nsfw, true)).toBe(true);
    expect(isProviderVisible(sfw, false)).toBe(true);
    expect(isProviderVisible(gelbooru, false)).toBe(false);
    expect(isProviderVisible(gelbooru, true)).toBe(true);
    expect(isProviderVisible(rule34, false)).toBe(false);
    expect(isProviderVisible(rule34, true)).toBe(true);
    expect(isNsfwProviderId("e621", [sfw])).toBe(true);
    expect(isNsfwProviderId("gelbooru", [sfw])).toBe(true);
    expect(isNsfwProviderId("rule34", [sfw])).toBe(true);
    expect(isNsfwProviderId("wallhaven", [sfw])).toBe(false);
    expect(isNsfwProviderId("unknown", [])).toBe(false);
  });

  it("provides hints and search placeholders", () => {
    const nsfw = provider({ id: "yandere", filters: ["minWidth", "sort", "nsfw"] });
    const wikimedia = provider({ id: "wikimedia", filters: ["minWidth"] });
    expect(providerHint(provider({ id: "wallhaven" }))).toBe("SFW");
    expect(providerHint(wikimedia)).toBe("CC");
    expect(providerHint(nsfw)).toBe("18+");
    expect(providerHint(provider({ id: "gelbooru", filters: ["minWidth", "nsfw"] }))).toBe("18+");
    expect(providerHint(provider({ id: "rule34", filters: ["minWidth", "nsfw"] }))).toBe("18+");
    expect(providerSearchPlaceholder("wallhaven")).toBe("Search Wallhaven (SFW only)…");
    expect(providerSearchPlaceholder("wikimedia")).toBe("Search Wikimedia Commons…");
    expect(
      providerSearchPlaceholder("danbooru", [
        provider({ id: "danbooru", filters: ["minWidth", "nsfw"] }),
      ]),
    ).toBe("Search Danbooru (18+)…");
    expect(
      providerSearchPlaceholder("custom", [provider({ id: "custom", filters: ["nsfw"] })]),
    ).toBe("Search custom (18+)…");
    expect(providerSearchPlaceholder("e621")).toBe("Search e621 (18+)…");
    expect(providerSearchPlaceholder("yandere")).toBe("Search yande.re (18+)…");
    expect(providerSearchPlaceholder("gelbooru")).toBe("Search Gelbooru (18+)…");
    expect(providerSearchPlaceholder("rule34")).toBe("Search Rule34 (18+)…");
    expect(providerSearchPlaceholder("unknown")).toBe("Search unknown…");
  });
});
