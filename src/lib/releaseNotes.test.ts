import { describe, expect, it } from "vitest";
import { formatReleaseNotes } from "./releaseNotes";

describe("formatReleaseNotes", () => {
  it("returns empty text for missing notes", () => {
    expect(formatReleaseNotes(null)).toBe("");
    expect(formatReleaseNotes("   ")).toBe("");
  });

  it("compacts release markdown into plain text", () => {
    const markdown = [
      "## Wallpaper Studio v0.5.0",
      "",
      "### Features",
      "- **Check for updates** button in [Settings](https://example.com)",
      "- Runs `check_for_update` for v0.5.0",
      "",
      "---",
      "",
      "### Fixes",
      "Fixed __playback__ on multi-monitor setups.",
      "",
    ].join("\r\n");

    expect(formatReleaseNotes(markdown)).toBe(
      [
        "Features",
        "• Check for updates button in Settings",
        "• Runs check_for_update for v0.5.0",
        "",
        "Fixes",
        "Fixed playback on multi-monitor setups.",
      ].join("\n"),
    );
  });

  it("leaves plain notes intact", () => {
    expect(formatReleaseNotes("Adds update checks.\nFixes things.")).toBe(
      "Adds update checks.\nFixes things.",
    );
    expect(formatReleaseNotes("1.5x faster scanning\n- item")).toBe("1.5x faster scanning\n• item");
  });
});
