import { describe, expect, it } from "vitest";
import { formatAspectRatio, formatBytes, formatDuration, formatResolution } from "./format";

describe("formatBytes", () => {
  it("formats byte sizes", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(1536)).toBe("1.5 KB");
    expect(formatBytes(4_400_000_000)).toBe("4.1 GB");
  });
});

describe("formatDuration", () => {
  it("formats durations", () => {
    expect(formatDuration(72_000)).toBe("1:12");
    expect(formatDuration(3_723_000)).toBe("1:02:03");
    expect(formatDuration(0)).toBe("0:00");
  });
});

describe("formatResolution", () => {
  it("formats valid dimensions", () => {
    expect(formatResolution(3840, 2160)).toBe("3840 × 2160");
  });

  it("returns an em dash for missing or non-positive dimensions", () => {
    expect(formatResolution(null, 2160)).toBe("—");
    expect(formatResolution(3840, undefined)).toBe("—");
    expect(formatResolution(0, 2160)).toBe("—");
    expect(formatResolution(3840, -1)).toBe("—");
  });
});

describe("formatAspectRatio", () => {
  it("returns friendly labels for common ratios", () => {
    expect(formatAspectRatio(3840, 2160)).toBe("16:9");
    expect(formatAspectRatio(1920, 1200)).toBe("16:10");
    expect(formatAspectRatio(2560, 1080)).toBe("21:9");
    expect(formatAspectRatio(21, 9)).toBe("21:9");
    expect(formatAspectRatio(800, 600)).toBe("4:3");
    expect(formatAspectRatio(1080, 1920)).toBe("9:16");
    expect(formatAspectRatio(1000, 1000)).toBe("1:1");
  });

  it("falls back to a decimal ratio for uncommon dimensions", () => {
    expect(formatAspectRatio(1234, 1000)).toBe("1.23:1");
  });

  it("uses the reduced ratio when both terms are small", () => {
    expect(formatAspectRatio(37, 29)).toBe("37:29");
    expect(formatAspectRatio(74, 58)).toBe("37:29");
  });

  it("returns an em dash for missing or non-positive dimensions", () => {
    expect(formatAspectRatio(null, 1080)).toBe("—");
    expect(formatAspectRatio(1920, undefined)).toBe("—");
    expect(formatAspectRatio(0, 1080)).toBe("—");
    expect(formatAspectRatio(1920, 0)).toBe("—");
  });
});
