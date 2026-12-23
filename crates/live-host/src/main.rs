//! Standalone WebView2 live-wallpaper host.
//!
//! `wallpaper-live-host --file <video> [--windowed]`
//! `wallpaper-live-host --file <video> --id <id> --pipe <name> --parent-pid <pid> --pause-on-fullscreen 0|1 --pause-on-battery 0|1 [--poster <path>] [--windowed]`

mod ipc;
mod policy;

#[cfg(windows)]
#[cfg_attr(not(test), allow(dead_code))]
mod desktop;
#[cfg(windows)]
mod monitor;
#[cfg(windows)]
mod player;

#[cfg(not(windows))]
fn main() {
    eprintln!("wallpaper-live-host is Windows-only");
}

#[cfg(windows)]
fn main() {
    if let Err(error) = run() {
        eprintln!("wallpaper-live-host: {error}");
        std::process::exit(1);
    }
}

#[cfg(windows)]
use clap::Parser;

#[cfg(windows)]
#[derive(Parser)]
#[command(name = "wallpaper-live-host", about = "Render a looping video behind desktop icons")]
struct Args {
    /// Path to the video file to loop.
    #[arg(long, value_name = "VIDEO")]
    file: std::path::PathBuf,

    /// Wallpaper id reported in the ready event.
    #[arg(long, default_value = "")]
    id: String,

    /// Named pipe (without the `\\.\pipe\` prefix) for host control.
    #[arg(long)]
    pipe: Option<String>,

    /// Parent process id; when it exits the host exits cleanly.
    #[arg(long)]
    parent_pid: Option<u32>,

    /// Pause when a fullscreen app is in the foreground (0/1 or true/false).
    #[arg(
        long,
        default_value_t = false,
        action = clap::ArgAction::Set,
        value_parser = parse_bool_arg
    )]
    pause_on_fullscreen: bool,

    /// Pause while running on battery (0/1 or true/false).
    #[arg(
        long,
        default_value_t = false,
        action = clap::ArgAction::Set,
        value_parser = parse_bool_arg
    )]
    pause_on_battery: bool,

    /// Optional poster image path.
    #[arg(long)]
    poster: Option<std::path::PathBuf>,

    /// Show a normal 960x540 window instead of attaching to the desktop.
    #[arg(long)]
    windowed: bool,
}

#[cfg(windows)]
const VALUE_FLAGS: &[&str] = &[
    "--file",
    "--id",
    "--pipe",
    "--parent-pid",
    "--pause-on-fullscreen",
    "--pause-on-battery",
    "--poster",
];

/// Drop arguments this host does not know so the main app can add flags first.
#[cfg(windows)]
fn filter_known_args(
    args: impl IntoIterator<Item = std::ffi::OsString>,
) -> Vec<std::ffi::OsString> {
    let mut iter = args.into_iter();
    let mut kept = Vec::new();
    if let Some(program) = iter.next() {
        kept.push(program);
    }
    while let Some(arg) = iter.next() {
        let text = arg.to_string_lossy();
        if matches!(text.as_ref(), "--windowed" | "--help" | "-h" | "--version" | "-V") {
            kept.push(arg);
        } else if VALUE_FLAGS.contains(&text.as_ref()) {
            kept.push(arg);
            if let Some(value) = iter.next() {
                kept.push(value);
            }
        } else if let Some((name, _)) = text.split_once('=') {
            if VALUE_FLAGS.contains(&name) {
                kept.push(arg);
            }
        }
    }
    kept
}

#[cfg(windows)]
impl Args {
    fn parse() -> Self {
        <Self as Parser>::parse_from(filter_known_args(std::env::args_os()))
    }

    #[cfg_attr(not(test), allow(dead_code))]
    fn try_parse_from<I, T>(itr: I) -> Result<Self, clap::Error>
    where
        I: IntoIterator<Item = T>,
        T: Into<std::ffi::OsString>,
    {
        <Self as Parser>::try_parse_from(filter_known_args(itr.into_iter().map(Into::into)))
    }
}

#[cfg(windows)]
fn parse_bool_arg(value: &str) -> Result<bool, String> {
    match value {
        "1" | "true" | "TRUE" | "True" => Ok(true),
        "0" | "false" | "FALSE" | "False" => Ok(false),
        _ => Err(format!("expected 0 or 1, got '{value}'")),
    }
}

#[cfg(windows)]
struct Outgoing {
    event: ipc::Event,
    ack: Option<std::sync::mpsc::Sender<bool>>,
}

#[cfg(windows)]
struct IpcClient {
    events: tokio::sync::mpsc::UnboundedSender<Outgoing>,
    commands: std::sync::mpsc::Receiver<ipc::Command>,
}

#[cfg(windows)]
impl IpcClient {
    fn connect(name: &str) -> Result<Self, String> {
        use std::sync::mpsc;
        use std::thread;

        let path = format!(r"\\.\pipe\{name}");
        let (event_tx, event_rx) = tokio::sync::mpsc::unbounded_channel();
        let (command_tx, command_rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel();
        thread::Builder::new()
            .name("ws-live-ipc".to_string())
            .spawn(move || run_ipc_runtime(path, ready_tx, event_rx, command_tx))
            .map_err(|error| format!("start control pipe thread: {error}"))?;
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                events: event_tx,
                commands: command_rx,
            }),
            Ok(Err(error)) => Err(error),
            Err(_) => Err("control pipe thread exited before connecting".to_string()),
        }
    }

    fn send(&self, event: &ipc::Event) {
        let _ = self.events.send(Outgoing {
            event: event.clone(),
            ack: None,
        });
    }

    /// Send one event and wait briefly for the writer task to flush it.
    fn send_blocking(&self, event: &ipc::Event) {
        let (ack_tx, ack_rx) = std::sync::mpsc::channel();
        if self
            .events
            .send(Outgoing {
                event: event.clone(),
                ack: Some(ack_tx),
            })
            .is_ok()
        {
            let _ = ack_rx.recv_timeout(std::time::Duration::from_millis(1000));
        }
    }
}

#[cfg(windows)]
fn run_ipc_runtime(
    path: String,
    ready_tx: std::sync::mpsc::Sender<Result<(), String>>,
    event_rx: tokio::sync::mpsc::UnboundedReceiver<Outgoing>,
    command_tx: std::sync::mpsc::Sender<ipc::Command>,
) {
    use std::time::Duration;

    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::windows::named_pipe::ClientOptions;

    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            let _ = ready_tx.send(Err(format!("create control pipe runtime: {error}")));
            return;
        }
    };

    runtime.block_on(async move {
        const ERROR_PIPE_BUSY: i32 = 231;

        let mut retries = 0;
        let pipe = loop {
            match ClientOptions::new().open(&path) {
                Ok(pipe) => break pipe,
                Err(error) if error.raw_os_error() == Some(ERROR_PIPE_BUSY) && retries < 25 => {
                    retries += 1;
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                Err(error) => {
                    let _ = ready_tx.send(Err(format!("open control pipe {path}: {error}")));
                    return;
                }
            }
        };
        if ready_tx.send(Ok(())).is_err() {
            return;
        }

        let (read_half, write_half) = tokio::io::split(pipe);
        let (done_tx, mut done_rx) = tokio::sync::mpsc::unbounded_channel();
        let reader_done = done_tx.clone();
        let reader = tokio::spawn(async move {
            let mut lines = BufReader::new(read_half).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if let Some(command) = ipc::parse_command(&line) {
                    if command_tx.send(command).is_err() {
                        break;
                    }
                }
            }
            let _ = reader_done.send(());
        });
        let writer_done = done_tx;
        let writer = tokio::spawn(async move {
            let mut write_half = write_half;
            let mut event_rx = event_rx;
            while let Some(outgoing) = event_rx.recv().await {
                let line = ipc::encode_event(&outgoing.event);
                let result = async {
                    write_half.write_all(line.as_bytes()).await?;
                    write_half.write_all(b"\n").await?;
                    write_half.flush().await
                }
                .await;
                if let Some(ack) = outgoing.ack {
                    let _ = ack.send(result.is_ok());
                }
                if result.is_err() {
                    break;
                }
            }
            let _ = writer_done.send(());
        });

        let _ = done_rx.recv().await;
        reader.abort();
        writer.abort();
    });
}

#[cfg(windows)]
fn send_event(client: &mut Option<&mut IpcClient>, event: &ipc::Event) {
    if let Some(client) = client.as_deref_mut() {
        client.send(event);
    }
}

#[cfg(windows)]
fn run() -> Result<(), String> {
    let args = Args::parse();
    let mut client = match args.pipe.as_deref() {
        Some(name) => Some(IpcClient::connect(name)?),
        None => None,
    };
    let result = run_host(&args, client.as_mut());
    if let Err(error) = &result {
        if let Some(client) = client.as_mut() {
            client.send_blocking(&ipc::Event::Error {
                message: error.clone(),
            });
        }
    }
    result.map(|_| ())
}

#[cfg(windows)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HostOutcome {
    Stopped,
    Restart,
}

#[cfg(windows)]
const PROGRESS_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);
#[cfg(windows)]
const MAX_PAGE_RELOADS: u32 = 2;
#[cfg(windows)]
const RESUME_GAP: std::time::Duration = std::time::Duration::from_secs(5);

#[cfg(windows)]
fn run_host(args: &Args, mut client: Option<&mut IpcClient>) -> Result<HostOutcome, String> {
    use std::time::{Duration, Instant};

    use ipc::{Command, Event};
    use policy::{desired_phase, media_paused, Inputs, LivePhase, Policy};
    use windows::Win32::Foundation::RECT;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::HiDpi::{
        SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DispatchMessageW, GetClientRect, GetSystemMetrics, PeekMessageW,
        RegisterClassW, SetWindowPos, ShowWindow, TranslateMessage, MSG, PM_REMOVE, SM_CXSCREEN,
        SM_CYSCREEN, SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER, WM_QUIT, WNDCLASSW, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_OVERLAPPEDWINDOW, WS_POPUP,
    };
    use windows::core::w;

    let _ = &args.poster;
    // Open the parent handle before slow WebView2/desktop initialization so a
    // parent exit during startup is still detected reliably.
    let mut system_monitor = monitor::SystemMonitor::new(args.parent_pid);

    // Per-monitor DPI awareness must be set before any window is created.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
        .ok()
        .map_err(|e| format!("CoInitializeEx: {e}"))?;

    let instance = unsafe { GetModuleHandleW(None) }.map_err(|e| format!("GetModuleHandleW: {e}"))?;
    let class_name = w!("WallpaperStudioLiveHost");
    let window_class = WNDCLASSW {
        lpfnWndProc: Some(wnd_proc),
        hInstance: instance.into(),
        lpszClassName: class_name,
        ..Default::default()
    };
    if unsafe { RegisterClassW(&window_class) } == 0 {
        return Err(format!(
            "RegisterClassW failed: {}",
            unsafe { windows::Win32::Foundation::GetLastError() }.0
        ));
    }

    let style = if args.windowed {
        WS_OVERLAPPEDWINDOW
    } else {
        WS_POPUP
    };
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class_name,
            w!("Wallpaper Studio Live Host"),
            style,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        )
    }
    .map_err(|e| format!("CreateWindowExW: {e}"))?;

    // WebView2 composition controllers render reliably only when created for
    // an already-positioned, visible host window.
    let bounds = if args.windowed {
        let width = 960;
        let height = 540;
        let screen_width = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        let screen_height = unsafe { GetSystemMetrics(SM_CYSCREEN) };
        let x = (screen_width - width) / 2;
        let y = (screen_height - height) / 2;
        unsafe {
            SetWindowPos(
                hwnd,
                None,
                x,
                y,
                width,
                height,
                SWP_NOACTIVATE | SWP_NOZORDER,
            )
        }
        .map_err(|e| format!("SetWindowPos (windowed): {e}"))?;
        let _ = unsafe { ShowWindow(hwnd, SW_SHOW) };
        let mut client_rect = RECT::default();
        unsafe { GetClientRect(hwnd, &mut client_rect) }
            .map_err(|e| format!("GetClientRect: {e}"))?;
        client_rect
    } else {
        desktop::attach_to_desktop(hwnd)?.bounds
    };
    let active_player = player::initialize(hwnd, &args.file, bounds)?;
    if !args.windowed {
        desktop::make_webview_click_through(hwnd);
    }

    send_event(
        &mut client,
        &Event::Ready {
            wallpaper_id: args.id.clone(),
        },
    );

    let mut policy = Policy {
        pause_on_fullscreen: args.pause_on_fullscreen,
        pause_on_battery: args.pause_on_battery,
    };
    let mut user_paused = false;
    let mut state = monitor::SystemState::default();
    let initial_inputs = Inputs::default();
    let initial_phase = desired_phase(&policy, &initial_inputs);
    let mut paused = media_paused(initial_phase, &initial_inputs);
    let mut reported_phase: Option<LivePhase> = None;
    let mut waiting_for_playing_since: Option<Instant> = None;
    let start_playback_timeout = Duration::from_secs(10);

    let poll_interval = Duration::from_millis(250);
    let mut last_poll: Option<Instant> = None;
    let mut message = MSG::default();
    let mut last_loop_at = Instant::now();
    let mut was_locked = false;
    let mut reload_attempts: u32 = 0;
    let mut reloaded_at: Option<Instant> = None;

    loop {
        let mut should_exit = false;
        let loop_now = Instant::now();
        let resumed_from_sleep = loop_now.duration_since(last_loop_at) > RESUME_GAP;
        last_loop_at = loop_now;
        let mut just_unlocked = false;

        if let Some(client) = client.as_deref_mut() {
            loop {
                match client.commands.try_recv() {
                    Ok(Command::Pause) => user_paused = true,
                    Ok(Command::Resume) => user_paused = false,
                    Ok(Command::Policy {
                        pause_on_fullscreen,
                        pause_on_battery,
                    }) => {
                        policy = Policy {
                            pause_on_fullscreen,
                            pause_on_battery,
                        };
                    }
                    Ok(Command::Stop) => {
                        should_exit = true;
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        should_exit = true;
                        break;
                    }
                }
            }
        }
        if should_exit {
            break;
        }

        loop {
            if !unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
                break;
            }
            if message.message == WM_QUIT {
                should_exit = true;
                break;
            }
            unsafe {
                let _ = TranslateMessage(&message);
                let _ = DispatchMessageW(&message);
            }
        }
        if should_exit {
            break;
        }

        if last_poll.is_none_or(|last| last.elapsed() >= poll_interval) {
            state = system_monitor.poll(hwnd);
            just_unlocked = was_locked && !state.session_locked;
            was_locked = state.session_locked;
            last_poll = Some(Instant::now());
            if !args.windowed {
                desktop::make_webview_click_through(hwnd);
            }
            if state.parent_exited {
                break;
            }
        }

        let inputs = Inputs {
            user_paused,
            fullscreen: state.fullscreen,
            on_battery: state.on_battery,
            session_locked: state.session_locked,
        };
        let next_phase = desired_phase(&policy, &inputs);
        let next_paused = media_paused(next_phase, &inputs);
        if next_paused != paused {
            player::set_paused(&active_player, next_paused);
            if paused && !next_paused {
                player::reset_progress(&active_player, loop_now);
            }
            paused = next_paused;
        }

        if (resumed_from_sleep || just_unlocked) && !next_paused {
            if just_unlocked {
                eprintln!("wallpaper-live-host: reloading player page after unlock");
            } else {
                eprintln!("wallpaper-live-host: reloading player page after resume");
            }
            if let Err(error) = player::reload(&active_player) {
                eprintln!("wallpaper-live-host: reload player page failed: {error}");
                return Ok(HostOutcome::Restart);
            }
            player::reset_progress(&active_player, loop_now);
            reload_attempts = 0;
            reloaded_at = Some(loop_now);
        }

        let playback = active_player.playback_status();
        if let Some(error) = playback.error() {
            return Err(error.to_string());
        }
        if let Some(at) = reloaded_at
            && playback.last_progress_at().is_some_and(|t| t > at)
        {
            if reload_attempts > 0 {
                eprintln!(
                    "wallpaper-live-host: playback recovered after {reload_attempts} page reload(s)"
                );
            }
            reload_attempts = 0;
            reloaded_at = None;
        }
        if next_phase == LivePhase::Playing
            && !next_paused
            && playback.stalled_for(loop_now, PROGRESS_TIMEOUT)
        {
            if reload_attempts >= MAX_PAGE_RELOADS {
                eprintln!(
                    "wallpaper-live-host: playback still stalled after {MAX_PAGE_RELOADS} reloads; restarting host"
                );
                return Ok(HostOutcome::Restart);
            }
            reload_attempts += 1;
            eprintln!(
                "wallpaper-live-host: playback stalled; reloading player page ({reload_attempts}/{MAX_PAGE_RELOADS})"
            );
            if let Err(error) = player::reload(&active_player) {
                eprintln!("wallpaper-live-host: reload player page failed: {error}");
                return Ok(HostOutcome::Restart);
            }
            player::reset_progress(&active_player, loop_now);
            reloaded_at = Some(loop_now);
        }
        let ready_to_report =
            next_phase != LivePhase::Playing || playback.can_report_playing(next_paused);
        if ready_to_report {
            waiting_for_playing_since = None;
            if reported_phase != Some(next_phase) {
                reported_phase = Some(next_phase);
                send_event(
                    &mut client,
                    &Event::Status {
                        phase: next_phase,
                        message: None,
                    },
                );
            }
        } else {
            let waiting_since = *waiting_for_playing_since.get_or_insert_with(Instant::now);
            if waiting_since.elapsed() >= start_playback_timeout {
                return Err("Live wallpaper did not start playing in time.".to_string());
            }
        }

        std::thread::sleep(Duration::from_millis(10));
    }

    Ok(HostOutcome::Stopped)
}

#[cfg(windows)]
unsafe extern "system" fn wnd_proc(
    hwnd: windows::Win32::Foundation::HWND,
    message: u32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::UI::WindowsAndMessaging::{
        DefWindowProcW, PostQuitMessage, WM_DESTROY,
    };

    if message == WM_DESTROY {
        unsafe { PostQuitMessage(0) };
        return windows::Win32::Foundation::LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    fn full_app_args() -> Vec<&'static str> {
        vec![
            "wallpaper-live-host",
            "--file",
            r"C:\videos\rain.mp4",
            "--id",
            "wp-1",
            "--pipe",
            "wallpaper-studio-live-v1",
            "--parent-pid",
            "1234",
            "--pause-on-fullscreen",
            "1",
            "--pause-on-battery",
            "0",
            "--poster",
            r"C:\cache\poster.jpg",
            "--windowed",
        ]
    }

    #[test]
    fn parses_full_app_launch_arguments() {
        let args =
            Args::try_parse_from(full_app_args()).expect("exact app launch arguments should parse");
        assert_eq!(args.file, std::path::PathBuf::from(r"C:\videos\rain.mp4"));
        assert_eq!(args.id, "wp-1");
        assert_eq!(args.pipe.as_deref(), Some("wallpaper-studio-live-v1"));
        assert_eq!(args.parent_pid, Some(1234));
        assert!(args.pause_on_fullscreen);
        assert!(!args.pause_on_battery);
        assert_eq!(
            args.poster,
            Some(std::path::PathBuf::from(r"C:\cache\poster.jpg"))
        );
        assert!(args.windowed);
    }

    #[test]
    fn accepts_unknown_trailing_app_arguments() {
        let mut args = full_app_args();
        args.extend(["--future-flag", "value"]);
        Args::try_parse_from(args).expect("unknown app arguments should not be rejected");
    }

    #[test]
    fn accepts_unknown_app_arguments_between_known_ones() {
        let args = vec![
            "wallpaper-live-host",
            "--future-flag",
            "value",
            "--file",
            r"C:\videos\rain.mp4",
            "--vision=on",
            "--id",
            "wp-1",
            "--windowed",
        ];
        let parsed =
            Args::try_parse_from(args).expect("unknown app arguments should not be rejected");
        assert_eq!(parsed.file, std::path::PathBuf::from(r"C:\videos\rain.mp4"));
        assert_eq!(parsed.id, "wp-1");
        assert!(parsed.windowed);
    }

    #[test]
    fn parses_standalone_arguments_with_defaults() {
        let args = Args::try_parse_from([
            "wallpaper-live-host",
            "--file",
            r"C:\videos\rain.mp4",
            "--windowed",
        ])
        .expect("old standalone arguments should keep working");
        assert_eq!(args.id, "");
        assert_eq!(args.pipe, None);
        assert_eq!(args.parent_pid, None);
        assert!(!args.pause_on_fullscreen);
        assert!(!args.pause_on_battery);
        assert_eq!(args.poster, None);
        assert!(args.windowed);
    }

    #[test]
    fn parses_boolean_words() {
        let args = Args::try_parse_from([
            "wallpaper-live-host",
            "--file",
            "rain.mp4",
            "--pause-on-fullscreen",
            "false",
            "--pause-on-battery",
            "true",
        ])
        .expect("true/false values should parse");
        assert!(!args.pause_on_fullscreen);
        assert!(args.pause_on_battery);
    }
}
