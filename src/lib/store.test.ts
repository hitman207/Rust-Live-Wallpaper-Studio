import { beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "./api";
import { store } from "./store.svelte";
import type { RemoteWallpaper, SearchPage } from "./types";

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

function page(items: RemoteWallpaper[], pageNumber: number, hasMore: boolean): SearchPage {
  return { items, page: pageNumber, hasMore, total: 2 };
}

function resetDiscover() {
  store.discover.providerId = "wallhaven";
  store.discover.text = "nature";
  store.discover.minWidth = null;
  store.discover.aspect = "any";
  store.discover.sort = "relevance";
  store.discover.results = [];
  store.discover.page = 1;
  store.discover.hasMore = false;
  store.discover.total = null;
  store.discover.loading = false;
  store.discover.loadingMore = false;
  store.discover.error = null;
  store.discover.searched = false;
}

describe("store.search", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    resetDiscover();
  });

  it("loads the next page and appends its unique results", async () => {
    const first = remote("a");
    const second = remote("b");
    const spy = vi
      .spyOn(api, "searchRemote")
      .mockResolvedValueOnce(page([first], 1, true))
      .mockResolvedValueOnce(page([first, second], 2, false));

    await store.search(true);
    expect(spy).toHaveBeenLastCalledWith("wallhaven", expect.objectContaining({ page: 1 }));

    await store.search(false);
    expect(spy).toHaveBeenLastCalledWith("wallhaven", expect.objectContaining({ page: 2 }));
    expect(store.discover.results.map((item) => item.remoteId)).toEqual(["a", "b"]);
    expect(store.discover.page).toBe(2);
    expect(store.discover.hasMore).toBe(false);
    expect(store.discover.loadingMore).toBe(false);
  });

  it("keeps the current page after a failed load so retrying requests the next page", async () => {
    const first = remote("a");
    const second = remote("b");
    const spy = vi
      .spyOn(api, "searchRemote")
      .mockResolvedValueOnce(page([first], 1, true))
      .mockRejectedValueOnce(new Error("offline"))
      .mockResolvedValueOnce(page([second], 2, false));

    await store.search(true);
    await store.search(false);

    expect(store.discover.page).toBe(1);
    expect(store.discover.results.map((item) => item.remoteId)).toEqual(["a"]);
    expect(store.discover.error).toContain("offline");

    await store.search(false);
    expect(spy).toHaveBeenLastCalledWith("wallhaven", expect.objectContaining({ page: 2 }));
    expect(store.discover.results.map((item) => item.remoteId)).toEqual(["a", "b"]);
    expect(store.discover.error).toBeNull();
    expect(store.discover.page).toBe(2);
  });
});
