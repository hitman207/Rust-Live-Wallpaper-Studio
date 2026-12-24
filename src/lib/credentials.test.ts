import { describe, expect, it } from "vitest";
import {
  CREDENTIAL_PROVIDERS,
  credentialIdentifier,
  credentialStatusDefaults,
  credentialStatusMap,
} from "./credentials";

describe("credentials", () => {
  it("lists the five credential providers in stable order", () => {
    expect(CREDENTIAL_PROVIDERS.map((def) => def.provider)).toEqual([
      "wallhaven",
      "danbooru",
      "e621",
      "gelbooru",
      "rule34",
    ]);
  });

  it("defines identifier labels and optional/required flags", () => {
    const byId = Object.fromEntries(CREDENTIAL_PROVIDERS.map((def) => [def.provider, def]));
    expect(byId.wallhaven.identifierLabel).toBeNull();
    expect(byId.danbooru.identifierLabel).toBe("Username");
    expect(byId.e621.identifierLabel).toBe("Username");
    expect(byId.gelbooru.identifierLabel).toBe("User ID");
    expect(byId.rule34.identifierLabel).toBe("User ID");
    expect(byId.wallhaven.required).toBe(false);
    expect(byId.danbooru.required).toBe(false);
    expect(byId.e621.required).toBe(false);
    expect(byId.gelbooru.required).toBe(true);
    expect(byId.rule34.required).toBe(true);
  });

  it("defaults every provider to not configured and merges partial status responses", () => {
    const empty = {
      wallhaven: false,
      danbooru: false,
      e621: false,
      gelbooru: false,
      rule34: false,
    };
    expect(credentialStatusDefaults()).toEqual(empty);
    expect(
      credentialStatusMap([
        { provider: "gelbooru", configured: true },
        { provider: "wallhaven", configured: true },
        { provider: "not-a-provider", configured: true },
      ]),
    ).toEqual({ ...empty, wallhaven: true, gelbooru: true });
  });

  it("sends an empty identifier for key-only providers and trims the rest", () => {
    const wallhaven = CREDENTIAL_PROVIDERS[0];
    const danbooru = CREDENTIAL_PROVIDERS[1];
    expect(credentialIdentifier(wallhaven, "ignored")).toBe("");
    expect(credentialIdentifier(danbooru, "  alice  ")).toBe("alice");
  });
});
