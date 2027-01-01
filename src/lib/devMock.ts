// Dev-only in-browser Tauri IPC mock so `npm run dev` is usable outside the
// desktop shell for UI testing. Never loaded inside Tauri or production builds.

import { DEFAULT_AUTO_ROTATION } from "./autoRotation";
import { isAccent, isAppearance, isLayout } from "./themes";
import type { Accent, Appearance, AutoRotationConfig, AutoRotationState, Layout } from "./types";

type MockCredential = { identifier: string; secret: string };
type MockSettings = {
  appearance: Appearance;
  accent: Accent | null;
  layout: Layout;
  pauseOnFullscreen: boolean;
  pauseOnBattery: boolean;
  nsfwEnabled: boolean;
  launchOnStartup: boolean;
};

const PROVIDERS = [
  { id: "wallhaven", name: "Wallhaven", staticOnly: true, filters: ["minWidth", "aspect", "sort"], requiresCredentials: false },
  { id: "wikimedia", name: "Wikimedia Commons", staticOnly: true, filters: ["minWidth"], requiresCredentials: false },
  { id: "nasa", name: "NASA Image Library", staticOnly: true, filters: ["minWidth"], requiresCredentials: false },
  { id: "cleveland", name: "Cleveland Museum of Art", staticOnly: true, filters: ["minWidth"], requiresCredentials: false },
  { id: "unsplash", name: "Unsplash", staticOnly: true, filters: ["minWidth", "sort"], requiresCredentials: true },
  { id: "pixabay", name: "Pixabay", staticOnly: true, filters: ["minWidth", "sort"], requiresCredentials: true },
  { id: "danbooru", name: "Danbooru", staticOnly: true, filters: ["nsfw", "minWidth", "sort"], requiresCredentials: true },
  { id: "e621", name: "e621", staticOnly: true, filters: ["nsfw", "minWidth", "sort"], requiresCredentials: true },
  { id: "yandere", name: "yande.re", staticOnly: true, filters: ["nsfw", "minWidth", "sort"], requiresCredentials: true },
  { id: "gelbooru", name: "Gelbooru", staticOnly: true, filters: ["nsfw", "minWidth", "sort"], requiresCredentials: true },
  { id: "rule34", name: "Rule34", staticOnly: true, filters: ["nsfw", "minWidth", "sort"], requiresCredentials: true },
];

const CRED_KEY = "ws-dev-credentials";
const SETTINGS_KEY = "ws-dev-settings";
const PAGE_SIZE = 6;
const TOTAL_PER_PROVIDER = 15;
const DEV_LIVE_VIDEOS = [
  new URL("../../dev-assets/demo-live-1.webm", import.meta.url).href,
  new URL("../../dev-assets/demo-live-2.webm", import.meta.url).href,
  new URL("../../dev-assets/demo-live-3.webm", import.meta.url).href,
];

const HUE: Record<string, number> = {
  wallhaven: 205,
  wikimedia: 145,
  nasa: 225,
  cleveland: 35,
  unsplash: 265,
  pixabay: 175,
  danbooru: 330,
  e621: 15,
  yandere: 350,
  gelbooru: 300,
  rule34: 285,
};

const callbacks = new Map<number, (payload: unknown) => void>();
let nextCallback = 1;
let settings: MockSettings = loadSettings();
let credentials: Record<string, MockCredential> = loadCredentials();
let library: Record<string, unknown>[] = seedLibrary();
let desktop: { mode: "none" | "static"; staticWallpaperId: string | null } = {
  mode: "none",
  staticWallpaperId: null,
};
let autoRotation: AutoRotationState = {
  ...DEFAULT_AUTO_ROTATION,
  selectedIds: [...DEFAULT_AUTO_ROTATION.selectedIds],
};

function loadSettings(): MockSettings {
  try {
    const saved = JSON.parse(localStorage.getItem(SETTINGS_KEY) ?? "null");
    if (saved && typeof saved === "object") {
      return {
        appearance: isAppearance(saved.appearance) ? saved.appearance : "darkroom",
        accent: isAccent(saved.accent) ? saved.accent : null,
        layout: isLayout(saved.layout) ? saved.layout : "moodboard",
        pauseOnFullscreen: saved.pauseOnFullscreen ?? true,
        pauseOnBattery: saved.pauseOnBattery ?? false,
        nsfwEnabled: saved.nsfwEnabled ?? false,
        launchOnStartup: saved.launchOnStartup ?? false,
      };
    }
  } catch {
    // ignore broken local storage
  }
  return {
    appearance: "darkroom",
    accent: null,
    layout: "moodboard",
    pauseOnFullscreen: true,
    pauseOnBattery: false,
    nsfwEnabled: false,
    launchOnStartup: false,
  };
}

function loadCredentials(): Record<string, MockCredential> {
  try {
    return JSON.parse(localStorage.getItem(CRED_KEY) ?? "{}") ?? {};
  } catch {
    return {};
  }
}

function persistCredentials() {
  localStorage.setItem(CRED_KEY, JSON.stringify(credentials));
}

function escapeXml(value: string): string {
  return value.replace(/[<>&"']/g, (char) => `&#${char.charCodeAt(0)};`);
}

function mockThumb(provider: string, title: string, seed: number): string {
  const hue = ((HUE[provider] ?? 210) + seed * 17) % 360;
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="640" height="400"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop stop-color="hsl(${hue} 42% 34%)"/><stop offset="1" stop-color="hsl(${(hue + 60) % 360} 46% 14%)"/></linearGradient></defs><rect width="640" height="400" fill="url(#g)"/><circle cx="${110 + seed * 90}" cy="${120 + (seed % 3) * 35}" r="82" fill="hsla(${(hue + 170) % 360} 55% 60% / 0.35)"/><text x="28" y="360" fill="#f5f1e8" font-family="sans-serif" font-size="26" font-weight="600">${escapeXml(provider)}</text><text x="28" y="388" fill="#d0c7b8" font-family="sans-serif" font-size="14">${escapeXml(title)}</text></svg>`;
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

function seedLibrary(): Record<string, unknown>[] {
  const now = Date.now();
  const entry = (
    id: string,
    title: string,
    kind: "image" | "live",
    format: string,
    path: string,
    thumbPath: string | null,
    origin: string,
    accentColor: string,
    durationMs: number | null = null,
  ) => ({
    id,
    kind,
    title,
    path,
    thumbPath,
    fileName: `${id}.${format}`,
    format,
    fileSize: 240_000,
    width: 1920,
    height: 1200,
    durationMs,
    favorite: false,
    origin,
    accentColor,
    sourceId: null,
    sourceUrl: null,
    author: null,
    license: null,
    licenseUrl: null,
    creditText: null,
    addedAt: now,
  });
  const live = ["Aurora Drift", "Emerald Tide", "Rose Quartz"].map((title, index) =>
    entry(
      `demo-live-${index + 1}`,
      title,
      "live",
      "webm",
      DEV_LIVE_VIDEOS[index],
      null,
      "local",
      ["#e6b450", "#7ad1a7", "#ef7fa8"][index],
      2000,
    ),
  );
  const staticLocal = ["Golden Hour", "Forest Path"].map((title, index) => {
    const thumb = mockThumb("local", title, index + 1);
    return entry(`demo-local-${index + 1}`, title, "image", "png", thumb, thumb, "local", "#b4552d");
  });
  const downloaded = ["Alpine Lake", "Night City"].map((title, index) => {
    const id = `demo-downloaded-${index + 1}`;
    const thumb = mockThumb("wallhaven", title, index + 4);
    return {
      ...entry(id, title, "image", "jpg", thumb, thumb, "wallhaven", "#4c6fa8"),
      sourceId: id,
      sourceUrl: "https://example.com/demo",
      author: "Demo Contributor",
      license: "Demo license",
      creditText: "Wallhaven · browser demo",
    };
  });
  return [...live, ...staticLocal, ...downloaded];
}

function wait(ms: number) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

const idleLive = () => ({ phase: "idle", wallpaperId: null, title: null, message: null });

async function searchRemote(providerId: string, query: { text: string; page: number; minWidth: number | null }) {
  const provider = PROVIDERS.find((item) => item.id === providerId);
  if (!provider) throw "Unknown provider";
  if (provider.filters.includes("nsfw") && !settings.nsfwEnabled) {
    throw "NSFW sources are disabled. Enable them in Settings (18+ only).";
  }
  if (provider.requiresCredentials && !credentials[providerId]?.secret) {
    throw "This source needs an API key. Add one in Settings to enable it.";
  }
  await wait(120 + (providerId.length % 4) * 30);
  const text = query.text.trim();
  if (text.toLowerCase().includes("simulate-failure") && providerId === "pixabay") {
    throw "Pixabay is temporarily unavailable. Try again later.";
  }
  const page = Math.max(1, query.page || 1);
  const start = (page - 1) * PAGE_SIZE;
  const label = provider.name;
  const items = Array.from({ length: Math.max(0, Math.min(PAGE_SIZE, TOTAL_PER_PROVIDER - start)) }, (_, offset) => {
    const index = start + offset + 1;
    const title = `${text || "Popular"} · ${label} #${index}`;
    const thumb = mockThumb(providerId, title, index);
    const format = "jpg";
    return {
      provider: providerId,
      remoteId: `${providerId}-${page}-${index}`,
      title,
      thumbUrl: thumb,
      fullUrl: thumb,
      width: 1920 + ((index * 160) % 1600),
      height: 1080 + ((index * 90) % 900),
      fileSize: 900_000 + index * 48_000,
      format,
      sourceUrl: `https://example.com/${providerId}/${index}`,
      author: `${label} Contributor`,
      license: provider.filters.includes("nsfw") ? "18+ demo" : providerId === "nasa" ? "Public Domain (NASA)" : providerId === "cleveland" ? "CC0" : "Demo license",
      licenseUrl: null,
      creditText: `${label} · browser demo`,
    };
  });
  return {
    items,
    page,
    hasMore: start + PAGE_SIZE < TOTAL_PER_PROVIDER,
    total: TOTAL_PER_PROVIDER,
  };
}

function requireCredentialFields(providerId: string, identifier: string, secret: string) {
  if (providerId === "wallhaven" || providerId === "unsplash" || providerId === "pixabay") {
    if (!secret.trim()) throw "API key is required.";
    return { identifier: "", secret: secret.trim() };
  }
  if (!identifier.trim()) {
    throw providerId === "gelbooru" || providerId === "rule34" ? "User ID is required." : "Username is required.";
  }
  if (!secret.trim()) throw "API key is required.";
  if ((providerId === "gelbooru" || providerId === "rule34") && !/^\d+$/.test(identifier.trim())) {
    throw "User ID must be numeric.";
  }
  return { identifier: identifier.trim(), secret: secret.trim() };
}

async function invoke(cmd: string, args: Record<string, unknown> = {}): Promise<unknown> {
  switch (cmd) {
    case "plugin:event|listen":
      return Number(args.handler);
    case "plugin:event|unlisten":
      return null;
    case "get_app_info":
      return {
        version: "0.1.0 (browser demo)",
        libraryRoot: "Browser demo (in-memory library)",
        dbPath: "Browser demo (localStorage settings & credentials)",
      };
    case "get_providers":
      return PROVIDERS;
    case "check_for_update": {
      await wait(350);
      return {
        currentVersion: "0.1.0 (browser demo)",
        latestVersion: "0.5.0",
        available: true,
        url: "https://github.com/hitman207/Rust-Live-Wallpaper-Studio/releases/tag/v0.5.0",
        publishedAt: "2027-01-05T12:00:00Z",
        notes: "## Wallpaper Studio v0.5.0\n\n### Features\n- **Check for updates** button in Settings → About\n- Faster library scanning\n\n### Fixes\n- Live wallpaper playback on multi-monitor setups",
      };
    }
    case "get_settings":
      return settings;
    case "update_settings":
      settings = args.settings as MockSettings;
      localStorage.setItem(SETTINGS_KEY, JSON.stringify(settings));
      return settings;
    case "get_credential_status":
      return PROVIDERS.filter((provider) => provider.requiresCredentials || provider.id === "wallhaven").map((provider) => ({
        provider: provider.id,
        configured: Boolean(credentials[provider.id]?.secret),
      }));
    case "set_provider_credentials": {
      const provider = String(args.provider ?? "");
      if (!PROVIDERS.some((item) => item.id === provider)) throw "Unsupported credential provider.";
      credentials[provider] = requireCredentialFields(
        provider,
        String(args.identifier ?? ""),
        String(args.secret ?? ""),
      );
      persistCredentials();
      return null;
    }
    case "clear_provider_credentials": {
      const provider = String(args.provider ?? "");
      if (!PROVIDERS.some((item) => item.id === provider)) throw "Unsupported credential provider.";
      delete credentials[provider];
      persistCredentials();
      return null;
    }
    case "search_remote":
      return searchRemote(String(args.provider ?? ""), (args.query ?? {}) as { text: string; page: number; minWidth: number | null });
    case "download_remote": {
      const item = args.item as Record<string, unknown>;
      const id = crypto.randomUUID();
      const wallpaper = {
        id,
        kind: "image",
        title: item.title,
        path: item.fullUrl,
        thumbPath: item.thumbUrl,
        fileName: `${item.remoteId}.${item.format}`,
        format: item.format,
        fileSize: item.fileSize,
        width: item.width,
        height: item.height,
        durationMs: null,
        favorite: false,
        origin: item.provider,
        accentColor: null,
        sourceId: item.remoteId,
        sourceUrl: item.sourceUrl,
        author: item.author,
        license: item.license,
        licenseUrl: item.licenseUrl,
        creditText: item.creditText,
        addedAt: Date.now(),
      };
      library = [wallpaper, ...library];
      const handlerId = handlerCallbackIds.get("library-changed");
      if (handlerId !== undefined) {
        setTimeout(() => {
          callbacks.get(handlerId)?.({ event: "library-changed", id: handlerId, payload: null });
        }, 0);
      }
      return wallpaper;
    }
    case "list_library":
      return library;
    case "get_library_counts":
      return {
        all: library.length,
        local: library.filter((item) => item.origin === "local").length,
        downloaded: library.filter((item) => item.origin !== "local").length,
        favorites: library.filter((item) => item.favorite).length,
        live: library.filter((item) => item.kind === "live").length,
      };
    case "set_favorite": {
      const id = String(args.id ?? "");
      const item = library.find((entry) => entry.id === id);
      if (item) item.favorite = Boolean(args.favorite);
      return item ?? null;
    }
    case "remove_wallpaper":
      library = library.filter((entry) => entry.id !== String(args.id ?? ""));
      return null;
    case "pick_import_files":
    case "import_files":
      return cmd === "pick_import_files" ? [] : { imported: [], skipped: [] };
    case "open_external":
      window.open(String(args.url ?? ""), "_blank", "noopener,noreferrer");
      return null;
    case "open_library_folder":
    case "reveal_wallpaper":
      return null;
    case "set_static_wallpaper":
      desktop = { mode: "static", staticWallpaperId: String(args.id ?? "") };
      return { ...desktop, live: idleLive() };
    case "get_desktop_state":
      return { ...desktop, live: idleLive() };
    case "get_auto_rotation":
      return { ...autoRotation, selectedIds: [...autoRotation.selectedIds] };
    case "set_auto_rotation": {
      const config = args.config as AutoRotationConfig;
      if (![1, 6, 12, 24, 72, 168].includes(config.intervalHours)) {
        throw "Unsupported interval";
      }
      const selectedIds = Array.from(new Set(config.selectedIds ?? []));
      let nextChangeAt: number | null = null;
      if (config.enabled) {
        const pool = library.filter(
          (item) =>
            item.kind === "image" &&
            (config.source === "favorites"
              ? item.favorite === true
              : selectedIds.includes(String(item.id))),
        );
        if (pool.length === 0) {
          throw config.source === "favorites"
            ? "Star at least one static wallpaper to rotate from favorites."
            : "Select at least one static wallpaper to rotate.";
        }
        nextChangeAt = Date.now() + config.intervalHours * 3_600_000;
      }
      autoRotation = {
        enabled: config.enabled,
        intervalHours: config.intervalHours,
        source: config.source,
        selectedIds,
        nextChangeAt,
        lastChangedAt: autoRotation.lastChangedAt,
      };
      return { ...autoRotation, selectedIds: [...autoRotation.selectedIds] };
    }
    case "set_live_wallpaper":
      return { phase: "playing", wallpaperId: String(args.id ?? ""), title: "Live wallpaper", message: null };
    case "pause_live":
      return { phase: args.paused ? "paused_user" : "playing", wallpaperId: null, title: "Live wallpaper", message: null };
    case "stop_live":
      return idleLive();
    default:
      return null;
  }
}

// Event handlers are registered via transformCallback; remember callback ids so
// the mock can notify listeners after a download.
const handlerCallbackIds = new Map<string, number>();

export function installDevMock() {
  const internals = {
    metadata: {
      currentWindow: { label: "main" },
      currentWebview: { label: "main" },
    },
    plugins: {
      path: { sep: "\\", delimiter: ";" },
    },
    invoke: (cmd: string, args?: Record<string, unknown>) => {
      if (cmd === "plugin:event|listen" && args?.event) {
        handlerCallbackIds.set(String(args.event), Number(args.handler));
      }
      return invoke(cmd, args);
    },
    transformCallback: (callback: (payload: unknown) => void) => {
      const id = nextCallback++;
      callbacks.set(id, callback);
      return id;
    },
    unregisterCallback: (id: number) => {
      callbacks.delete(id);
    },
    convertFileSrc: (path: string) => path,
  };
  const target = window as unknown as Record<string, unknown>;
  target.__TAURI_INTERNALS__ = internals;
  target.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
  console.info("[Wallpaper Studio] Browser demo mock installed (Tauri IPC is simulated).");
}
