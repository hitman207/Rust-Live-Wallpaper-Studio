import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api, remoteKey } from "./api";
import { credentialStatusDefaults } from "./credentials";
import { MOODS } from "./mood";
import { store } from "./store.svelte";
import type {
  DownloadEvent,
  ProviderInfo,
  RemoteWallpaper,
  SearchPage,
  Settings,
  UpdateCheck,
  Wallpaper,
} from "./types";

function remote(id: string, provider = "wallhaven"): RemoteWallpaper {
  return {
    provider,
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

function page(
  items: RemoteWallpaper[],
  pageNumber: number,
  hasMore: boolean,
  total: number | null = 2,
): SearchPage {
  return { items, page: pageNumber, hasMore, total };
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
  store.discoverToken++;
  store.allSourcesKey = "";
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
  store.discover.partialError = null;
  store.discover.sourceStates = {};
  store.discover.searched = false;
}

const providers: ProviderInfo[] = [
  {
    id: "wallhaven",
    name: "Wallhaven",
    staticOnly: false,
    filters: ["minWidth", "aspect", "sort"],
    requiresCredentials: false,
  },
  {
    id: "wikimedia",
    name: "Wikimedia Commons",
    staticOnly: false,
    filters: ["minWidth"],
    requiresCredentials: false,
  },
  {
    id: "nasa",
    name: "NASA Image Library",
    staticOnly: false,
    filters: ["minWidth"],
    requiresCredentials: false,
  },
  {
    id: "cleveland",
    name: "Cleveland Museum of Art",
    staticOnly: false,
    filters: ["minWidth"],
    requiresCredentials: false,
  },
  {
    id: "unsplash",
    name: "Unsplash",
    staticOnly: false,
    filters: ["minWidth", "sort"],
    requiresCredentials: true,
  },
  {
    id: "pixabay",
    name: "Pixabay",
    staticOnly: false,
    filters: ["minWidth", "sort"],
    requiresCredentials: true,
  },
  {
    id: "danbooru",
    name: "Danbooru",
    staticOnly: false,
    filters: ["minWidth", "sort", "nsfw"],
    requiresCredentials: true,
  },
  {
    id: "e621",
    name: "e621",
    staticOnly: false,
    filters: ["minWidth", "sort", "nsfw"],
    requiresCredentials: true,
  },
  {
    id: "yandere",
    name: "yande.re",
    staticOnly: false,
    filters: ["minWidth", "sort", "nsfw"],
    requiresCredentials: true,
  },
  {
    id: "gelbooru",
    name: "Gelbooru",
    staticOnly: false,
    filters: ["minWidth", "sort", "nsfw"],
    requiresCredentials: true,
  },
  {
    id: "rule34",
    name: "Rule34",
    staticOnly: false,
    filters: ["minWidth", "sort", "nsfw"],
    requiresCredentials: true,
  },
];

const keylessSfw = ["wallhaven", "wikimedia", "nasa", "cleveland"];

function providerById(id: string): ProviderInfo {
  return providers.find((item) => item.id === id)!;
}

function allCredentials(): Record<string, boolean> {
  return {
    ...credentialStatusDefaults(),
    unsplash: true,
    pixabay: true,
    danbooru: true,
    e621: true,
    yandere: true,
    gelbooru: true,
    rule34: true,
  };
}

function settings(nsfwEnabled: boolean): Settings {
  return {
    appearance: "darkroom",
    accent: null,
    layout: "moodboard",
    pauseOnFullscreen: true,
    pauseOnBattery: false,
    nsfwEnabled,
    launchOnStartup: false,
  };
}

describe("startup setting", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    vi.stubGlobal("window", { setTimeout: () => 0 });
    store.toasts = [];
    store.applySettingsLocal(settings(false));
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("persists launchOnStartup and reverts when the backend refuses it", async () => {
    const updated = vi.spyOn(api, "updateSettings").mockImplementation(async (next) => next);
    await store.updateSettings({ launchOnStartup: true });
    expect(updated).toHaveBeenCalledWith(expect.objectContaining({ launchOnStartup: true }));
    expect(store.settings.launchOnStartup).toBe(true);

    updated.mockRejectedValueOnce(new Error("could not enable start with Windows"));
    await store.updateSettings({ launchOnStartup: false });
    expect(store.settings.launchOnStartup).toBe(true);
    expect(store.toasts.some((toast) => toast.kind === "error")).toBe(true);
  });
});

describe("store.search", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    store.providers = providers;
    store.credentialStatus = credentialStatusDefaults();
    store.initialized = false;
    resetDiscover();
    store.applySettingsLocal(settings(false));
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

  it("clears stale totals when a fresh search fails", async () => {
    vi.spyOn(api, "searchRemote")
      .mockResolvedValueOnce(page([remote("a")], 1, false, 75))
      .mockRejectedValueOnce(new Error("down"));
    store.discover.providerId = "wallhaven";
    store.discover.text = "q";

    await store.search(true);
    expect(store.discover.total).toBe(75);

    await store.search(true);
    expect(store.discover.results).toEqual([]);
    expect(store.discover.error).toContain("down");
    expect(store.discover.total).toBeNull();
    expect(store.discover.searched).toBe(false);
    expect(store.discover.loading).toBe(false);
  });

  it("chooseProvider keeps the query, searches when present, and can switch to all sources", async () => {
    const spy = vi.spyOn(api, "searchRemote").mockResolvedValue(page([], 1, false, 0));
    store.discover.providerId = "wallhaven";
    store.discover.text = "lake";

    await store.chooseProvider("nasa");
    expect(store.discover.providerId).toBe("nasa");
    expect(store.discover.text).toBe("lake");
    expect(spy).toHaveBeenLastCalledWith("nasa", expect.objectContaining({ text: "lake", page: 1 }));

    spy.mockClear();
    await store.chooseProvider("all");
    expect(store.discover.providerId).toBe("all");
    expect(store.discover.text).toBe("lake");
    expect(spy.mock.calls.map(([id]) => id)).toEqual(keylessSfw);

    spy.mockClear();
    store.discover.text = "";
    await store.chooseProvider("all");
    expect(store.discover.text).toBe("");
    expect(spy).not.toHaveBeenCalled();

    spy.mockClear();
    await store.chooseProvider("danbooru");
    expect(store.discover.providerId).toBe("all");
    expect(spy).not.toHaveBeenCalled();
  });
});

describe("NSFW provider gating", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    store.providers = providers;
    store.credentialStatus = credentialStatusDefaults();
    store.credentialStatusError = null;
    store.items = [];
    store.downloads = {};
    store.selectedId = null;
    store.remotePreview = null;
    store.previewOpen = false;
    store.confirm = null;
    store.initialized = false;
    resetDiscover();
    store.applySettingsLocal(settings(false));
  });

  it("hides NSFW providers by default and shows them once enabled with credentials", () => {
    expect(store.visibleProviders.map((item) => item.id)).toEqual(keylessSfw);

    store.applySettingsLocal(settings(true));
    expect(store.visibleProviders.map((item) => item.id)).toEqual(keylessSfw);

    store.credentialStatus = allCredentials();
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
    store.remotePreview = { ...remote("n", "rule34") };
    expect(store.visibleItems.map((item) => item.id)).toEqual(["w"]);

    await store.setProvider("gelbooru");
    expect(store.discover.providerId).toBe("wallhaven");
    const download = vi.spyOn(api, "downloadRemote");
    await store.startDownload({ ...remote("n", "gelbooru") });
    expect(download).not.toHaveBeenCalled();

    store.credentialStatus = { ...store.credentialStatus, gelbooru: true, rule34: true };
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
    expect(store.discover.providerId).toBe("wallhaven");

    store.credentialStatus = { ...store.credentialStatus, danbooru: true };
    await store.setProvider("danbooru");
    expect(store.discover.providerId).toBe("danbooru");
  });

  it("falls back to wallhaven and clears discover state when disabled mid-session", () => {
    store.credentialStatus = { ...store.credentialStatus, danbooru: true };
    store.applySettingsLocal(settings(true));
    store.discover.providerId = "danbooru";
    store.discover.text = "cat";
    store.discover.results = [remote("nsfw", "danbooru")];
    store.discover.page = 3;
    store.discover.hasMore = true;
    store.discover.total = 42;
    store.discover.loading = true;
    store.discover.loadingMore = true;
    store.discover.error = "boom";
    store.discover.partialError = "warn";
    store.discover.sourceStates = {
      danbooru: { page: 3, hasMore: true, error: null, total: null },
    };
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
    expect(store.discover.partialError).toBeNull();
    expect(store.discover.sourceStates).toEqual({});
    expect(store.discover.searched).toBe(false);
  });

  it("ignores an in-flight NSFW response after opt-out", async () => {
    store.credentialStatus = { ...store.credentialStatus, danbooru: true };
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
    resolveSearch(page([remote("late", "danbooru")], 1, false));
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
      accent: null,
      layout: "moodboard",
      pauseOnFullscreen: true,
      pauseOnBattery: true,
      nsfwEnabled: true,
      launchOnStartup: false,
    });
    expect(updated).toHaveBeenCalledWith(expect.objectContaining({ nsfwEnabled: true }));
  });

  it("applies theme, scheme and accent attributes to the document", () => {
    const dataset: Record<string, string> = {};
    const original = globalThis.document;
    Object.defineProperty(globalThis, "document", {
      configurable: true,
      value: { documentElement: { dataset } },
    });
    try {
      store.applySettingsLocal({
        ...settings(false),
        appearance: "moodboard-dark",
        accent: "ocean",
      });
      expect(dataset.appearance).toBe("moodboard-dark");
      expect(dataset.scheme).toBe("dark");
      expect(dataset.accent).toBe("ocean");

      store.applySettingsLocal({ ...settings(false), appearance: "sage", accent: null });
      expect(dataset.appearance).toBe("sage");
      expect(dataset.scheme).toBe("light");
      expect(dataset.accent).toBeUndefined();

      store.applySettingsLocal({
        ...settings(false),
        appearance: "darkroom",
        accent: "ocean",
      });
      expect(store.settings.accent).toBe("ocean");
      expect(dataset.appearance).toBe("darkroom");
      expect(dataset.accent).toBe("ocean");

      store.applySettingsLocal({ ...settings(false), layout: "sidebar" });
      expect(store.settings.layout).toBe("sidebar");

      store.applySettingsLocal({
        ...settings(false),
        appearance: "neon" as never,
        accent: "teal" as never,
        layout: "grid" as never,
      });
      expect(store.settings.appearance).toBe("darkroom");
      expect(store.settings.accent).toBeNull();
      expect(store.settings.layout).toBe("moodboard");
      expect(dataset.appearance).toBe("darkroom");
      expect(dataset.scheme).toBe("dark");
    } finally {
      Object.defineProperty(globalThis, "document", {
        configurable: true,
        value: original,
      });
    }
  });

  it("clears an NSFW remote preview and hidden library selection on opt-out", () => {
    store.credentialStatus = { ...store.credentialStatus, danbooru: true };
    store.applySettingsLocal(settings(true));
    store.items = [wallpaper("nsfw-item", "danbooru"), wallpaper("sfw-item", "wallhaven")];
    store.selectedId = "nsfw-item";
    store.remotePreview = { ...remote("nsfw", "danbooru") };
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
    store.credentialStatus = { ...store.credentialStatus, danbooru: true };
    store.applySettingsLocal(settings(true));
    store.discover.providerId = "danbooru";
    store.discover.results = [{ ...remote("nsfw", "danbooru") }];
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
    store.credentialStatus = { ...store.credentialStatus, danbooru: true };
    store.applySettingsLocal(settings(true));
    store.discover.providerId = "danbooru";
    store.discover.results = [{ ...remote("nsfw", "danbooru") }];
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
    await store.startDownload({ ...remote("n2", "danbooru") });
    expect(download).not.toHaveBeenCalled();
    expect(store.downloads["danbooru:n2"]).toBeUndefined();

    store.applySettingsLocal(settings(true));
    expect(store.activeDownloads.map((event) => event.provider)).toEqual(["danbooru"]);

    store.applySettingsLocal(settings(false));
    expect(store.activeDownloads).toEqual([]);
    expect(store.downloads["danbooru:n1"]).toBeDefined();
  });
});

describe("credential-gated visibility", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    store.providers = providers;
    store.credentialStatus = credentialStatusDefaults();
    store.credentialStatusError = null;
    store.items = [];
    store.downloads = {};
    store.selectedId = null;
    store.remotePreview = null;
    store.previewOpen = false;
    store.confirm = null;
    store.initialized = false;
    resetDiscover();
    store.applySettingsLocal(settings(false));
  });

  it("keeps keyless SFW sources visible and hides keyed SFW sources until credentials exist", () => {
    expect(store.visibleProviders.map((item) => item.id)).toEqual(keylessSfw);
    expect(providerById("wallhaven").requiresCredentials).toBe(false);
    expect(store.credentialStatus.wallhaven).toBe(false);

    store.credentialStatus = { ...store.credentialStatus, unsplash: true };
    expect(store.visibleProviders.map((item) => item.id)).toEqual([...keylessSfw, "unsplash"]);

    store.credentialStatus = { ...store.credentialStatus, unsplash: false, pixabay: true };
    expect(store.visibleProviders.map((item) => item.id)).toEqual([...keylessSfw, "pixabay"]);
  });

  it("requires both the 18+ toggle and saved credentials for NSFW sources", () => {
    store.credentialStatus = { ...store.credentialStatus, danbooru: true };
    store.applySettingsLocal(settings(false));
    expect(store.visibleProviders.map((item) => item.id)).not.toContain("danbooru");

    store.applySettingsLocal(settings(true));
    expect(store.visibleProviders.map((item) => item.id)).toContain("danbooru");

    store.credentialStatus = { ...store.credentialStatus, danbooru: false };
    store.applySettingsLocal(settings(true));
    expect(store.visibleProviders.map((item) => item.id)).not.toContain("danbooru");
  });

  it("refreshes credentials on save and reveals newly configured sources", async () => {
    const save = vi.spyOn(api, "setProviderCredentials").mockResolvedValue(undefined);
    const status = vi
      .spyOn(api, "getCredentialStatus")
      .mockResolvedValue([{ provider: "unsplash", configured: true }]);
    store.credentialStatusError = "old error";

    await store.saveCredentials("unsplash", "", "secret");

    expect(save).toHaveBeenCalledWith("unsplash", "", "secret");
    expect(status).toHaveBeenCalled();
    expect(store.credentialStatus.unsplash).toBe(true);
    expect(store.credentialStatus.pixabay).toBe(false);
    expect(store.credentialStatusError).toBeNull();
    expect(store.visibleProviders.map((item) => item.id)).toContain("unsplash");
  });

  it("falls back from a keyed source when its key is cleared, keeps library items selected", async () => {
    store.credentialStatus = { ...store.credentialStatus, unsplash: true };
    store.applySettingsLocal(settings(false));
    await store.setProvider("unsplash");
    expect(store.discover.providerId).toBe("unsplash");
    store.discover.text = "sky";
    store.discover.results = [remote("u", "unsplash")];
    store.discover.page = 2;
    store.discover.hasMore = true;
    store.discover.searched = true;
    store.items = [wallpaper("u-item", "unsplash"), wallpaper("w-item", "wallhaven")];
    store.selectedId = "u-item";
    store.remotePreview = remote("u-preview", "unsplash");
    store.previewOpen = true;

    const clear = vi.spyOn(api, "clearProviderCredentials").mockResolvedValue(undefined);
    vi.spyOn(api, "getCredentialStatus").mockResolvedValue([
      { provider: "unsplash", configured: false },
    ]);

    await store.clearCredentials("unsplash");

    expect(clear).toHaveBeenCalledWith("unsplash");
    expect(store.credentialStatus.unsplash).toBe(false);
    expect(store.visibleProviders.map((item) => item.id)).not.toContain("unsplash");
    expect(store.discover.providerId).toBe("wallhaven");
    expect(store.discover.text).toBe("");
    expect(store.discover.results).toEqual([]);
    expect(store.discover.searched).toBe(false);
    expect(store.remotePreview).toBeNull();
    expect(store.selectedId).toBe("u-item");
    expect(store.visibleItems.map((item) => item.id)).toEqual(["u-item", "w-item"]);
    expect(store.previewOpen).toBe(false);
  });

  it("keeps refresh errors non-throwing and propagates credential API errors", async () => {
    vi.spyOn(api, "getCredentialStatus").mockRejectedValue(new Error("vault locked"));
    await expect(store.refreshCredentialStatus()).resolves.toBeUndefined();
    expect(store.credentialStatusError).toContain("vault locked");

    vi.spyOn(api, "setProviderCredentials").mockRejectedValue(new Error("bad key"));
    await expect(store.saveCredentials("unsplash", "", "wrong")).rejects.toThrow("bad key");

    vi.spyOn(api, "clearProviderCredentials").mockRejectedValue(new Error("cannot clear"));
    await expect(store.clearCredentials("unsplash")).rejects.toThrow("cannot clear");
  });

  it("gates keyed remote selection, downloads and searches while credentials are missing", async () => {
    const unsplashItem = remote("u", "unsplash");

    store.selectRemote(unsplashItem);
    expect(store.remotePreview).toBeNull();

    const download = vi.spyOn(api, "downloadRemote");
    await store.startDownload(unsplashItem);
    expect(download).not.toHaveBeenCalled();

    const search = vi.spyOn(api, "searchRemote");
    store.discover.providerId = "unsplash";
    store.discover.text = "sky";
    await store.search(true);
    expect(search).not.toHaveBeenCalled();
    expect(store.discover.loading).toBe(false);

    store.credentialStatus = { ...store.credentialStatus, unsplash: true };
    store.selectRemote(unsplashItem);
    expect(store.remotePreview).toEqual(unsplashItem);
  });
});

describe("all-sources search", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    store.providers = providers;
    store.credentialStatus = credentialStatusDefaults();
    store.credentialStatusError = null;
    store.items = [];
    store.downloads = {};
    store.selectedId = null;
    store.remotePreview = null;
    store.previewOpen = false;
    store.confirm = null;
    store.initialized = false;
    resetDiscover();
    store.applySettingsLocal(settings(false));
  });

  it("resets discover state on setProvider('all') without searching", async () => {
    const search = vi.spyOn(api, "searchRemote");
    store.discover.text = "cats";
    store.discover.results = [remote("x")];
    store.discover.searched = true;
    store.discover.loading = true;
    store.discover.partialError = "warn";
    store.discover.sourceStates = {
      wallhaven: { page: 1, hasMore: true, error: null, total: null },
    };

    await store.setProvider("all");

    expect(search).not.toHaveBeenCalled();
    expect(store.discover.providerId).toBe("all");
    expect(store.discover.text).toBe("");
    expect(store.discover.results).toEqual([]);
    expect(store.discover.searched).toBe(false);
    expect(store.discover.loading).toBe(false);
    expect(store.discover.partialError).toBeNull();
    expect(store.discover.sourceStates).toEqual({});
  });

  it("runMood searches all visible sources for the mood", async () => {
    const search = vi
      .spyOn(api, "searchRemote")
      .mockImplementation(async (provider) => page([remote(`${provider}-1`, provider)], 1, false, 1));
    const mood = MOODS.find((item) => item.id === "botanical-calm")!;

    await store.runMood(mood);

    expect(store.discover.providerId).toBe("all");
    expect(store.discover.text).toBe("botanical leaves");
    expect(store.discover.minWidth).toBe(2560);
    expect(store.discover.aspect).toBe("16x9");
    expect(search.mock.calls.map(([id]) => id)).toEqual(keylessSfw);
    for (const [, query] of search.mock.calls) {
      expect(query).toMatchObject({ text: "botanical leaves", minWidth: 2560, page: 1 });
    }
    expect(store.discover.results.map((item) => item.provider)).toEqual(keylessSfw);
    expect(store.discover.error).toBeNull();
    expect(store.discover.loading).toBe(false);
  });

  it("fans out only to currently visible providers", async () => {
    store.discover.providerId = "all";
    store.discover.text = "space";
    const search = vi
      .spyOn(api, "searchRemote")
      .mockImplementation(async (_provider, query) => page([], query.page, false, null));

    await store.search(true);

    expect(search.mock.calls.map(([id]) => id)).toEqual(keylessSfw);
    for (const [, query] of search.mock.calls) {
      expect(query).toMatchObject({ text: "space", page: 1 });
    }
    expect(store.discover.searched).toBe(true);
    expect(store.discover.loading).toBe(false);
    expect(store.discover.results).toEqual([]);
  });

  it("interleaves results round-robin and dedupes by provider and remote id", async () => {
    store.discover.providerId = "all";
    store.discover.text = "mix";
    const pages: Record<string, SearchPage> = {
      wallhaven: page([remote("a", "wallhaven"), remote("b", "wallhaven")], 1, false, 2),
      wikimedia: page([remote("a", "wikimedia")], 1, false, 1),
      nasa: page([remote("c", "nasa"), remote("c", "nasa")], 1, false, null),
      cleveland: page([], 1, false, 3),
    };
    vi.spyOn(api, "searchRemote").mockImplementation(async (provider) => pages[provider]);

    await store.search(true);

    expect(
      store.discover.results.map((item) => remoteKey(item.provider, item.remoteId)),
    ).toEqual(["wallhaven:a", "wikimedia:a", "nasa:c", "wallhaven:b"]);
    expect(store.discover.error).toBeNull();
    expect(store.discover.partialError).toBeNull();
    expect(store.discover.searched).toBe(true);
    expect(store.discover.sourceStates.wallhaven).toEqual({
      page: 1,
      hasMore: false,
      error: null,
      total: 2,
    });
    expect(store.discover.total).toBe(6);
  });

  it("sums non-null totals and keeps hasMore when any source has more", async () => {
    store.providers = [
      providerById("wallhaven"),
      providerById("wikimedia"),
      providerById("nasa"),
    ];
    store.discover.providerId = "all";
    store.discover.text = "q";
    vi.spyOn(api, "searchRemote").mockImplementation(async (provider) => {
      if (provider === "wallhaven") return page([remote("w", "wallhaven")], 1, false, 10);
      if (provider === "wikimedia") return page([remote("m", "wikimedia")], 1, true, 20);
      return page([], 1, false, null);
    });

    await store.search(true);

    expect(store.discover.results.map((item) => remoteKey(item.provider, item.remoteId))).toEqual([
      "wallhaven:w",
      "wikimedia:m",
    ]);
    expect(store.discover.total).toBe(30);
    expect(store.discover.hasMore).toBe(true);
    expect(store.discover.page).toBe(1);
  });

  it("loads more only from sources with more pages using each source's next page", async () => {
    store.discover.providerId = "all";
    store.discover.text = "q";
    const search = vi
      .spyOn(api, "searchRemote")
      .mockImplementation(async (provider, query) => {
        if (query.page === 1) {
          if (provider === "wallhaven") return page([remote("w1", "wallhaven")], 1, true, 10);
          if (provider === "wikimedia") return page([remote("m1", "wikimedia")], 1, true, 10);
          if (provider === "nasa") return page([remote("n1", "nasa")], 1, false, 10);
          return page([remote("c1", "cleveland")], 1, true, 10);
        }
        if (provider === "wallhaven") {
          return page([remote("w1", "wallhaven"), remote("w2", "wallhaven")], 2, false, 10);
        }
        if (provider === "wikimedia") return page([remote("m2", "wikimedia")], 2, false, 10);
        if (provider === "cleveland") return page([remote("c2", "cleveland")], 2, false, 10);
        return page([], query.page, false, 10);
      });

    await store.search(true);
    expect(
      store.discover.results.map((item) => remoteKey(item.provider, item.remoteId)),
    ).toEqual(["wallhaven:w1", "wikimedia:m1", "nasa:n1", "cleveland:c1"]);

    search.mockClear();
    await store.search(false);

    expect(search.mock.calls.map(([id]) => id).sort()).toEqual([
      "cleveland",
      "wallhaven",
      "wikimedia",
    ]);
    for (const [, query] of search.mock.calls) expect(query.page).toBe(2);
    expect(
      store.discover.results.map((item) => remoteKey(item.provider, item.remoteId)),
    ).toEqual([
      "wallhaven:w1",
      "wikimedia:m1",
      "nasa:n1",
      "cleveland:c1",
      "wikimedia:m2",
      "cleveland:c2",
      "wallhaven:w2",
    ]);
    expect(store.discover.hasMore).toBe(false);
    expect(store.discover.loadingMore).toBe(false);
    expect(store.discover.sourceStates.wallhaven).toEqual({
      page: 2,
      hasMore: false,
      error: null,
      total: 10,
    });
    expect(store.discover.sourceStates.nasa).toEqual({
      page: 1,
      hasMore: false,
      error: null,
      total: 10,
    });
  });

  it("keeps successful results and reports failed sources in partialError", async () => {
    store.discover.providerId = "all";
    store.discover.text = "q";
    vi.spyOn(api, "searchRemote").mockImplementation(async (provider) => {
      if (provider === "wikimedia") throw new Error("down");
      if (provider === "wallhaven") return page([remote("w1", "wallhaven")], 1, false, 5);
      if (provider === "nasa") return page([remote("n1", "nasa")], 1, false, 5);
      return page([remote("c1", "cleveland")], 1, false, 5);
    });

    await store.search(true);

    expect(
      store.discover.results.map((item) => remoteKey(item.provider, item.remoteId)),
    ).toEqual(["wallhaven:w1", "nasa:n1", "cleveland:c1"]);
    expect(store.discover.partialError).toContain("Some sources failed:");
    expect(store.discover.partialError).toContain("Wikimedia Commons");
    expect(store.discover.partialError).toContain("down");
    expect(store.discover.error).toBeNull();
    expect(store.discover.searched).toBe(true);
    expect(store.discover.sourceStates.wikimedia).toEqual({
      page: 0,
      hasMore: false,
      error: "Error: down",
      total: null,
    });
    expect(store.discover.total).toBe(15);
  });

  it("sets error and clears prior results state when every source fails on reset", async () => {
    store.providers = [providerById("wallhaven")];
    store.discover.providerId = "all";
    store.discover.text = "q";
    vi.spyOn(api, "searchRemote")
      .mockResolvedValueOnce(page([remote("old", "wallhaven")], 1, true, 4))
      .mockRejectedValueOnce(new Error("offline"));
    await store.search(true);
    expect(store.discover.searched).toBe(true);

    await store.search(true);

    expect(store.discover.results).toEqual([]);
    expect(store.discover.error).toContain("offline");
    expect(store.discover.error).toContain("Wallhaven");
    expect(store.discover.partialError).toBeNull();
    expect(store.discover.hasMore).toBe(false);
    expect(store.discover.total).toBeNull();
    expect(store.discover.loading).toBe(false);
    expect(store.discover.searched).toBe(false);
  });

  it("neutralizes only the filters that not every visible source supports", async () => {
    store.providers = [providerById("wallhaven"), providerById("unsplash")];
    store.credentialStatus = { ...credentialStatusDefaults(), unsplash: true };
    store.discover.providerId = "all";
    store.discover.text = "q";
    store.discover.aspect = "16x9";
    store.discover.sort = "latest";
    const search = vi
      .spyOn(api, "searchRemote")
      .mockImplementation(async (_provider, query) => page([], query.page, false, null));

    await store.search(true);

    expect(search).toHaveBeenCalledTimes(2);
    for (const [, query] of search.mock.calls) {
      expect(query).toMatchObject({ aspect: "any", sort: "latest" });
    }
  });

  it("keeps existing results and sets partialError when every source fails on load-more", async () => {
    store.providers = [providerById("wallhaven")];
    store.discover.providerId = "all";
    store.discover.text = "q";
    const search = vi
      .spyOn(api, "searchRemote")
      .mockResolvedValueOnce(page([remote("w1", "wallhaven")], 1, true, 4))
      .mockRejectedValueOnce(new Error("timeout"));

    await store.search(true);
    await store.search(false);

    expect(store.discover.results.map((item) => remoteKey(item.provider, item.remoteId))).toEqual(
      ["wallhaven:w1"],
    );
    expect(store.discover.partialError).toContain("Wallhaven");
    expect(store.discover.partialError).toContain("timeout");
    expect(store.discover.error).toBeNull();
    expect(store.discover.loadingMore).toBe(false);
    expect(store.discover.hasMore).toBe(true);
    expect(store.discover.sourceStates.wallhaven).toEqual({
      page: 1,
      hasMore: true,
      error: "Error: timeout",
      total: 4,
    });
    expect(search).toHaveBeenCalledTimes(2);
  });

  it("restarts an active all-sources search and discards stale responses when 18+ changes", async () => {
    store.providers = [providerById("wallhaven"), providerById("danbooru")];
    store.credentialStatus = { ...credentialStatusDefaults(), danbooru: true };
    store.applySettingsLocal(settings(false));
    store.discover.providerId = "all";
    store.discover.text = "cat";
    let resolveOld!: (value: SearchPage) => void;
    let calls = 0;
    const search = vi.spyOn(api, "searchRemote").mockImplementation((provider) => {
      calls++;
      if (calls === 1) {
        return new Promise<SearchPage>((resolve) => {
          resolveOld = resolve;
        });
      }
      return Promise.resolve(page([remote(`new-${provider}`, provider)], 1, false, null));
    });

    const pending = store.search(true);
    expect(search).toHaveBeenCalledTimes(1);

    store.applySettingsLocal(settings(true));
    await vi.waitFor(() => expect(store.discover.loading).toBe(false));

    const restartedKeys = store.discover.results.map((item) =>
      remoteKey(item.provider, item.remoteId),
    );
    expect(restartedKeys).toEqual(["wallhaven:new-wallhaven", "danbooru:new-danbooru"]);
    expect(search.mock.calls.map(([id]) => id)).toEqual(["wallhaven", "wallhaven", "danbooru"]);

    resolveOld(page([remote("old", "wallhaven")], 1, false, 1));
    await pending;

    expect(
      store.discover.results.map((item) => remoteKey(item.provider, item.remoteId)),
    ).toEqual(restartedKeys);
    expect(store.discover.loading).toBe(false);
    expect(store.discover.searched).toBe(true);
  });

  it("restarts an active all-sources search after saving credentials for a keyed source", async () => {
    store.providers = [providerById("wallhaven"), providerById("unsplash")];
    store.credentialStatus = credentialStatusDefaults();
    store.applySettingsLocal(settings(false));
    store.discover.providerId = "all";
    store.discover.text = "sky";
    const search = vi
      .spyOn(api, "searchRemote")
      .mockImplementation(async (provider) =>
        page([remote(`p-${provider}`, provider)], 1, false, null),
      );

    await store.search(true);
    expect(search.mock.calls.map(([id]) => id)).toEqual(["wallhaven"]);
    expect(store.discover.results.map((item) => remoteKey(item.provider, item.remoteId))).toEqual(
      ["wallhaven:p-wallhaven"],
    );

    vi.spyOn(api, "setProviderCredentials").mockResolvedValue(undefined);
    vi.spyOn(api, "getCredentialStatus").mockResolvedValue([
      { provider: "unsplash", configured: true },
    ]);
    search.mockClear();

    await store.saveCredentials("unsplash", "", "secret");
    await vi.waitFor(() => expect(store.discover.loading).toBe(false));

    expect(store.visibleProviders.map((item) => item.id)).toEqual(["wallhaven", "unsplash"]);
    expect(search.mock.calls.map(([id]) => id)).toEqual(["wallhaven", "unsplash"]);
    expect(store.discover.results.map((item) => remoteKey(item.provider, item.remoteId))).toEqual(
      ["wallhaven:p-wallhaven", "unsplash:p-unsplash"],
    );
    expect(store.discover.searched).toBe(true);
  });

  it("does not restart an all-sources search when unrelated settings change", async () => {
    store.discover.providerId = "all";
    store.discover.text = "q";
    const search = vi
      .spyOn(api, "searchRemote")
      .mockImplementation(async (_provider, query) => page([], query.page, false, null));

    await store.search(true);
    expect(search).toHaveBeenCalledTimes(4);

    vi.spyOn(api, "updateSettings").mockImplementation(async (next) => next);
    await store.updateSettings({ appearance: "moodboard" });

    expect(search).toHaveBeenCalledTimes(4);
    expect(store.discover.searched).toBe(true);
  });

  it("keeps the summed total after loading more from only the sources with more", async () => {
    store.providers = [providerById("wallhaven"), providerById("wikimedia")];
    store.discover.providerId = "all";
    store.discover.text = "q";
    const search = vi.spyOn(api, "searchRemote").mockImplementation(async (provider, query) => {
      if (provider === "wallhaven") return page([remote("w", "wallhaven")], 1, false, 10);
      if (query.page === 1) return page([remote("m1", "wikimedia")], 1, true, 20);
      return page([remote("m2", "wikimedia")], 2, false, 20);
    });

    await store.search(true);
    expect(store.discover.total).toBe(30);
    await store.search(false);

    expect(search.mock.calls.map(([id, query]) => [id, query.page])).toEqual([
      ["wallhaven", 1],
      ["wikimedia", 1],
      ["wikimedia", 2],
    ]);
    expect(store.discover.total).toBe(30);
  });

  it("prompts instead of fanning out when searching all sources with an empty query", async () => {
    store.discover.providerId = "all";
    store.discover.text = "   ";
    store.discover.searched = true;
    store.discover.results = [remote("old")];
    const search = vi.spyOn(api, "searchRemote");

    await store.search(true);

    expect(search).not.toHaveBeenCalled();
    expect(store.discover.providerId).toBe("all");
    expect(store.discover.results).toEqual([]);
    expect(store.discover.searched).toBe(false);
    expect(store.discover.loading).toBe(false);
    expect(store.discover.error).toBeNull();
  });

  it("discards an in-flight all-sources response after switching sources", async () => {
    store.discover.providerId = "all";
    store.discover.text = "q";
    const resolvers: ((value: SearchPage) => void)[] = [];
    vi.spyOn(api, "searchRemote").mockImplementation(
      () =>
        new Promise<SearchPage>((resolve) => {
          resolvers.push(resolve);
        }),
    );

    const pending = store.search(true);
    expect(resolvers).toHaveLength(4);

    await store.setProvider("wikimedia");
    expect(store.discover.providerId).toBe("wikimedia");

    for (const resolve of resolvers) {
      resolve(page([remote("late", "wallhaven")], 1, false, 1));
    }
    await pending;

    expect(store.discover.providerId).toBe("wikimedia");
    expect(store.discover.results).toEqual([]);
    expect(store.discover.error).toBeNull();
    expect(store.discover.loading).toBe(false);
  });
});

describe("checkForUpdate", () => {
  const update: UpdateCheck = {
    currentVersion: "0.1.0",
    latestVersion: "0.5.0",
    available: true,
    url: "https://github.com/hitman207/Rust-Live-Wallpaper-Studio/releases/tag/v0.5.0",
    publishedAt: "2027-01-05T12:00:00Z",
    notes: "Release notes",
  };

  beforeEach(() => {
    vi.restoreAllMocks();
    store.updateCheck = null;
    store.updateCheckBusy = false;
    store.updateCheckError = null;
  });

  it("stores the result and clears error and busy on success", async () => {
    const check = vi.spyOn(api, "checkForUpdate").mockResolvedValue(update);
    store.updateCheckError = "old error";

    const pending = store.checkForUpdate();
    expect(store.updateCheckBusy).toBe(true);
    expect(store.updateCheckError).toBeNull();
    await pending;

    expect(check).toHaveBeenCalledTimes(1);
    expect(store.updateCheck).toEqual(update);
    expect(store.updateCheckError).toBeNull();
    expect(store.updateCheckBusy).toBe(false);
  });

  it("records the error and clears updateCheck and busy on rejection", async () => {
    vi.spyOn(api, "checkForUpdate").mockRejectedValue(new Error("network down"));
    store.updateCheck = update;

    await store.checkForUpdate();

    expect(store.updateCheck).toBeNull();
    expect(store.updateCheckError).toContain("network down");
    expect(store.updateCheckBusy).toBe(false);
  });

  it("ignores a second call while a check is already running", async () => {
    let resolveCheck!: (value: UpdateCheck) => void;
    const check = vi.spyOn(api, "checkForUpdate").mockReturnValue(
      new Promise<UpdateCheck>((resolve) => {
        resolveCheck = resolve;
      }),
    );

    const first = store.checkForUpdate();
    await store.checkForUpdate();
    expect(check).toHaveBeenCalledTimes(1);

    resolveCheck(update);
    await first;
    expect(store.updateCheck).toEqual(update);
    expect(store.updateCheckBusy).toBe(false);
  });
});

describe("startup update prompt", () => {
  const update: UpdateCheck = {
    currentVersion: "0.1.0",
    latestVersion: "0.5.0",
    available: true,
    url: "https://github.com/hitman207/Rust-Live-Wallpaper-Studio/releases/tag/v0.5.0",
    publishedAt: "2027-01-05T12:00:00Z",
    notes: "Release notes",
  };

  beforeEach(() => {
    vi.restoreAllMocks();
    store.updateCheck = null;
    store.updateCheckBusy = false;
    store.updateCheckError = null;
    store.updatePrompt = null;
  });

  it("shows the prompt and stores the result when an update is available", async () => {
    vi.spyOn(api, "checkForUpdate").mockResolvedValue(update);
    await store.checkForUpdateOnStartup();
    expect(store.updateCheck).toEqual(update);
    expect(store.updatePrompt).toEqual(update);
    expect(store.updateCheckBusy).toBe(false);
  });

  it("does not prompt when already up to date", async () => {
    vi.spyOn(api, "checkForUpdate").mockResolvedValue({ ...update, available: false });
    await store.checkForUpdateOnStartup();
    expect(store.updateCheck?.available).toBe(false);
    expect(store.updatePrompt).toBeNull();
  });

  it("stays silent when the startup check fails", async () => {
    const toastsBefore = store.toasts.length;
    vi.spyOn(api, "checkForUpdate").mockRejectedValue("offline");
    await store.checkForUpdateOnStartup();
    expect(store.updatePrompt).toBeNull();
    expect(store.updateCheckError).toBeNull();
    expect(store.toasts.length).toBe(toastsBefore);
    expect(store.updateCheckBusy).toBe(false);
  });

  it("dismisses the prompt", async () => {
    store.updatePrompt = update;
    store.dismissUpdatePrompt();
    expect(store.updatePrompt).toBeNull();
  });
});
