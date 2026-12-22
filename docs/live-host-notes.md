# Live host notes

Standalone binary: `wallpaper-live-host.exe --file <video> [--windowed]`.
The app launches the same binary with `--id`, `--pipe`, `--parent-pid`,
`--pause-on-fullscreen`, `--pause-on-battery` and optional `--poster`.
It renders a muted, looping video behind the desktop icons using a Win32 child
window hosted in the desktop's composition tree and a WebView2 composition
controller.

## App IPC and pause policy

- The host connects to the app's named pipe with overlapped (Tokio) I/O,
  reads JSON-line commands (`pause`, `resume`, `policy`, `stop`) and emits
  `ready`, `status` and `error` events.
- `status` with phase `playing` is gated on page diagnostics (`video-ready` /
  `video-playing`); navigation, media or play failures are reported as `error`
  instead of a false `playing`, and startup times out after 10 seconds.
- The host monitors parent exit, foreground fullscreen apps, AC/battery state
  and desktop lock. Pause changes are applied asynchronously to WebView2 and
  reapplied when the player page finishes loading.
- Host stderr is appended to `%LOCALAPPDATA%\Wallpaper Studio\live-host\stderr.log`
  for crash diagnostics, including navigation results, page video state/errors
  and playback messages from `player.html`.
- Starting a new wallpaper stops and kills any existing host first, and host
  events carry a per-launch id so late events from a replaced host are ignored.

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

- The host window is positioned and shown (or attached to the desktop) before
  the composition controller is created.
- User data folder: `%LOCALAPPDATA%\Wallpaper Studio\live-webview`.
- `player.html` is written to `%LOCALAPPDATA%\Wallpaper Studio\live-host`.
- Virtual hosts (read-only): `https://wallpaper.local` → live-host folder,
  `https://media.local` → folder containing the video. Paths are stripped of
  the `\\?\` verbatim prefix before mapping.
- Composition tree: DComp target for the host HWND → root visual (clipped to the
  window) → child WebView visual. WebView2 receives the child visual as
  `RootVisualTarget`, the controller gets `SetIsVisible(true)`, and the device
  is committed.
- Composition hosting creates a top-level `Chrome_WidgetWin_1` window in the
  WebView2 browser process at the host bounds. It is visually transparent but
  still hit-tests, so when the host sits behind desktop icons it swallows
  desktop clicks. The host adds `WS_EX_TRANSPARENT` to that window (and rechecks
  every poll) so clicks fall through; do not hide it, because hiding stops
  composition rendering.
- Browser arguments: `--autoplay-policy=no-user-gesture-required` plus
  `--disable-features=CalculateNativeWinOcclusion`,
  `--disable-backgrounding-occluded-windows`,
  `--disable-renderer-backgrounding` and
  `--disable-background-timer-throttling` so the desktop-attached host keeps
  rendering and playing while behind application windows. Context menu,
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

## Manual interaction check

1. `wallpaper-live-host.exe --windowed --file <mp4>` loops muted.
2. Without `--windowed`, video plays full-screen behind icons; icons remain
   visible and clickable; desktop right-click works; no black window.
3. Moving/opening windows covers it; Win+D shows and returns it without crashing.
4. Killing the host leaves the normal desktop wallpaper visible and makes no
   style changes to `Progman`.

## Verification performed

- `cargo test --manifest-path crates/live-host/Cargo.toml` — 38 tests pass.
- `cargo test --manifest-path src-tauri/Cargo.toml` — 82 tests pass.
- `npm run build:live-host:debug` copies the binary to `src-tauri/binaries`.
- `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/verify-live-host.ps1 -HostExe <exe> -VideoFile <mp4>`
  verifies pipe connection, `ready`/`playing`, pause/resume status transitions,
  policy handling and clean `stop` exit.
- Windowed and desktop-attached release hosts were checked with isolated
  `LOCALAPPDATA` profiles: screen captures show the anime frame rendering
  (thousands of colours, not black/white), and stderr reports
  `navigation completed success=true`, `video-playing`, `readyState: 4` and
  advancing `currentTime`.
