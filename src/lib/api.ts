import { invoke, convertFileSrc } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppInfo,
  AutoRotationConfig,
  AutoRotationState,
  CredentialStatus,
  DesktopState,
  DownloadEvent,
  ImportReport,
  LibraryCounts,
  LibraryFilter,
  LiveStatus,
  ProviderInfo,
  RemoteWallpaper,
  SearchPage,
  SearchQuery,
  Settings,
  UpdateCheck,
  Wallpaper,
} from "./types";

export const api = {
  getAppInfo: () => invoke<AppInfo>("get_app_info"),
  getProviders: () => invoke<ProviderInfo[]>("get_providers"),
  searchRemote: (provider: string, query: SearchQuery) =>
    invoke<SearchPage>("search_remote", { provider, query }),
  downloadRemote: (item: RemoteWallpaper) => invoke<Wallpaper>("download_remote", { item }),
  pickImportFiles: () => invoke<string[]>("pick_import_files"),
  importFiles: (paths: string[]) => invoke<ImportReport>("import_files", { paths }),
  listLibrary: (filter: LibraryFilter, search: string | null) =>
    invoke<Wallpaper[]>("list_library", { filter, search }),
  getLibraryCounts: () => invoke<LibraryCounts>("get_library_counts"),
  setFavorite: (id: string, favorite: boolean) =>
    invoke<Wallpaper>("set_favorite", { id, favorite }),
  removeWallpaper: (id: string) => invoke<void>("remove_wallpaper", { id }),
  revealWallpaper: (id: string) => invoke<void>("reveal_wallpaper", { id }),
  openLibraryFolder: () => invoke<void>("open_library_folder"),
  openExternal: (url: string) => invoke<void>("open_external", { url }),
  setStaticWallpaper: (id: string) => invoke<DesktopState>("set_static_wallpaper", { id }),
  setLiveWallpaper: (id: string) => invoke<LiveStatus>("set_live_wallpaper", { id }),
  pauseLive: (paused: boolean) => invoke<LiveStatus>("pause_live", { paused }),
  stopLive: () => invoke<LiveStatus>("stop_live"),
  getDesktopState: () => invoke<DesktopState>("get_desktop_state"),
  getSettings: () => invoke<Settings>("get_settings"),
  updateSettings: (settings: Settings) => invoke<Settings>("update_settings", { settings }),
  getCredentialStatus: () => invoke<CredentialStatus[]>("get_credential_status"),
  setProviderCredentials: (provider: string, identifier: string, secret: string) =>
    invoke<void>("set_provider_credentials", { provider, identifier, secret }),
  clearProviderCredentials: (provider: string) =>
    invoke<void>("clear_provider_credentials", { provider }),
  getAutoRotation: () => invoke<AutoRotationState>("get_auto_rotation"),
  setAutoRotation: (config: AutoRotationConfig) =>
    invoke<AutoRotationState>("set_auto_rotation", { config }),
  checkForUpdate: () => invoke<UpdateCheck>("check_for_update"),
};

export const events = {
  onLibraryChanged: (handler: () => void): Promise<UnlistenFn> =>
    listen("library-changed", () => handler()),
  onDownloadProgress: (handler: (event: DownloadEvent) => void): Promise<UnlistenFn> =>
    listen<DownloadEvent>("download-progress", (e) => handler(e.payload)),
  onLiveStatus: (handler: (event: LiveStatus) => void): Promise<UnlistenFn> =>
    listen<LiveStatus>("live-status", (e) => handler(e.payload)),
  onDesktopChanged: (handler: (event: DesktopState) => void): Promise<UnlistenFn> =>
    listen<DesktopState>("desktop-changed", (e) => handler(e.payload)),
  onSettingsChanged: (handler: (event: Settings) => void): Promise<UnlistenFn> =>
    listen<Settings>("settings-changed", (e) => handler(e.payload)),
  onAutoRotationChanged: (handler: (state: AutoRotationState) => void): Promise<UnlistenFn> =>
    listen<AutoRotationState>("auto-rotation-changed", (e) => handler(e.payload)),
};

export const fileUrl = (path: string): string => convertFileSrc(path);

export const remoteKey = (provider: string, remoteId: string): string =>
  `${provider}:${remoteId}`;
