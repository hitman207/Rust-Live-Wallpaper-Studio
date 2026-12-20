import { describe, expect, it } from "vitest";
import { formatBytes, formatDuration } from "./format";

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
