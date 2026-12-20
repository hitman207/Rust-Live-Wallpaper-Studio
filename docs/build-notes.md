# Build notes

## Production builds

Use `npm run app:build` (alias for `npm run tauri build`, runs `tauri build`). It is the only supported production build path: the Tauri CLI enables the `custom-protocol` Cargo feature so the app serves its bundled frontend assets from the binary.

Do **not** use plain `cargo build --release`. It omits `custom-protocol`, producing a dev-context binary that tries to load `http://localhost:1420` and shows "localhost refused to connect" when no Vite dev server is running.

`npm run app:build` produces:

- the runnable app exe (`src-tauri/target/release/wallpaper-studio.exe`)
- the live-host sidecar (`src-tauri/binaries/wallpaper-live-host-x86_64-pc-windows-msvc.exe`)
- the NSIS installer bundle

## Installing a release locally

`scripts/install-release.ps1` copies `src-tauri/target/release/wallpaper-studio.exe` and the sidecar into `%LOCALAPPDATA%\Wallpaper Studio\app` (as `Wallpaper Studio.exe` and the sidecar filename above) and recreates the Desktop shortcut `Wallpaper Studio.lnk`. Run it after `npm run app:build`.
