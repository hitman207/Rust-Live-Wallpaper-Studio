import { describe, expect, it } from "vitest";
import { ACCENTS, LAYOUTS, THEMES, accentFor, isAccent, isAppearance, isLayout, themeFor } from "./themes";

describe("themes", () => {
  it("lists six unique themes and six unique accents", () => {
    expect(THEMES.map((theme) => theme.id)).toEqual([
      "darkroom",
      "moodboard",
      "moodboard-dark",
      "midnight",
      "sage",
      "blush",
    ]);
    expect(ACCENTS.map((accent) => accent.id)).toEqual([
      "terracotta",
      "amber",
      "forest",
      "ocean",
      "plum",
      "rose",
    ]);
    expect(new Set(THEMES.map((theme) => theme.id)).size).toBe(THEMES.length);
    expect(new Set(ACCENTS.map((accent) => accent.id)).size).toBe(ACCENTS.length);
  });

  it("uses a default accent that exists in the accent list", () => {
    for (const theme of THEMES) {
      expect(isAccent(theme.defaultAccent)).toBe(true);
    }
  });

  it("resolves every theme id and falls back to darkroom for unknown ids", () => {
    for (const theme of THEMES) {
      expect(themeFor(theme.id).id).toBe(theme.id);
    }
    expect(themeFor("neon" as never).id).toBe("darkroom");
  });

  it("offers both UI layouts with the top navigation default", () => {
    expect(LAYOUTS.map((layout) => layout.id)).toEqual(["moodboard", "sidebar"]);
    expect(isLayout("moodboard")).toBe(true);
    expect(isLayout("sidebar")).toBe(true);
    expect(isLayout("grid")).toBe(false);
    expect(isLayout(undefined)).toBe(false);
  });

  it("validates appearance and accent values from persisted settings", () => {
    expect(isAppearance("moodboard-dark")).toBe(true);
    expect(isAppearance("neon")).toBe(false);
    expect(isAppearance(null)).toBe(false);
    expect(isAccent("ocean")).toBe(true);
    expect(isAccent("teal")).toBe(false);
    expect(isAccent(undefined)).toBe(false);
    expect(themeFor("neon" as never).id).toBe("darkroom");
    expect(accentFor("teal" as never).id).toBe("terracotta");
  });
});
