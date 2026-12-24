import { beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "./api";
import { store } from "./store.svelte";
import type {
  DownloadEvent,
  ProviderInfo,
  RemoteWallpaper,
  SearchPage,
  Settings,
  Wallpaper,
} from "./types";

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

function wallpaper(id: string, origin: Wallpaper["origin"]): Wallpaper {
  return {
    id,
    kind: "image",
    title: `Item ${id}`,
    path: `/tmp/${id}.jpg`,
    thumbPath: null,
    fileName: `${id}.jpg`,
    format: "jpg",
    fileSize: 1000,
    width: 1920,
    height: 1080,
    durationMs: null,
    favorite: false,
    origin,
    accentColor: null,
    sourceId: null,
    sourceUrl: null,
    author: null,
    license: null,
    licenseUrl: null,
    creditText: null,
    addedAt: 1,
  };
}

function downloadEvent(provider: string, remoteId: string): DownloadEvent {
  return {
    taskId: `${provider}:${remoteId}`,
    provider,
    remoteId,
    title: `${provider} ${remoteId}`,
    received: 10,
    total: 1000,
    state: "downloading",
    error: null,
    wallpaperId: null,
  };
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

const providers: ProviderInfo[] = [
  { id: "wallhaven", name: "Wallhaven", staticOnly: false, filters: ["minWidth", "aspect", "sort"] },
  { id: "wikimedia", name: "Wikimedia Commons", staticOnly: false, filters: ["minWidth"] },
  { id: "danbooru", name: "Danbooru", staticOnly: false, filters: ["minWidth", "sort", "nsfw"] },
  { id: "e621", name: "e621", staticOnly: false, filters: ["minWidth", "sort", "nsfw"] },
  { id: "yandere", name: "yande.re", staticOnly: false, filters: ["minWidth", "sort", "nsfw"] },
  { id: "gelbooru", name: "Gelbooru", staticOnly: false, filters: ["minWidth", "sort", "nsfw"] },
  { id: "rule34", name: "Rule34", staticOnly: false, filters: ["minWidth", "sort", "nsfw"] },
];

function settings(nsfwEnabled: boolean): Settings {
  return {
    appearance: "darkroom",
    pauseOnFullscreen: true,
    pauseOnBattery: false,
    nsfwEnabled,
  };
}

describe("NSFW provider gating", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    store.providers = providers;
    store.items = [];
    store.downloads = {};
    store.selectedId = null;
    store.remotePreview = null;
    store.previewOpen = false;
    store.confirm = null;
    store.initialized = false;
    store.applySettingsLocal(settings(false));
    resetDiscover();
  });

  it("hides NSFW providers by default and shows them once enabled", () => {
    expect(store.visibleProviders.map((item) => item.id)).toEqual(["wallhaven", "wikimedia"]);

    store.applySettingsLocal(settings(true));
    expect(store.visibleProviders.map((item) => item.id)).toEqual(
      providers.map((item) => item.id),
    );
  });

  it("keeps raw providers intact regardless of the setting", () => {
    expect(store.providers.map((item) => item.id)).toEqual(providers.map((item) => item.id));
  });

  it("gates Gelbooru and Rule34 sources, library items, previews and downloads", async () => {
    expect(store.visibleProviders.map((item) => item.id)).not.toContain("gelbooru");
    expect(store.visibleProviders.map((item) => item.id)).not.toContain("rule34");
    store.items = [
      wallpaper("g", "gelbooru"),
      wallpaper("r", "rule34"),
      wallpaper("w", "wallhaven"),
    ];
    store.remotePreview = { ...remote("n"), provider: "rule34" };
    expect(store.visibleItems.map((item) => item.id)).toEqual(["w"]);

    await store.setProvider("gelbooru");
    expect(store.discover.providerId).toBe("wallhaven");
    const download = vi.spyOn(api, "downloadRemote");
    await store.startDownload({ ...remote("n"), provider: "gelbooru" });
    expect(download).not.toHaveBeenCalled();

    store.applySettingsLocal(settings(true));
    expect(store.visibleProviders.map((item) => item.id)).toContain("gelbooru");
    expect(store.visibleProviders.map((item) => item.id)).toContain("rule34");
    expect(store.visibleItems.map((item) => item.id)).toEqual(["g", "r", "w"]);
    expect(store.remotePreview).not.toBeNull();
  });

  it("refuses to select a hidden provider", async () => {
    await store.setProvider("danbooru");
    expect(store.discover.providerId).toBe("wallhaven");

    store.applySettingsLocal(settings(true));
    await store.setProvider("danbooru");
    expect(store.discover.providerId).toBe("danbooru");
  });

  it("falls back to wallhaven and clears discover state when disabled mid-session", () => {
    store.applySettingsLocal(settings(true));
    store.discover.providerId = "danbooru";
    store.discover.text = "cat";
    store.discover.results = [remote("nsfw")];
    store.discover.page = 3;
    store.discover.hasMore = true;
    store.discover.total = 42;
    store.discover.loading = true;
    store.discover.loadingMore = true;
    store.discover.error = "boom";
    store.discover.searched = true;

    store.applySettingsLocal(settings(false));

    expect(store.discover.providerId).toBe("wallhaven");
    expect(store.discover.text).toBe("");
    expect(store.discover.results).toEqual([]);
    expect(store.discover.page).toBe(1);
    expect(store.discover.hasMore).toBe(false);
    expect(store.discover.total).toBeNull();
    expect(store.discover.loading).toBe(false);
    expect(store.discover.loadingMore).toBe(false);
    expect(store.discover.error).toBeNull();
    expect(store.discover.searched).toBe(false);
  });

  it("ignores an in-flight NSFW response after opt-out", async () => {
    store.applySettingsLocal(settings(true));
    store.discover.providerId = "danbooru";
    let resolveSearch!: (page: SearchPage) => void;
    const spy = vi.spyOn(api, "searchRemote").mockReturnValue(
      new Promise<SearchPage>((resolve) => {
        resolveSearch = resolve;
      }),
    );

    const pending = store.search(true);
    store.applySettingsLocal(settings(false));
    resolveSearch(page([remote("late")], 1, false));
    await pending;

    expect(spy).toHaveBeenCalledWith("danbooru", expect.objectContaining({ page: 1 }));
    expect(store.discover.providerId).toBe("wallhaven");
    expect(store.discover.results).toEqual([]);
    expect(store.discover.error).toBeNull();
    expect(store.discover.loading).toBe(false);
  });

  it("preserves nsfwEnabled when updating other settings", async () => {
    const updated = vi.spyOn(api, "updateSettings").mockImplementation(async (next) => next);
    store.applySettingsLocal(settings(true));

    await store.updateSettings({ pauseOnBattery: true });

    expect(store.settings).toEqual({
      appearance: "darkroom",
      pauseOnFullscreen: true,
      pauseOnBattery: true,
      nsfwEnabled: true,
    });
    expect(updated).toHaveBeenCalledWith(expect.objectContaining({ nsfwEnabled: true }));
  });

  it("clears an NSFW remote preview and hidden library selection on opt-out", () => {
    store.applySettingsLocal(settings(true));
    store.items = [wallpaper("nsfw-item", "danbooru"), wallpaper("sfw-item", "wallhaven")];
    store.selectedId = "nsfw-item";
    store.remotePreview = { ...remote("nsfw"), provider: "danbooru" };
    store.previewOpen = true;

    store.applySettingsLocal(settings(false));

    expect(store.selectedId).toBeNull();
    expect(store.remotePreview).toBeNull();
    expect(store.previewOpen).toBe(false);
  });

  it("refuses direct searches for NSFW providers while disabled", async () => {
    const spy = vi.spyOn(api, "searchRemote");
    store.discover.providerId = "yandere";
    store.discover.text = "cat";

    await store.search(true);

    expect(spy).not.toHaveBeenCalled();
    expect(store.discover.providerId).toBe("yandere");
    expect(store.discover.loading).toBe(false);
  });

  it("persists nsfwEnabled false and gates discover state through updateSettings", async () => {
    const updated = vi.spyOn(api, "updateSettings").mockImplementation(async (next) => next);
    store.applySettingsLocal(settings(true));
    store.discover.providerId = "danbooru";
    store.discover.results = [{ ...remote("nsfw"), provider: "danbooru" }];
    store.discover.searched = true;
    store.discover.page = 2;

    await store.updateSettings({ nsfwEnabled: false });

    expect(updated).toHaveBeenCalledWith(expect.objectContaining({ nsfwEnabled: false }));
    expect(store.settings.nsfwEnabled).toBe(false);
    expect(store.discover.providerId).toBe("wallhaven");
    expect(store.discover.results).toEqual([]);
    expect(store.discover.searched).toBe(false);
  });

  it("reloads Wallhaven after disabling from an NSFW provider once initialized", async () => {
    const spy = vi
      .spyOn(api, "searchRemote")
      .mockResolvedValue(page([remote("sfw")], 1, false));
    store.initialized = true;
    store.applySettingsLocal(settings(true));
    store.discover.providerId = "danbooru";
    store.discover.results = [{ ...remote("nsfw"), provider: "danbooru" }];
    store.discover.searched = true;

    store.applySettingsLocal(settings(false));

    expect(store.discover.providerId).toBe("wallhaven");
    expect(spy).toHaveBeenCalledWith("wallhaven", expect.objectContaining({ page: 1 }));
    await vi.waitFor(() => expect(store.discover.searched).toBe(true));
    expect(store.discover.results.map((item) => item.remoteId)).toEqual(["sfw"]);
    expect(store.discover.loading).toBe(false);
  });

  it("hides NSFW-origin library items and counts until re-enabled", () => {
    store.items = [
      wallpaper("w", "wallhaven"),
      wallpaper("l", "local"),
      wallpaper("d", "danbooru"),
      wallpaper("e", "e621"),
    ];

    expect(store.visibleItems.map((item) => item.id)).toEqual(["w", "l"]);
    expect(store.counts).toEqual({ all: 2, local: 1, downloaded: 1, favorites: 0, live: 0 });
    expect(store.items.map((item) => item.id)).toEqual(["w", "l", "d", "e"]);

    store.applySettingsLocal(settings(true));

    expect(store.visibleItems.map((item) => item.id)).toEqual(["w", "l", "d", "e"]);
    expect(store.counts.all).toBe(4);
    expect(store.counts.downloaded).toBe(3);
  });

  it("blocks NSFW downloads while disabled and hides active NSFW downloads", async () => {
    const download = vi.spyOn(api, "downloadRemote");
    store.downloads = { "danbooru:n1": downloadEvent("danbooru", "n1") };

    expect(store.activeDownloads).toEqual([]);
    await store.startDownload({ ...remote("n2"), provider: "danbooru" });
    expect(download).not.toHaveBeenCalled();
    expect(store.downloads["danbooru:n2"]).toBeUndefined();

    store.applySettingsLocal(settings(true));
    expect(store.activeDownloads.map((event) => event.provider)).toEqual(["danbooru"]);

    store.applySettingsLocal(settings(false));
    expect(store.activeDownloads).toEqual([]);
    expect(store.downloads["danbooru:n1"]).toBeDefined();
  });
});
