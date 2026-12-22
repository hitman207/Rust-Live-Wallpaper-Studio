import { beforeEach, describe, expect, it } from "vitest";
import { store } from "./store.svelte";
import type { RemoteWallpaper } from "./types";

function remote(id: string): RemoteWallpaper {
  return {
    provider: "wallhaven",
    remoteId: id,
    title: `Wallpaper ${id}`,
    thumbUrl: `https://th.wallhaven.cc/lg/${id}.jpg`,
    fullUrl: `https://w.wallhaven.cc/full/${id}.jpg`,
    width: 1920,
    height: 1080,
    fileSize: 1000,
    format: "jpg",
    sourceUrl: `https://wallhaven.cc/w/${id}`,
    author: null,
    license: null,
    licenseUrl: null,
    creditText: null,
  };
}

describe("selection", () => {
  beforeEach(() => {
    store.clearSelection();
  });

  it("selects a library item without opening the preview popup", () => {
    store.selectLibraryItem("some-id");

    expect(store.selectedId).toBe("some-id");
    expect(store.remotePreview).toBeNull();
    expect(store.previewOpen).toBe(false);
  });

  it("selects a remote item without opening the preview popup", () => {
    const item = remote("a");
    store.selectRemote(item);

    expect(store.remotePreview).toEqual(item);
    expect(store.selectedId).toBeNull();
    expect(store.previewOpen).toBe(false);
  });

  it("opens the preview popup explicitly after selecting", () => {
    store.selectLibraryItem("some-id");
    store.openPreview();

    expect(store.previewOpen).toBe(true);
  });
});
