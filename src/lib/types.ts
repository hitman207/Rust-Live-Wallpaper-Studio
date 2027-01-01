export type WallpaperKind = "image" | "live";
export type Origin =
  | "local"
  | "wallhaven"
  | "wikimedia"
  | "nasa"
  | "cleveland"
  | "unsplash"
  | "pixabay"
  | "danbooru"
  | "e621"
  | "yandere"
  | "gelbooru"
  | "rule34";
export type Appearance =
  | "darkroom"
  | "moodboard"
  | "moodboard-dark"
  | "midnight"
  | "sage"
  | "blush";
export type Accent = "terracotta" | "amber" | "forest" | "ocean" | "plum" | "rose";
export type Layout = "moodboard" | "sidebar";
export type LibraryFilter = "all" | "local" | "downloaded" | "favorites" | "live";
export type AspectFilter = "any" | "16x9" | "16x10" | "21x9";
export type SortOrder = "relevance" | "latest" | "popular";
export type DownloadState = "queued" | "downloading" | "done" | "failed";
export type LivePhase =
  | "idle"
  | "starting"
  | "playing"
  | "paused_fullscreen"
  | "paused_battery"
  | "paused_user"
  | "error";
export type DesktopMode = "none" | "static" | "live";

export type Route = {
  view: "discover" | "library" | "favorites" | "live" | "auto" | "settings";
};

export interface Wallpaper {
  id: string;
  kind: WallpaperKind;
  title: string;
  path: string;
  thumbPath: string | null;
  fileName: string;
  format: string;
  fileSize: number;
  width: number | null;
  height: number | null;
  durationMs: number | null;
  favorite: boolean;
  origin: Origin;
  accentColor: string | null;
  sourceId: string | null;
  sourceUrl: string | null;
  author: string | null;
  license: string | null;
  licenseUrl: string | null;
  creditText: string | null;
  addedAt: number;
}

export interface RemoteWallpaper {
  provider: string;
  remoteId: string;
  title: string;
  thumbUrl: string;
  fullUrl: string;
  width: number | null;
  height: number | null;
  fileSize: number | null;
  format: string;
  sourceUrl: string;
  author: string | null;
  license: string | null;
  licenseUrl: string | null;
  creditText: string | null;
}

export interface SearchQuery {
  text: string;
  page: number;
  minWidth: number | null;
  aspect: AspectFilter;
  sort: SortOrder;
}

export interface SearchPage {
  items: RemoteWallpaper[];
  page: number;
  hasMore: boolean;
  total: number | null;
}

export interface ProviderInfo {
  id: string;
  name: string;
  staticOnly: boolean;
  filters: string[];
  requiresCredentials: boolean;
}

export interface CredentialStatus {
  provider: string;
  configured: boolean;
}

export interface ImportSkip {
  path: string;
  reason: string;
}

export interface ImportReport {
  imported: Wallpaper[];
  skipped: ImportSkip[];
}

export interface DownloadEvent {
  taskId: string;
  provider: string;
  remoteId: string;
  title: string;
  received: number;
  total: number | null;
  state: DownloadState;
  error: string | null;
  wallpaperId: string | null;
}

export interface LibraryCounts {
  all: number;
  local: number;
  downloaded: number;
  favorites: number;
  live: number;
}

export interface Settings {
  appearance: Appearance;
  accent: Accent | null;
  layout: Layout;
  pauseOnFullscreen: boolean;
  pauseOnBattery: boolean;
  nsfwEnabled: boolean;
  launchOnStartup: boolean;
}

export interface LiveStatus {
  phase: LivePhase;
  wallpaperId: string | null;
  title: string | null;
  message: string | null;
}

export interface DesktopState {
  mode: DesktopMode;
  staticWallpaperId: string | null;
  live: LiveStatus;
}

export type AutoRotationSource = "favorites" | "selected";

export interface AutoRotationState {
  enabled: boolean;
  intervalHours: number;
  source: AutoRotationSource;
  selectedIds: string[];
  nextChangeAt: number | null;
  lastChangedAt: number | null;
}

export type AutoRotationConfig = Pick<
  AutoRotationState,
  "enabled" | "intervalHours" | "source" | "selectedIds"
>;

export interface AppInfo {
  version: string;
  libraryRoot: string;
  dbPath: string;
}

export interface UpdateCheck {
  currentVersion: string;
  latestVersion: string;
  available: boolean;
  url: string;
  publishedAt: string | null;
  notes: string | null;
}

export interface Toast {
  id: number;
  message: string;
  kind: "info" | "success" | "error";
}

export interface ConfirmState {
  id: string;
  title: string;
}
