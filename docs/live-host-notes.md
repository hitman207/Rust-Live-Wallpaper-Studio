# Live host notes

Standalone binary: `wallpaper-live-host.exe --file <video> [--windowed]`.
It renders a muted, looping video behind the desktop icons using a Win32 child
window hosted in the desktop's composition tree and a WebView2 composition
controller.

## Implemented layout branch

- `desktop::choose_layout` returns `Raised` when `Progman` has
  `WS_EX_NOREDIRECTIONBITMAP` or when `SHELLDLL_DefView`'s parent is `Progman`;
  otherwise `Classic` (icons inside a top-level `WorkerW`).
- `desktop::attach_to_desktop` pokes `Progman` with `0x052C`, polls up to 2 s for
  `SHELLDLL_DefView`, converts the host window from `WS_POPUP` to `WS_CHILD`,
  reparents it, and calls `SetWindowPos(hwnd, insert_after, ...)` with
  `SWP_NOACTIVATE | SWP_SHOWWINDOW`.
  - Raised: parent `Progman`, insert after `SHELLDLL_DefView`, add
    `WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE` plus 255 alpha.
  - Classic: parent the `WorkerW` that owns `SHELLDLL_DefView`, insert after it.
- The window is only shown after reparenting and sizing, so a failure cannot
  leave an unparented full-screen window. `SetForegroundWindow` is never called.
- `--windowed` skips attachment and shows a centered 960x540 window.

## WebView2

- User data folder: `%LOCALAPPDATA%\Wallpaper Studio\live-webview`.
- `player.html` is written to `%LOCALAPPDATA%\Wallpaper Studio\live-host`.
- Virtual hosts (read-only): `https://wallpaper.local` → live-host folder,
  `https://media.local` → folder containing the video.
- Browser argument `--autoplay-policy=no-user-gesture-required`; context menu,
  devtools, status bar and zoom disabled. The page uses a muted looping
  `<video>` with `object-fit: cover` and exposes `window.__wsSetPaused`.

## Deviations from the plan's pseudo-code (installed crate APIs)

- windows-rs 0.62 has no `IDCompositionVisual::SetSize`; `SetBounds` on the
  composition controller sizes the visual, so the explicit `SetSize` call was
  dropped.
- `CreateCoreWebView2EnvironmentWithOptions` lives in
  `webview2_com::Microsoft::Web::WebView2::Win32`. The environment and
  composition controller are delivered through an `mpsc` channel, following
  the webview2-com sample, because `wait_for_async_operation` itself returns
  `Result<(), Error>` and the value arrives in the completed callback.
- `windows` is pinned to 0.62.2 to share COM/HWND types with webview2-com 0.39.1.

## PENDING HUMAN CHECK (build 26300 raised desktop)

These cannot be verified by an automated agent and must be checked by a person:

1. `wallpaper-live-host.exe --windowed --file <mp4>` loops muted.
2. Without `--windowed`, video plays full-screen behind icons; icons remain
   visible and clickable; desktop right-click works; no black window.
3. Moving/opening windows covers it; Win+D shows and returns it without crashing.
4. Killing the host leaves the normal desktop wallpaper visible and makes no
   style changes to `Progman`.

## Verification performed

- `cargo test --manifest-path crates/live-host/Cargo.toml` — 5 layout tests pass.
- `cargo build --manifest-path crates/live-host/Cargo.toml` — see commit record.
- `npm run build:live-host:debug` copies the binary to `src-tauri/binaries`.
