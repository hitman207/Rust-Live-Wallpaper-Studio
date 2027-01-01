# Rust-Live-Wallpaper-Studio

A Windows desktop wallpaper app built with **Rust**, **Tauri 2**, and **Svelte 5**. It plays animated (live) video wallpapers behind your desktop icons, manages a local library of static images, finds new wallpapers online, and lives in the system tray when you want it out of the way.

> The app's display name is **Wallpaper Studio**; the packaged executable is `Wallpaper Studio.exe`.

![Wallpaper Studio Discover home](assets/screenshots/discover-home.png)

![Wallpaper Studio search results](assets/screenshots/discover-search.png)

---

## What it does

### Live wallpapers
- Play **MP4, WebM, and GIF** wallpapers as a muted, looping video behind your desktop icons.
- Video playback runs in a dedicated Rust sidecar (`wallpaper-live-host.exe`) using a WebView2 composition surface attached to the Windows desktop, so desktop icons and right-click still work.
- Automatic pause policies: pause when a **fullscreen app** is in front, when running on **battery**, or manually from the tray/inspector.
- Live playback status is reported back to the app (`starting`, `playing`, `paused`, `error`) over a named pipe.

### Static wallpapers
- Apply **JPG, PNG, WebP, and BMP** images to the desktop with one click.
- Remembers your original wallpaper so you can always revert to it.

### Discover & download
- Search **Wallhaven** and **Wikimedia Commons** with text queries, minimum resolution, aspect ratio, sorting, and paginated results.
- Preview remote wallpapers before downloading, then save them into your local library with source, author, license, and credit metadata.
- Downloads are validated (HTTPS, allowed hosts, image content, size limits) and deduplicated by SHA-256 hash.

### Library & browsing
- Local **SQLite** library with filters for All, Local, Downloaded, Favorites, and Live, plus title search and newest-first sorting.
- Six colour themes (**Darkroom**, **Moodboard**, **Moodboard Dark**, **Midnight**, **Sage**, **Blush**) with six accent colours, and two switchable UI layouts (top-navigation mosaic default, or classic sidebar) that every theme uses.
- **Single-click** a wallpaper to show its details in the right-side inspector; **double-click** to open the full-screen preview; or use the **Open full preview** button in the inspector.
- Generated JPEG thumbnails and accent colors, favorites, metadata display, "Reveal in Explorer", and remove.
- Import your own files via the file picker.

### Wallpaper rotation
- Dedicated **Wallpaper rotation** tab that changes your desktop wallpaper automatically on a schedule.
- Rotate either your **Favorites** or a hand-picked **Selected wallpapers** set (static images only; NSFW-origin items follow the 18+ setting).
- Interval presets: every **hour**, **6 hours**, **12 hours**, **day**, **3 days**, or **week**, with a live countdown to the next change and the time of the last change.
- Rotation runs in the background (including while the app is hidden to the tray) and its schedule persists across restarts.

### Updates
- **Check for updates** button in **Settings → About** compares the running version with the latest GitHub release and reports whether you're up to date or a newer version is available.
- Opens the GitHub release page in your browser to download the installer manually — no automatic download or install.
- On launch, the app checks quietly in the background and shows a small update notice when a newer release is available; failed startup checks stay silent.
- Installers are unsigned, so Windows SmartScreen may warn on first download.

### Rotation & tray
- Cycle through wallpapers with **Next**, **Previous**, and **Restore original wallpaper** from the tray or status bar.
- Right-click tray menu: **Open Wallpaper Studio**, wallpaper controls (**Next**, **Previous**, **Restore original**), live controls (**Pause/Resume**, **Stop**), and **Quit Wallpaper Studio**.
- **Double-click** the tray icon to open or focus the app.
- Closing the main window hides it to the tray instead of exiting, so your wallpaper keeps running in the background.
- A Desktop shortcut (`Wallpaper Studio.lnk`) is created automatically on first launch.
- Optional **Start automatically when the computer starts** toggle in Settings registers the app in Windows startup and launches it hidden in the tray at sign-in.

---

## How it is built

| Layer | Technology | Location |
|---|---|---|
| UI | Svelte 5 + TypeScript + Vite | `src/` |
| App core | Rust, Tauri 2, SQLite (`rusqlite`), `image`, `reqwest` | `src-tauri/` |
| Live wallpaper host | Rust, Win32, WebView2 composition, Tokio named pipe | `crates/live-host/` |
| Bundled sidecar | `wallpaper-live-host-x86_64-pc-windows-msvc.exe` | `src-tauri/binaries/` |

The Tauri core exposes IPC commands to the frontend, stores wallpaper records and settings in SQLite, and launches the live-host sidecar with a named pipe for `pause`, `resume`, `policy`, and `stop` commands. The live host renders the video in a child window attached to the Windows desktop composition tree (`Progman` / `WorkerW`) and monitors fullscreen apps, battery state, desktop lock, and parent process exit.

---

## Requirements

- **Windows 10/11** (x64) — live wallpapers and desktop attachment are Windows-specific.
- **Microsoft Edge WebView2 Runtime** (preinstalled on modern Windows; required by both Tauri and the live host).
- **Node.js 20+** and npm.
- **Rust toolchain** (stable, via [rustup](https://rustup.rs/)) and Visual Studio Build Tools with the "Desktop development with C++" workload.
- **PowerShell** (for the local install script).

---

## Development

```powershell
npm install
npm run build:live-host:debug   # builds and copies the live-host sidecar
npm run tauri dev               # starts Vite + the Tauri desktop app
```

The live host can also be tested on its own in a centered window:

```powershell
.\crates\live-host\target\debug\wallpaper-live-host.exe --windowed --file "C:\path\to\clip.mp4"
```

`WALLPAPER_STUDIO_LIVE_WINDOWED=1` makes the app launch the host in windowed mode for debugging.

---

## Production build & local install

Build the live-host sidecar **before** the Tauri app, then run the install script:

```powershell
npm run build:live-host
npm run app:build
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/install-release.ps1
```

`npm run app:build` runs `tauri build`, which enables the `custom-protocol` Cargo feature required for bundled frontend assets, and produces:

- `src-tauri/target/release/wallpaper-studio.exe`
- `src-tauri/binaries/wallpaper-live-host-x86_64-pc-windows-msvc.exe`
- an NSIS installer bundle

`scripts/install-release.ps1` copies the app exe and sidecar into `%LOCALAPPDATA%\Wallpaper Studio\app` and recreates the Desktop shortcut.

> **Do not use plain `cargo build --release` for the production app.** It omits `custom-protocol`, so the resulting binary tries to load `http://localhost:1420` and fails with "localhost refused to connect" when the dev server is not running. See `docs/build-notes.md` for details.

---

## Tests and checks

```powershell
# Frontend
npm run check        # svelte-check (0 errors / 0 warnings)
npm test             # Vitest unit tests
npm run build        # Vite production bundle

# Rust
cargo test --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path crates/live-host/Cargo.toml

# Live host integration check (pipe, ready/playing, pause/resume, stop)
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/verify-live-host.ps1 -HostExe <exe> -VideoFile <mp4>
```

Regenerate backend test fixtures with:

```powershell
python src-tauri/tests/fixtures/generate.py
```

---

## Where your data lives

| Content | Location |
|---|---|
| Library root | `%USERPROFILE%\Pictures\Wallpaper Studio` (or your known Pictures folder, e.g. OneDrive) |
| Imported images | `<Library root>\Images` |
| Imported live wallpapers | `<Library root>\Live` |
| Downloaded wallpapers | `<Library root>\Downloads` (also reuses `Downloaded` or `Saved`) |
| Generated thumbnails | `%LOCALAPPDATA%\Wallpaper Studio\cache\thumbs` |
| SQLite database & settings | `%APPDATA%\Wallpaper Studio\wallpaper-studio.db` |
| Live host player & stderr log | `%LOCALAPPDATA%\Wallpaper Studio\live-host` |
| Live host WebView2 profile | `%LOCALAPPDATA%\Wallpaper Studio\live-webview` |
| Installed app & sidecar | `%LOCALAPPDATA%\Wallpaper Studio\app` |

---

## Quick usage tips

- **Click** a wallpaper card to see its details in the right-side panel.
- **Double-click** a card (or click **Open full preview** in the inspector) for the full-screen preview.
- Press **`/`** anywhere in the app to focus search; press **Esc** to close a preview or clear the selection.
- **Double-click** the tray icon to open the app, or right-click it to cycle wallpapers, pause/resume live playback, stop live playback, or quit.
- Closing the window hides the app to the tray — use **Quit** in the tray menu to fully exit.

---

## Troubleshooting

- **"localhost refused to connect" in a built app:** you built with plain `cargo build --release`. Rebuild with `npm run app:build` (see above).
- **Live wallpaper does not start or shows errors:** check `%LOCALAPPDATA%\Wallpaper Studio\live-host\stderr.log` for navigation, video state, and pipe errors. Run `scripts/verify-live-host.ps1` to isolate the host.
- **Thumbnails do not appear in the library:** ensure `src-tauri/tauri.conf.json` has a valid `assetProtocol.scope` (`$PICTURE/Wallpaper Studio/**` and `$LOCALDATA/Wallpaper Studio/cache/**`); the app also grants runtime access to its discovered library and thumbnail folders at startup.
- **Desktop icons are not clickable over a live wallpaper:** the live host marks its composition window `WS_EX_TRANSPARENT` so clicks pass through; see `docs/live-host-notes.md` for the desktop attachment details.

---

## Project structure

```text
src/                     Svelte 5 frontend (store, components, views, tests)
src-tauri/               Tauri 2 Rust app, commands, DB, providers, settings, tray
src-tauri/tests/         Backend fixtures and generated test assets
crates/live-host/        Standalone Rust WebView2 live-wallpaper sidecar
scripts/                 Build, install, and verification scripts
docs/                    Build and live-host architecture notes
assets/                  Branding, icons, and README screenshots
```
