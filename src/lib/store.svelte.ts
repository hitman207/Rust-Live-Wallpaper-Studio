import { api, events, remoteKey } from "./api";
import { DEFAULT_AUTO_ROTATION } from "./autoRotation";
import { credentialStatusDefaults, credentialStatusMap } from "./credentials";
import { countsOf } from "./library";
import { moodQuery, type Mood } from "./mood";
import { ALL_SOURCES_ID, isNsfwProviderId, isProviderVisible, providerLabel } from "./providers";
import { isAccent, isAppearance, isLayout, themeFor } from "./themes";
import type {
  AppInfo,
  AspectFilter,
  AutoRotationConfig,
  AutoRotationState,
  ConfirmState,
  DesktopState,
  DownloadEvent,
  LibraryCounts,
  LibraryFilter,
  LiveStatus,
  ProviderInfo,
  RemoteWallpaper,
  Route,
  SearchPage,
  SearchQuery,
  Settings,
  SortOrder,
  Toast,
  UpdateCheck,
  Wallpaper,
} from "./types";

const idleLive = (): LiveStatus => ({
  phase: "idle",
  wallpaperId: null,
  title: null,
  message: null,
});

let toastId = 1;

type SourceState = {
  page: number;
  hasMore: boolean;
  error: string | null;
  total: number | null;
};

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
  partialError: string | null;
  sourceStates: Record<string, SourceState>;
  searched: boolean;
};

function interleave<T>(lists: T[][]): T[] {
  const merged: T[] = [];
  const longest = lists.reduce((max, list) => Math.max(max, list.length), 0);
  for (let index = 0; index < longest; index++) {
    for (const list of lists) {
      if (index < list.length) merged.push(list[index]);
    }
  }
  return merged;
}

class AppStore {
  appInfo = $state<AppInfo | null>(null);
  settings = $state<Settings>({
    appearance: "darkroom",
    accent: null,
    layout: "moodboard",
    pauseOnFullscreen: true,
    pauseOnBattery: false,
    nsfwEnabled: false,
    launchOnStartup: false,
  });
  route = $state<Route>({ view: "discover" });
  items = $state<Wallpaper[]>([]);
  desktop = $state<DesktopState>({
    mode: "none",
    staticWallpaperId: null,
    live: idleLive(),
  });
  autoRotation = $state<AutoRotationState>({ ...DEFAULT_AUTO_ROTATION });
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
    partialError: null,
    sourceStates: {},
    searched: false,
  });
  toasts = $state<Toast[]>([]);
  confirm = $state<ConfirmState | null>(null);
  providers = $state<ProviderInfo[]>([]);
  credentialStatus = $state<Record<string, boolean>>({ ...credentialStatusDefaults() });
  credentialStatusError = $state<string | null>(null);
  updateCheck = $state<UpdateCheck | null>(null);
  updateCheckBusy = $state(false);
  updateCheckError = $state<string | null>(null);
  updatePrompt = $state<UpdateCheck | null>(null);
  initialized = $state(false);
  discoverToken = 0;
  settingsRequest = 0;
  allSourcesKey = "";

  get visibleProviders(): ProviderInfo[] {
    return this.providers.filter((provider) =>
      isProviderVisible(provider, this.settings.nsfwEnabled, this.credentialStatus),
    );
  }

  isProviderVisibleById(id: string): boolean {
    const provider = this.providers.find((item) => item.id === id);
    if (!provider) return this.settings.nsfwEnabled || !isNsfwProviderId(id, this.providers);
    return isProviderVisible(provider, this.settings.nsfwEnabled, this.credentialStatus);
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
    const appearance = isAppearance(settings.appearance) ? settings.appearance : "darkroom";
    const accent = isAccent(settings.accent) ? settings.accent : null;
    const layout = isLayout(settings.layout) ? settings.layout : "moodboard";
    this.settings = {
      ...settings,
      appearance,
      accent,
      layout,
      nsfwEnabled: settings.nsfwEnabled ?? false,
      launchOnStartup: settings.launchOnStartup ?? false,
    };
    if (typeof document !== "undefined") {
      const root = document.documentElement;
      root.dataset.appearance = appearance;
      root.dataset.scheme = themeFor(appearance).scheme;
      if (accent) root.dataset.accent = accent;
      else delete root.dataset.accent;
    }
    this.enforceVisibilityGate();
  }

  enforceVisibilityGate() {
    let fallback = false;
    const d = this.discover;
    if (d.providerId !== ALL_SOURCES_ID && !this.isProviderVisibleById(d.providerId)) {
      this.resetDiscover("wallhaven");
      fallback = true;
    }
    const hiddenSelection =
      this.selectedId !== null &&
      !this.visibleItems.some((item) => item.id === this.selectedId);
    const hiddenRemote =
      this.remotePreview !== null && !this.isProviderVisibleById(this.remotePreview.provider);
    if (hiddenSelection) this.selectedId = null;
    if (hiddenRemote) this.remotePreview = null;
    if (hiddenSelection || hiddenRemote) this.previewOpen = false;
    if (this.confirm && !this.visibleItems.some((item) => item.id === this.confirm!.id)) {
      this.confirm = null;
    }
    if (d.providerId === ALL_SOURCES_ID) {
      const visibleKey = this.visibleProviders.map((provider) => provider.id).join(",");
      const active =
        d.searched ||
        d.loading ||
        d.loadingMore ||
        d.results.length > 0 ||
        Object.keys(d.sourceStates).length > 0;
      if (active && this.allSourcesKey !== visibleKey) {
        this.discoverToken++;
        d.results = [];
        d.page = 1;
        d.hasMore = false;
        d.total = null;
        d.loading = false;
        d.loadingMore = false;
        d.error = null;
        d.partialError = null;
        d.searched = false;
        d.sourceStates = {};
        this.allSourcesKey = "";
        void this.search(true);
      }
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
    await events.onAutoRotationChanged((state) => {
      this.autoRotation = state;
    });

    try {
      this.applySettingsLocal(await api.getSettings());
      this.appInfo = await api.getAppInfo();
      this.providers = await api.getProviders();
      await this.refreshCredentialStatus();
      this.enforceVisibilityGate();
      await this.refreshLibrary();
      await this.refreshDesktop();
      this.autoRotation = await api.getAutoRotation();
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

  async refreshAutoRotation() {
    try {
      this.autoRotation = await api.getAutoRotation();
    } catch (error) {
      this.toast(String(error), "error");
    }
  }

  async updateAutoRotation(patch: Partial<AutoRotationConfig>) {
    const config: AutoRotationConfig = {
      enabled: patch.enabled ?? this.autoRotation.enabled,
      intervalHours: patch.intervalHours ?? this.autoRotation.intervalHours,
      source: patch.source ?? this.autoRotation.source,
      selectedIds: patch.selectedIds ?? this.autoRotation.selectedIds,
    };
    try {
      this.autoRotation = await api.setAutoRotation(config);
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

  async refreshCredentialStatus() {
    try {
      this.credentialStatus = credentialStatusMap(await api.getCredentialStatus());
      this.credentialStatusError = null;
    } catch (error) {
      this.credentialStatusError = String(error);
    }
  }

  async checkForUpdate() {
    if (this.updateCheckBusy) return;
    this.updateCheckBusy = true;
    this.updateCheckError = null;
    this.updateCheck = null;
    try {
      this.updateCheck = await api.checkForUpdate();
    } catch (error) {
      this.updateCheckError = String(error);
    } finally {
      this.updateCheckBusy = false;
    }
  }

  async checkForUpdateOnStartup() {
    if (this.updateCheckBusy) return;
    this.updateCheckBusy = true;
    this.updateCheckError = null;
    try {
      const result = await api.checkForUpdate();
      this.updateCheck = result;
      if (result.available) this.updatePrompt = result;
    } catch {
      // Startup checks stay quiet; Settings has the manual check with errors.
    } finally {
      this.updateCheckBusy = false;
    }
  }

  dismissUpdatePrompt() {
    this.updatePrompt = null;
  }

  async saveCredentials(provider: string, identifier: string, secret: string) {
    await api.setProviderCredentials(provider, identifier, secret);
    await this.refreshCredentialStatus();
    this.enforceVisibilityGate();
  }

  async clearCredentials(provider: string) {
    await api.clearProviderCredentials(provider);
    await this.refreshCredentialStatus();
    this.enforceVisibilityGate();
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
    if (!this.isProviderVisibleById(item.provider)) return;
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
    this.allSourcesKey = "";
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
    d.partialError = null;
    d.sourceStates = {};
    d.searched = false;
  }

  async setProvider(id: string) {
    if (id !== ALL_SOURCES_ID && !this.isProviderVisibleById(id)) return;
    this.resetDiscover(id);
    if (id === "wallhaven") await this.search(true);
  }

  async chooseProvider(id: string) {
    if (id !== ALL_SOURCES_ID && !this.isProviderVisibleById(id)) return;
    const text = this.discover.text;
    this.resetDiscover(id);
    this.discover.text = text;
    if (id === ALL_SOURCES_ID) {
      if (text.trim()) await this.search(true);
      return;
    }
    if (id === "wallhaven" || text.trim()) await this.search(true);
  }

  async search(reset = true) {
    const d = this.discover;
    const providerId = d.providerId;
    if (providerId === ALL_SOURCES_ID) {
      await this.searchAll(reset);
      return;
    }
    if (!this.isProviderVisibleById(providerId)) return;
    const token = ++this.discoverToken;
    this.allSourcesKey = "";
    const nextPage = reset ? 1 : d.page + 1;
    if (reset) {
      d.page = 1;
      d.results = [];
      d.sourceStates = {};
      d.partialError = null;
      d.total = null;
      d.searched = false;
      d.hasMore = false;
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

  async searchAll(reset: boolean) {
    const d = this.discover;
    if (reset && d.text.trim() === "") {
      this.resetDiscover(ALL_SOURCES_ID);
      return;
    }
    const token = ++this.discoverToken;
    const snapshot = this.visibleProviders;
    const visibleIds = snapshot.map((provider) => provider.id);
    const allSupport = (filter: string) =>
      snapshot.length === 0 || snapshot.every((provider) => provider.filters.includes(filter));
    const aspect = allSupport("aspect") ? d.aspect : "any";
    const sort = allSupport("sort") ? d.sort : "relevance";
    const previousStates = d.sourceStates;
    const requests = snapshot
      .map((provider) => {
        if (reset) return { provider, page: 1 };
        const state = previousStates[provider.id];
        if (!state || !state.hasMore) return null;
        return { provider, page: state.page + 1 };
      })
      .filter((request): request is { provider: ProviderInfo; page: number } => request !== null);
    this.allSourcesKey = visibleIds.join(",");
    if (reset) {
      d.page = 1;
      d.results = [];
      d.sourceStates = {};
      d.error = null;
      d.partialError = null;
      d.searched = false;
      d.hasMore = false;
      d.total = null;
      d.loading = true;
      d.loadingMore = false;
    } else {
      d.loadingMore = true;
    }
    if (requests.length === 0) {
      if (token === this.discoverToken) {
        d.loading = false;
        d.loadingMore = false;
        if (snapshot.length === 0) {
          d.error = "No sources are available.";
          d.partialError = null;
        } else if (reset) {
          d.error = null;
          d.partialError = null;
          d.hasMore = false;
          d.total = null;
          d.searched = true;
        }
      }
      return;
    }
    if (!reset) d.error = null;
    try {
      const settled = await Promise.allSettled(
        requests.map(async ({ provider, page }) =>
          api.searchRemote(provider.id, {
            text: d.text,
            page,
            minWidth: d.minWidth,
            aspect,
            sort,
          }),
        ),
      );
      if (token !== this.discoverToken) return;
      const nameOf = (provider: ProviderInfo) => provider.name || providerLabel(provider.id);
      const nextStates: Record<string, SourceState> = reset ? {} : { ...previousStates };
      const successes: { provider: ProviderInfo; page: SearchPage }[] = [];
      const failures: { provider: ProviderInfo; error: string }[] = [];
      requests.forEach((request, index) => {
        const outcome = settled[index];
        const previous = reset ? undefined : previousStates[request.provider.id];
        if (outcome.status === "fulfilled") {
          nextStates[request.provider.id] = {
            page: outcome.value.page,
            hasMore: outcome.value.hasMore,
            error: null,
            total: outcome.value.total,
          };
          successes.push({ provider: request.provider, page: outcome.value });
        } else {
          const error = String(outcome.reason);
          nextStates[request.provider.id] = {
            page: previous?.page ?? 0,
            hasMore: previous?.hasMore ?? false,
            error,
            total: previous?.total ?? null,
          };
          failures.push({ provider: request.provider, error });
        }
      });
      d.sourceStates = nextStates;
      const failureSummary = failures
        .map((failure) => `${nameOf(failure.provider)} — ${failure.error}`)
        .join("; ");
      if (successes.length > 0) {
        const incoming = interleave(successes.map((success) => success.page.items));
        const known = new Set(
          reset ? [] : d.results.map((item) => remoteKey(item.provider, item.remoteId)),
        );
        const merged = reset ? [] : [...d.results];
        for (const item of incoming) {
          const key = remoteKey(item.provider, item.remoteId);
          if (known.has(key)) continue;
          known.add(key);
          merged.push(item);
        }
        d.results = merged;
        d.page = Math.max(1, ...successes.map((success) => success.page.page));
        d.hasMore = visibleIds.some((id) => nextStates[id]?.hasMore === true);
        const totals = Object.values(nextStates)
          .map((state) => state.total)
          .filter((total): total is number => total !== null);
        d.total = totals.length > 0 ? totals.reduce((sum, total) => sum + total, 0) : null;
        d.searched = true;
        d.error = null;
        d.partialError = failures.length > 0 ? `Some sources failed: ${failureSummary}` : null;
      } else {
        d.partialError = null;
        if (reset || d.results.length === 0) {
          if (reset) d.results = [];
          d.page = reset ? 1 : d.page;
          d.hasMore = false;
          d.total = reset ? null : d.total;
          d.error = failureSummary;
        } else {
          d.error = null;
          d.partialError = `Some sources failed: ${failureSummary}`;
        }
      }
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
    this.discover.providerId = ALL_SOURCES_ID;
    this.discover.text = query.text;
    this.discover.page = query.page;
    this.discover.minWidth = query.minWidth;
    this.discover.aspect = query.aspect;
    this.discover.sort = query.sort;
    this.route = { view: "discover" };
    await this.search(true);
  }

  async startDownload(item: RemoteWallpaper) {
    if (!this.isProviderVisibleById(item.provider)) return;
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
