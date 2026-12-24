import { api, events, remoteKey } from "./api";
import { countsOf } from "./library";
import { moodQuery, type Mood } from "./mood";
import { isNsfwProviderId, isProviderVisible } from "./providers";
import type {
  AppInfo,
  AspectFilter,
  ConfirmState,
  DesktopState,
  DownloadEvent,
  LibraryCounts,
  LibraryFilter,
  LiveStatus,
  ProviderInfo,
  RemoteWallpaper,
  Route,
  SearchQuery,
  Settings,
  SortOrder,
  Toast,
  Wallpaper,
} from "./types";

const idleLive = (): LiveStatus => ({
  phase: "idle",
  wallpaperId: null,
  title: null,
  message: null,
});

let toastId = 1;

type DiscoverState = {
  providerId: string;
  text: string;
  minWidth: number | null;
  aspect: AspectFilter;
  sort: SortOrder;
  results: RemoteWallpaper[];
  page: number;
  hasMore: boolean;
  total: number | null;
  loading: boolean;
  loadingMore: boolean;
  error: string | null;
  searched: boolean;
};

class AppStore {
  appInfo = $state<AppInfo | null>(null);
  settings = $state<Settings>({
    appearance: "darkroom",
    pauseOnFullscreen: true,
    pauseOnBattery: false,
    nsfwEnabled: false,
  });
  route = $state<Route>({ view: "discover" });
  items = $state<Wallpaper[]>([]);
  desktop = $state<DesktopState>({
    mode: "none",
    staticWallpaperId: null,
    live: idleLive(),
  });
  libraryFilter = $state<LibraryFilter>("all");
  librarySearch = $state("");
  selectedId = $state<string | null>(null);
  remotePreview = $state<RemoteWallpaper | null>(null);
  previewOpen = $state(false);
  downloads = $state<Record<string, DownloadEvent>>({});
  discover = $state<DiscoverState>({
    providerId: "wallhaven",
    text: "",
    minWidth: null,
    aspect: "any",
    sort: "relevance",
    results: [],
    page: 1,
    hasMore: false,
    total: null,
    loading: false,
    loadingMore: false,
    error: null,
    searched: false,
  });
  toasts = $state<Toast[]>([]);
  confirm = $state<ConfirmState | null>(null);
  providers = $state<ProviderInfo[]>([]);
  initialized = $state(false);
  discoverToken = 0;
  settingsRequest = 0;

  get visibleProviders(): ProviderInfo[] {
    return this.providers.filter((provider) =>
      isProviderVisible(provider, this.settings.nsfwEnabled),
    );
  }

  get visibleItems(): Wallpaper[] {
    if (this.settings.nsfwEnabled) return this.items;
    return this.items.filter((item) => !isNsfwProviderId(item.origin, this.providers));
  }

  get counts(): LibraryCounts {
    return countsOf(this.visibleItems);
  }

  get visibleDownloads(): Record<string, DownloadEvent> {
    if (this.settings.nsfwEnabled) return this.downloads;
    return Object.fromEntries(
      Object.entries(this.downloads).filter(
        ([, event]) => !isNsfwProviderId(event.provider, this.providers),
      ),
    );
  }

  get activeDownloads(): DownloadEvent[] {
    return Object.values(this.visibleDownloads).filter(
      (download) => download.state === "queued" || download.state === "downloading",
    );
  }

  toast(message: string, kind: Toast["kind"] = "info") {
    const id = toastId++;
    this.toasts.push({ id, message, kind });
    window.setTimeout(() => {
      this.toasts = this.toasts.filter((t) => t.id !== id);
    }, 5000);
  }

  applySettingsLocal(settings: Settings) {
    this.settings = { ...settings, nsfwEnabled: settings.nsfwEnabled ?? false };
    if (typeof document !== "undefined") {
      document.documentElement.dataset.appearance = this.settings.appearance;
    }
    this.enforceNsfwGate();
  }

  enforceNsfwGate() {
    if (this.settings.nsfwEnabled) return;
    let fallback = false;
    if (isNsfwProviderId(this.discover.providerId, this.providers)) {
      this.resetDiscover("wallhaven");
      fallback = true;
    }
    const hiddenSelection =
      this.selectedId !== null &&
      !this.visibleItems.some((item) => item.id === this.selectedId);
    const hiddenRemote =
      this.remotePreview !== null &&
      isNsfwProviderId(this.remotePreview.provider, this.providers);
    if (hiddenSelection || hiddenRemote) this.clearSelection();
    if (this.confirm && !this.visibleItems.some((item) => item.id === this.confirm!.id)) {
      this.confirm = null;
    }
    if (fallback && this.initialized) void this.search(true);
  }

  async init() {
    await events.onLibraryChanged(() => {
      void this.refreshLibrary();
      void this.refreshDesktop();
    });
    await events.onDownloadProgress((event) => {
      const key = remoteKey(event.provider, event.remoteId);
      this.downloads = { ...this.downloads, [key]: event };
      if (event.state === "done") {
        void this.refreshLibrary();
        if (event.wallpaperId) {
          const current = this.downloads[key];
          this.downloads = {
            ...this.downloads,
            [key]: { ...current, wallpaperId: event.wallpaperId },
          };
        }
      }
    });
    await events.onLiveStatus((status) => {
      this.desktop.live = status;
      void this.refreshDesktop();
    });
    await events.onDesktopChanged((state) => {
      this.desktop = state;
    });
    await events.onSettingsChanged((settings) => this.applySettingsLocal(settings));

    try {
      this.applySettingsLocal(await api.getSettings());
      this.appInfo = await api.getAppInfo();
      this.providers = await api.getProviders();
      this.enforceNsfwGate();
      await this.refreshLibrary();
      await this.refreshDesktop();
      await this.initDiscover();
    } catch (error) {
      this.toast(String(error), "error");
    }
    this.initialized = true;
  }

  async refreshLibrary() {
    try {
      this.items = await api.listLibrary("all", null);
    } catch (error) {
      this.toast(String(error), "error");
    }
  }

  async refreshDesktop() {
    try {
      this.desktop = await api.getDesktopState();
    } catch (error) {
      this.toast(String(error), "error");
    }
  }

  async updateSettings(patch: Partial<Settings>) {
    const previous = { ...this.settings };
    const request = ++this.settingsRequest;
    const next = { ...previous, ...patch };
    this.applySettingsLocal(next);
    try {
      const saved = await api.updateSettings(next);
      if (request === this.settingsRequest) this.applySettingsLocal(saved);
    } catch (error) {
      if (request === this.settingsRequest) {
        this.applySettingsLocal(previous);
        this.toast(String(error), "error");
      }
    }
  }

  async importViaPicker() {
    try {
      const paths = await api.pickImportFiles();
      if (paths.length) await this.importPaths(paths);
    } catch (error) {
      this.toast(String(error), "error");
    }
  }

  async importPaths(paths: string[]) {
    try {
      const report = await api.importFiles(paths);
      this.toast(`Imported ${report.imported.length} wallpaper(s)`, "success");
      if (report.skipped.length) {
        const first = report.skipped[0];
        this.toast(
          `${first.reason}: ${first.path}${
            report.skipped.length > 1 ? ` and ${report.skipped.length - 1} more` : ""
          }`,
          "error",
        );
      }
      await this.refreshLibrary();
      if (report.imported.length) this.selectLibraryItem(report.imported[0].id);
    } catch (error) {
      this.toast(String(error), "error");
    }
  }

  async setFavorite(id: string, favorite: boolean) {
    const item = this.items.find((i) => i.id === id);
    if (!item) return;
    const previous = item.favorite;
    item.favorite = favorite;
    try {
      const updated = await api.setFavorite(id, favorite);
      Object.assign(item, updated);
    } catch (error) {
      item.favorite = previous;
      this.toast(String(error), "error");
    }
  }

  requestRemove(id: string) {
    const item = this.items.find((i) => i.id === id);
    if (item) this.confirm = { id, title: item.title };
  }

  async confirmRemove() {
    const request = this.confirm;
    if (!request) return;
    this.confirm = null;
    try {
      await api.removeWallpaper(request.id);
      if (this.selectedId === request.id) this.clearSelection();
      await this.refreshLibrary();
      await this.refreshDesktop();
    } catch (error) {
      this.toast(String(error), "error");
    }
  }

  async setStatic(id: string) {
    try {
      this.desktop = await api.setStaticWallpaper(id);
      this.toast("Wallpaper set", "success");
      await this.refreshDesktop();
    } catch (error) {
      this.toast(String(error), "error");
    }
  }

  async playLive(id: string) {
    try {
      this.desktop.live = await api.setLiveWallpaper(id);
      await this.refreshDesktop();
    } catch (error) {
      this.toast(String(error), "error");
    }
  }

  async pauseLive(paused: boolean) {
    try {
      this.desktop.live = await api.pauseLive(paused);
      await this.refreshDesktop();
    } catch (error) {
      this.toast(String(error), "error");
    }
  }

  async stopLive() {
    try {
      this.desktop.live = await api.stopLive();
      await this.refreshDesktop();
    } catch (error) {
      this.toast(String(error), "error");
    }
  }

  selectLibraryItem(id: string) {
    const item = this.items.find((candidate) => candidate.id === id);
    if (item && !this.settings.nsfwEnabled && isNsfwProviderId(item.origin, this.providers)) return;
    this.selectedId = id;
    this.remotePreview = null;
    this.previewOpen = false;
  }

  selectRemote(item: RemoteWallpaper) {
    if (!this.settings.nsfwEnabled && isNsfwProviderId(item.provider, this.providers)) return;
    this.remotePreview = item;
    this.selectedId = null;
    this.previewOpen = false;
  }

  clearSelection() {
    this.selectedId = null;
    this.remotePreview = null;
    this.previewOpen = false;
  }

  openPreview() {
    if (this.selectedId !== null || this.remotePreview !== null) this.previewOpen = true;
  }

  closePreview() {
    this.previewOpen = false;
  }

  resetDiscover(id: string) {
    this.discoverToken++;
    const d = this.discover;
    d.providerId = id;
    d.text = "";
    d.results = [];
    d.page = 1;
    d.hasMore = false;
    d.total = null;
    d.loading = false;
    d.loadingMore = false;
    d.error = null;
    d.searched = false;
  }

  async setProvider(id: string) {
    if (!this.settings.nsfwEnabled && isNsfwProviderId(id, this.providers)) return;
    this.resetDiscover(id);
    if (id === "wallhaven") await this.search(true);
  }

  async search(reset = true) {
    const d = this.discover;
    const providerId = d.providerId;
    if (!this.settings.nsfwEnabled && isNsfwProviderId(providerId, this.providers)) return;
    const token = ++this.discoverToken;
    const nextPage = reset ? 1 : d.page + 1;
    if (reset) {
      d.page = 1;
      d.results = [];
    }
    const query: SearchQuery = {
      text: d.text,
      page: nextPage,
      minWidth: d.minWidth,
      aspect: d.aspect,
      sort: d.sort,
    };
    d.error = null;
    if (reset) d.loading = true;
    else d.loadingMore = true;
    try {
      const page = await api.searchRemote(providerId, query);
      if (token !== this.discoverToken) return;
      const known = new Set(d.results.map((item) => remoteKey(item.provider, item.remoteId)));
      d.results = reset
        ? page.items
        : [...d.results, ...page.items.filter((item) => !known.has(remoteKey(item.provider, item.remoteId)))];
      d.page = page.page;
      d.hasMore = page.hasMore;
      d.total = page.total;
      d.searched = true;
    } catch (error) {
      if (token !== this.discoverToken) return;
      d.error = String(error);
    } finally {
      if (token === this.discoverToken) {
        d.loading = false;
        d.loadingMore = false;
      }
    }
  }

  async initDiscover() {
    if (this.discover.providerId === "wallhaven") await this.search(true);
  }

  async runMood(mood: Mood) {
    const query = moodQuery(mood);
    this.discover.providerId = "wallhaven";
    this.discover.text = query.text;
    this.discover.page = query.page;
    this.discover.minWidth = query.minWidth;
    this.discover.aspect = query.aspect;
    this.discover.sort = query.sort;
    this.route = { view: "discover" };
    await this.search(true);
  }

  async startDownload(item: RemoteWallpaper) {
    if (!this.settings.nsfwEnabled && isNsfwProviderId(item.provider, this.providers)) return;
    const key = remoteKey(item.provider, item.remoteId);
    const state = this.downloads[key]?.state;
    if (state === "queued" || state === "downloading") return;
    this.downloads = {
      ...this.downloads,
      [key]: {
        taskId: key,
        provider: item.provider,
        remoteId: item.remoteId,
        title: item.title,
        received: 0,
        total: item.fileSize,
        state: "queued",
        error: null,
        wallpaperId: null,
      },
    };
    try {
      const wallpaper = await api.downloadRemote(item);
      const current = this.downloads[key];
      this.downloads = {
        ...this.downloads,
        [key]: {
          ...current,
          state: "done",
          received: wallpaper.fileSize,
          wallpaperId: wallpaper.id,
        },
      };
      this.toast(`Downloaded ${item.title}`, "success");
      await this.refreshLibrary();
    } catch (error) {
      const current = this.downloads[key];
      this.downloads = {
        ...this.downloads,
        [key]: { ...current, state: "failed", error: String(error) },
      };
      this.toast(String(error), "error");
    }
  }

  downloadStateFor(provider: string, remoteId: string) {
    return this.downloads[remoteKey(provider, remoteId)]?.state;
  }

  downloadedWallpaperFor(provider: string, remoteId: string): Wallpaper | undefined {
    return this.visibleItems.find((item) => item.origin === provider && item.sourceId === remoteId);
  }

  async openExternal(url: string) {
    try {
      await api.openExternal(url);
    } catch (error) {
      this.toast(String(error), "error");
    }
  }

  async reveal(id: string) {
    try {
      await api.revealWallpaper(id);
    } catch (error) {
      this.toast(String(error), "error");
    }
  }

  async openLibraryFolder() {
    try {
      await api.openLibraryFolder();
    } catch (error) {
      this.toast(String(error), "error");
    }
  }
}

export const store = new AppStore();
