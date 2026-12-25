import { describe, expect, it } from "vitest";
import {
  CREDENTIAL_PROVIDERS,
  credentialIdentifier,
  credentialStatusDefaults,
  credentialStatusMap,
} from "./credentials";

describe("credentials", () => {
  it("lists the eight credential providers in stable order", () => {
    expect(CREDENTIAL_PROVIDERS.map((def) => def.provider)).toEqual([
      "wallhaven",
      "unsplash",
      "pixabay",
      "danbooru",
      "e621",
      "yandere",
      "gelbooru",
      "rule34",
    ]);
  });

  it("defines identifier labels and optional/required flags", () => {
    const byId = Object.fromEntries(CREDENTIAL_PROVIDERS.map((def) => [def.provider, def]));
    expect(byId.wallhaven.identifierLabel).toBeNull();
    expect(byId.unsplash.identifierLabel).toBeNull();
    expect(byId.pixabay.identifierLabel).toBeNull();
    expect(byId.danbooru.identifierLabel).toBe("Username");
    expect(byId.e621.identifierLabel).toBe("Username");
    expect(byId.yandere.identifierLabel).toBe("Username");
    expect(byId.gelbooru.identifierLabel).toBe("User ID");
    expect(byId.rule34.identifierLabel).toBe("User ID");
    expect(byId.wallhaven.required).toBe(false);
    expect(byId.unsplash.required).toBe(true);
    expect(byId.pixabay.required).toBe(true);
    expect(byId.danbooru.required).toBe(true);
    expect(byId.e621.required).toBe(true);
    expect(byId.yandere.required).toBe(true);
    expect(byId.gelbooru.required).toBe(true);
    expect(byId.rule34.required).toBe(true);
  });

  it("uses the expected help links and required hints", () => {
    const byId = Object.fromEntries(CREDENTIAL_PROVIDERS.map((def) => [def.provider, def]));
    expect(byId.unsplash.helpUrl).toBe("https://unsplash.com/developers");
    expect(byId.pixabay.helpUrl).toBe("https://pixabay.com/api/docs/");
    expect(byId.yandere.helpUrl).toBe("https://yande.re/user/home");
    expect(byId.wallhaven.hint).toContain("Optional");
    for (const def of CREDENTIAL_PROVIDERS.filter((item) => item.required)) {
      expect(def.hint).toContain("Required");
    }
    for (const id of ["danbooru", "e621", "yandere", "gelbooru", "rule34"]) {
      expect(byId[id].hint).toContain("18+");
    }
  });

  it("defaults every provider to not configured and merges partial status responses", () => {
    const empty = {
      wallhaven: false,
      unsplash: false,
      pixabay: false,
      danbooru: false,
      e621: false,
      yandere: false,
      gelbooru: false,
      rule34: false,
    };
    expect(credentialStatusDefaults()).toEqual(empty);
    expect(
      credentialStatusMap([
        { provider: "gelbooru", configured: true },
        { provider: "wallhaven", configured: true },
        { provider: "unsplash", configured: true },
        { provider: "not-a-provider", configured: true },
      ]),
    ).toEqual({ ...empty, wallhaven: true, unsplash: true, gelbooru: true });
  });

  it("sends an empty identifier for key-only providers and trims the rest", () => {
    const byId = Object.fromEntries(CREDENTIAL_PROVIDERS.map((def) => [def.provider, def]));
    expect(credentialIdentifier(byId.wallhaven, "ignored")).toBe("");
    expect(credentialIdentifier(byId.unsplash, "ignored")).toBe("");
    expect(credentialIdentifier(byId.pixabay, "  ignored  ")).toBe("");
    expect(credentialIdentifier(byId.danbooru, "  alice  ")).toBe("alice");
    expect(credentialIdentifier(byId.e621, "  bob ")).toBe("bob");
    expect(credentialIdentifier(byId.yandere, "  carol  ")).toBe("carol");
    expect(credentialIdentifier(byId.gelbooru, "  42  ")).toBe("42");
    expect(credentialIdentifier(byId.rule34, " 7 ")).toBe("7");
  });
});
