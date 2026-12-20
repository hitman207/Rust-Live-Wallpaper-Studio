//! Live wallpaper session manager.
//!
//! Owns the state machine for a single live wallpaper session: start, pause,
//! policy updates, stop, host errors and crash recovery. Transport is behind
//! [`HostHandle`] / [`HostLauncher`] and time is behind [`Clock`] so the state
//! machine is fully testable without a real process or real waiting.
//!
//! The production launcher talks to the `wallpaper-live-host.exe` sidecar over
//! the named pipe `\\.\pipe\wallpaper-studio-live-v1`.

use crate::models::{LivePhase, LiveStatus, Settings, Wallpaper};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, Weak};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Name (without the `\\.\pipe\` prefix) used by both sides of the protocol.
pub const PIPE_NAME: &str = "wallpaper-studio-live-v1";

const START_TIMEOUT: Duration = Duration::from_secs(15);
const STOP_GRACE_MS: u64 = 1500;
const RESTART_WINDOW: Duration = Duration::from_secs(30);
const RESTART_BACKOFF_MS: [u64; 3] = [1000, 2000, 4000];
const MAX_RESTARTS: usize = 3;
const SUPERVISOR_TICK_MS: u64 = 200;
const PIPE_SETUP_TIMEOUT: Duration = Duration::from_secs(10);

/// A running host process. Only the small synchronous surface used by the
/// manager is exposed; tests provide a fake that records commands.
pub trait HostHandle: Send {
    /// Write one newline-delimited command to the host.
    fn send(&self, line: &str) -> Result<(), String>;
    /// Terminate the host immediately.
    fn kill(&mut self);
    /// Wait up to `timeout_ms` for the host to exit. `true` when it exited.
    fn wait_exit(&mut self, timeout_ms: u64) -> bool;
}

/// Creates a host process and wires its IPC to an event channel.
pub trait HostLauncher: Send + Sync {
    fn launch(
        &self,
        spec: &LaunchSpec,
        events: mpsc::Sender<HostEvent>,
    ) -> Result<Box<dyn HostHandle>, String>;
}

/// Everything the supervisor can learn from a host.
pub enum HostEvent {
    /// One decoded line from the host's event pipe.
    Line(String),
    /// The host process exited (exit code when available).
    Exited(Option<i32>),
}

/// Deterministic replacement for `Instant::now()`.
pub trait Clock: Send + Sync {
    fn now(&self) -> Instant;
}

/// Real wall-clock time.
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }
}

/// Immutable description of one host launch. Kept on restart so a relaunched
/// host uses the same file, id and (possibly updated) policy.
#[derive(Debug, Clone, PartialEq)]
pub struct LaunchSpec {
    pub file: PathBuf,
    pub id: String,
    pub pipe_name: String,
    pub parent_pid: u32,
    pub pause_on_fullscreen: bool,
    pub pause_on_battery: bool,
    pub poster: Option<PathBuf>,
    pub windowed: bool,
}

impl LaunchSpec {
    /// Exact CLI argument vector expected by the Task 7 host.
    pub fn args(&self) -> Vec<String> {
        let mut args = vec![
            "--file".to_string(),
            self.file.to_string_lossy().into_owned(),
            "--id".to_string(),
            self.id.clone(),
            "--pipe".to_string(),
            self.pipe_name.clone(),
            "--parent-pid".to_string(),
            self.parent_pid.to_string(),
            "--pause-on-fullscreen".to_string(),
            if self.pause_on_fullscreen { "1" } else { "0" }.to_string(),
            "--pause-on-battery".to_string(),
            if self.pause_on_battery { "1" } else { "0" }.to_string(),
        ];
        if let Some(poster) = &self.poster {
            args.push("--poster".to_string());
            args.push(poster.to_string_lossy().into_owned());
        }
        if self.windowed {
            args.push("--windowed".to_string());
        }
        args
    }
}

struct LiveInner {
    status: LiveStatus,
    should_run: bool,
    stopping: bool,
    ready: bool,
    launch_spec: Option<LaunchSpec>,
    host: Option<Box<dyn HostHandle>>,
    started_at: Option<Instant>,
    restart_times: Vec<Instant>,
    next_restart_at: Option<Instant>,
    policy: (bool, bool),
}

impl Default for LiveInner {
    fn default() -> Self {
        Self {
            status: LiveStatus::default(),
            should_run: false,
            stopping: false,
            ready: false,
            launch_spec: None,
            host: None,
            started_at: None,
            restart_times: Vec::new(),
            next_restart_at: None,
            policy: (true, false),
        }
    }
}

fn phase_is_active(phase: LivePhase) -> bool {
    matches!(
        phase,
        LivePhase::Starting
            | LivePhase::Playing
            | LivePhase::PausedFullscreen
            | LivePhase::PausedBattery
            | LivePhase::PausedUser
    )
}

/// Replace control characters so a hostile host cannot inject extra JSON lines
/// into forwarded error messages.
fn one_line(text: &str) -> String {
    text.replace(['\r', '\n', '\t'], " ").trim().to_string()
}

/// Session controller. Construct with [`LiveManager::new`] in production or
/// [`LiveManager::with_io`] to inject fakes in tests.
pub struct LiveManager {
    launcher: Arc<dyn HostLauncher>,
    clock: Arc<dyn Clock>,
    inner: Mutex<LiveInner>,
    tx: mpsc::Sender<HostEvent>,
    rx: Mutex<mpsc::Receiver<HostEvent>>,
    notify: Box<dyn Fn(&LiveStatus) + Send + Sync>,
    background: bool,
    supervisor: Mutex<Option<JoinHandle<()>>>,
    shutdown: Arc<AtomicBool>,
}

impl LiveManager {
    /// Production constructor. `notify` is wired in `lib.rs` to emit
    /// `live-status`, sync the tray label and show the main window on error.
    pub fn new(notify: impl Fn(&LiveStatus) + Send + Sync + 'static) -> Self {
        Self::with_io(
            Arc::new(ProcessHostLauncher),
            Arc::new(SystemClock),
            notify,
            true,
        )
    }

    /// Test-friendly constructor. When `background` is false no supervisor
    /// thread is spawned and the caller drives the machine with [`Self::pump`].
    pub fn with_io(
        launcher: Arc<dyn HostLauncher>,
        clock: Arc<dyn Clock>,
        notify: impl Fn(&LiveStatus) + Send + Sync + 'static,
        background: bool,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            launcher,
            clock,
            inner: Mutex::new(LiveInner::default()),
            tx,
            rx: Mutex::new(rx),
            notify: Box::new(notify),
            background,
            supervisor: Mutex::new(None),
            shutdown: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Start playing `wallpaper`. Returns the new status (`Starting` once the
    /// host was launched, `Error` with the message when it could not launch).
    pub fn start(
        self: &Arc<Self>,
        wallpaper: &Wallpaper,
        settings: &Settings,
    ) -> Result<LiveStatus, String> {
        let spec = self.build_spec(wallpaper, settings);
        let now = self.clock.now();
        {
            let mut inner = self.inner.lock().unwrap();
            inner.status = LiveStatus {
                phase: LivePhase::Starting,
                wallpaper_id: Some(wallpaper.id.clone()),
                title: Some(wallpaper.title.clone()),
                message: None,
            };
            inner.should_run = true;
            inner.stopping = false;
            inner.ready = false;
            inner.started_at = Some(now);
            inner.restart_times.clear();
            inner.next_restart_at = None;
            inner.policy = (settings.pause_on_fullscreen, settings.pause_on_battery);
            inner.launch_spec = Some(spec.clone());
        }

        self.ensure_supervisor();
        let result = self.do_launch(&spec);
        let status = self.status();
        (self.notify)(&status);
        result.map(|()| status)
    }

    /// Send a user pause/resume command. The host is authoritative about the
    /// resulting phase, so the local phase only changes on a `status` event.
    pub fn pause(&self, paused: bool) -> Result<LiveStatus, String> {
        if !self.is_active() {
            return Ok(self.status());
        }
        let line = if paused {
            r#"{"cmd":"pause"}"#
        } else {
            r#"{"cmd":"resume"}"#
        };
        let inner = self.inner.lock().unwrap();
        if let Some(host) = inner.host.as_ref() {
            host.send(line)?;
        }
        drop(inner);
        Ok(self.status())
    }

    /// Gracefully stop the host, kill it if it will not exit, and return Idle.
    pub fn stop(&self) -> LiveStatus {
        let mut host = {
            let mut inner = self.inner.lock().unwrap();
            if inner.host.is_none() && inner.status.phase == LivePhase::Idle {
                return inner.status.clone();
            }
            inner.stopping = true;
            inner.should_run = false;
            inner.next_restart_at = None;
            inner.host.take()
        };

        if let Some(host) = host.as_mut() {
            let _ = host.send(r#"{"cmd":"stop"}"#);
            let _ = host.wait_exit(STOP_GRACE_MS);
            host.kill();
        }
        drop(host);

        let status = {
            let mut inner = self.inner.lock().unwrap();
            inner.status = LiveStatus::default();
            inner.ready = false;
            inner.started_at = None;
            inner.restart_times.clear();
            inner.launch_spec = None;
            inner.stopping = false;
            inner.status.clone()
        };
        (self.notify)(&status);
        status
    }

    /// Push a settings change to a running host and remember it for restarts.
    pub fn update_policy(&self, settings: &Settings) {
        let line = format!(
            r#"{{"cmd":"policy","pauseOnFullscreen":{},"pauseOnBattery":{}}}"#,
            settings.pause_on_fullscreen, settings.pause_on_battery
        );
        let mut inner = self.inner.lock().unwrap();
        inner.policy = (settings.pause_on_fullscreen, settings.pause_on_battery);
        if let Some(spec) = inner.launch_spec.as_mut() {
            spec.pause_on_fullscreen = settings.pause_on_fullscreen;
            spec.pause_on_battery = settings.pause_on_battery;
        }
        if let Some(host) = inner.host.as_ref() {
            let _ = host.send(&line);
        }
    }

    /// Current externally visible status.
    pub fn status(&self) -> LiveStatus {
        self.inner.lock().unwrap().status.clone()
    }

    /// `true` while a live session is starting, playing or user/policy paused.
    pub fn is_active(&self) -> bool {
        phase_is_active(self.inner.lock().unwrap().status.phase)
    }

    /// Drain pending host events and apply timer transitions. Called by the
    /// supervisor thread in production; tests call it with a fake clock.
    pub fn pump(&self) {
        let events: Vec<HostEvent> = {
            let rx = self.rx.lock().unwrap();
            let mut pending = Vec::new();
            while let Ok(event) = rx.try_recv() {
                pending.push(event);
            }
            pending
        };
        for event in events {
            self.handle_event(event);
        }
        self.handle_timers();
    }

    fn build_spec(&self, wallpaper: &Wallpaper, settings: &Settings) -> LaunchSpec {
        LaunchSpec {
            file: PathBuf::from(&wallpaper.path),
            id: wallpaper.id.clone(),
            pipe_name: PIPE_NAME.to_string(),
            parent_pid: std::process::id(),
            pause_on_fullscreen: settings.pause_on_fullscreen,
            pause_on_battery: settings.pause_on_battery,
            poster: wallpaper.thumb_path.as_ref().map(PathBuf::from),
            windowed: std::env::var_os("WALLPAPER_STUDIO_LIVE_WINDOWED").as_deref()
                == Some(std::ffi::OsStr::new("1")),
        }
    }

    fn do_launch(&self, spec: &LaunchSpec) -> Result<(), String> {
        match self.launcher.launch(spec, self.tx.clone()) {
            Ok(host) => {
                self.inner.lock().unwrap().host = Some(host);
                Ok(())
            }
            Err(error) => {
                let status = {
                    let mut inner = self.inner.lock().unwrap();
                    inner.status.phase = LivePhase::Error;
                    inner.status.message = Some(one_line(&error));
                    inner.should_run = false;
                    inner.stopping = false;
                    inner.next_restart_at = None;
                    inner.host = None;
                    inner.status.clone()
                };
                (self.notify)(&status);
                Err(error)
            }
        }
    }

    fn ensure_supervisor(self: &Arc<Self>) {
        if !self.background || self.supervisor.lock().unwrap().is_some() {
            return;
        }
        let weak = Arc::downgrade(self);
        let shutdown = self.shutdown.clone();
        if let Ok(handle) = thread::Builder::new()
            .name("ws-live-supervisor".to_string())
            .spawn(move || {
                while !shutdown.load(Ordering::SeqCst) {
                    match weak.upgrade() {
                        Some(manager) => manager.pump(),
                        None => break,
                    }
                    thread::sleep(Duration::from_millis(SUPERVISOR_TICK_MS));
                }
            })
        {
            *self.supervisor.lock().unwrap() = Some(handle);
        }
    }

    fn handle_event(&self, event: HostEvent) {
        match event {
            HostEvent::Line(line) => self.handle_line(&line),
            HostEvent::Exited(code) => self.handle_exited(code),
        }
    }

    fn handle_line(&self, line: &str) {
        let value: serde_json::Value = match serde_json::from_str(line) {
            Ok(value) => value,
            Err(_) => return,
        };
        match value.get("type").and_then(|t| t.as_str()) {
            Some("ready") => {
                self.inner.lock().unwrap().ready = true;
            }
            Some("status") => {
                let phase = match value.get("phase").and_then(|p| p.as_str()) {
                    Some("playing") => LivePhase::Playing,
                    Some("paused_fullscreen") => LivePhase::PausedFullscreen,
                    Some("paused_battery") => LivePhase::PausedBattery,
                    Some("paused_user") => LivePhase::PausedUser,
                    _ => return,
                };
                let message = value
                    .get("message")
                    .and_then(|m| m.as_str())
                    .map(one_line)
                    .filter(|text| !text.is_empty());
                let status = {
                    let mut inner = self.inner.lock().unwrap();
                    inner.status.phase = phase;
                    inner.status.message = message;
                    inner.status.clone()
                };
                (self.notify)(&status);
            }
            Some("error") => {
                let message = value
                    .get("message")
                    .and_then(|m| m.as_str())
                    .map(one_line)
                    .filter(|text| !text.is_empty())
                    .unwrap_or_else(|| "The live wallpaper host reported an error.".to_string());
                let mut host = {
                    let mut inner = self.inner.lock().unwrap();
                    inner.status.phase = LivePhase::Error;
                    inner.status.message = Some(message);
                    inner.should_run = false;
                    inner.stopping = false;
                    inner.next_restart_at = None;
                    inner.host.take()
                };
                if let Some(host) = host.as_mut() {
                    host.kill();
                }
                drop(host);
                let status = self.status();
                (self.notify)(&status);
            }
            _ => {}
        }
    }

    fn handle_exited(&self, _code: Option<i32>) {
        let mut failed = None;
        {
            let mut inner = self.inner.lock().unwrap();
            if inner.stopping || !inner.should_run {
                inner.host = None;
                return;
            }
            let now = self.clock.now();
            if inner.next_restart_at.is_some_and(|at| now < at) {
                return;
            }
            inner.restart_times.retain(|at| now.duration_since(*at) < RESTART_WINDOW);
            inner.restart_times.push(now);

            if inner.restart_times.len() <= MAX_RESTARTS {
                let nth = inner.restart_times.len();
                inner.status.phase = LivePhase::Starting;
                inner.status.message = None;
                inner.ready = false;
                inner.started_at = Some(now);
                inner.next_restart_at =
                    Some(now + Duration::from_millis(RESTART_BACKOFF_MS[nth - 1]));
                inner.host = None;
            } else {
                inner.status.phase = LivePhase::Error;
                inner.status.message = Some("Live wallpaper stopped unexpectedly.".to_string());
                inner.should_run = false;
                inner.next_restart_at = None;
                inner.host = None;
                failed = Some(inner.status.clone());
            }
        }
        if let Some(status) = failed {
            (self.notify)(&status);
        }
    }

    fn handle_timers(&self) {
        let mut launch = None;
        let mut kill = false;
        let mut failed = None;
        {
            let mut inner = self.inner.lock().unwrap();
            let now = self.clock.now();
            if inner.should_run && !inner.stopping {
                if inner.host.is_none() {
                    if let Some(at) = inner.next_restart_at {
                        if now >= at {
                            launch = inner.launch_spec.clone();
                            inner.next_restart_at = None;
                            inner.started_at = Some(now);
                            inner.ready = false;
                        }
                    }
                } else if inner.status.phase == LivePhase::Starting {
                    if let Some(started) = inner.started_at {
                        if !inner.ready && now.duration_since(started) >= START_TIMEOUT {
                            inner.status.phase = LivePhase::Error;
                            inner.status.message =
                                Some("Live wallpaper did not start in time.".to_string());
                            inner.should_run = false;
                            inner.next_restart_at = None;
                            kill = true;
                            failed = Some(inner.status.clone());
                        }
                    }
                }
            }
        }
        if let Some(spec) = launch {
            let _ = self.do_launch(&spec);
        }
        if kill {
            let mut host = self.inner.lock().unwrap().host.take();
            if let Some(host) = host.as_mut() {
                host.kill();
            }
        }
        if let Some(status) = failed {
            (self.notify)(&status);
        }
    }
}

impl Drop for LiveManager {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        let mut host = {
            let mut inner = self.inner.lock().unwrap();
            inner.should_run = false;
            inner.stopping = true;
            inner.host.take()
        };
        if let Some(host) = host.as_mut() {
            let _ = host.send(r#"{"cmd":"stop"}"#);
            host.kill();
        }
    }
}

/// Resolve the sidecar next to the app first, then the local debug/release
/// build of the live-host crate.
pub fn live_host_exe_path() -> Result<PathBuf, String> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("wallpaper-live-host.exe"));
            candidates.push(dir.join(format!("wallpaper-live-host-{}.exe", option_env!("TARGET").unwrap_or("x86_64-pc-windows-msvc"))));
        }
    }
    let crate_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    candidates.push(
        crate_dir
            .join("../crates/live-host/target/debug/wallpaper-live-host.exe"),
    );
    candidates.push(
        crate_dir
            .join("../crates/live-host/target/release/wallpaper-live-host.exe"),
    );
    candidates
        .into_iter()
        .find(|path| path.is_file())
        .ok_or_else(|| "Could not find wallpaper-live-host.exe.".to_string())
}

/// Production launcher: named-pipe server + sidecar process + reader/waiter
/// threads. All pipe work happens before the child is spawned so the host can
/// connect immediately.
#[cfg(windows)]
pub struct ProcessHostLauncher;

#[cfg(windows)]
impl HostLauncher for ProcessHostLauncher {
    fn launch(
        &self,
        spec: &LaunchSpec,
        events: mpsc::Sender<HostEvent>,
    ) -> Result<Box<dyn HostHandle>, String> {
        use std::os::windows::process::CommandExt;
        use std::process::{Child, Command, Stdio};
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        use tokio::net::windows::named_pipe::ServerOptions;

        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let exe = live_host_exe_path()?;
        let pipe_path = format!(r"\\.\pipe\{}", spec.pipe_name);

        // The pipe must exist before the host starts. A current-thread runtime
        // owns it; the readiness channel gates process creation.
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
        let (cmd_tx, cmd_rx) = mpsc::channel::<String>();
        let pipe_events = events.clone();
        let pipe_for_thread = pipe_path.clone();
        thread::Builder::new()
            .name("ws-live-pipe".to_string())
            .spawn(move || {
                let runtime = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(runtime) => runtime,
                    Err(error) => {
                        let _ = ready_tx.send(Err(format!("could not start pipe runtime: {error}")));
                        return;
                    }
                };
                runtime.block_on(async move {
                    let server = match ServerOptions::new().create(&pipe_for_thread) {
                        Ok(server) => server,
                        Err(first) => {
                            // A stale instance may still be present from a
                            // previous session; joining it is safe here.
                            match ServerOptions::new().create(&pipe_for_thread) {
                                Ok(server) => server,
                                Err(_) => {
                                    let _ = ready_tx.send(Err(format!(
                                        "Could not create the live wallpaper control channel: {first}"
                                    )));
                                    return;
                                }
                            }
                        }
                    };
                    if ready_tx.send(Ok(())).is_err() {
                        return;
                    }
                    if tokio::time::timeout(PIPE_SETUP_TIMEOUT, server.connect())
                        .await
                        .is_err()
                    {
                        return;
                    }

                    let (reader, mut writer) = tokio::io::split(server);
                    let writer_task = tokio::spawn(async move {
                        let mut tick = tokio::time::interval(Duration::from_millis(20));
                        loop {
                            tick.tick().await;
                            while let Ok(line) = cmd_rx.try_recv() {
                                let mut payload = line.into_bytes();
                                payload.push(b'\n');
                                if writer.write_all(&payload).await.is_err()
                                    || writer.flush().await.is_err()
                                {
                                    return;
                                }
                            }
                        }
                    });

                    let mut lines = BufReader::new(reader).lines();
                    while let Ok(Some(line)) = lines.next_line().await {
                        if pipe_events.send(HostEvent::Line(line)).is_err() {
                            break;
                        }
                    }
                    writer_task.abort();
                });
            })
            .map_err(|error| format!("could not start pipe thread: {error}"))?;

        match ready_rx.recv_timeout(PIPE_SETUP_TIMEOUT) {
            Ok(Ok(())) => {}
            Ok(Err(error)) => return Err(error),
            Err(error) => {
                return Err(format!(
                    "Could not create the live wallpaper control channel: {error}"
                ))
            }
        }

        let child = Command::new(&exe)
            .args(spec.args())
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| format!("Could not start the live wallpaper host: {error}"))?;

        let child = Arc::new(Mutex::new(child));
        let (exit_tx, exit_rx) = mpsc::channel::<Option<i32>>();
        let waiter_child = child.clone();
        let waiter_events = events.clone();
        thread::Builder::new()
            .name("ws-live-wait".to_string())
            .spawn(move || loop {
                let outcome: Result<Option<i32>, ()> = match waiter_child.lock() {
                    Ok(mut guard) => guard
                        .try_wait()
                        .map(|status| status.and_then(|status| status.code()))
                        .map_err(|_| ()),
                    Err(_) => Err(()),
                };
                match outcome {
                    Ok(Some(code)) => {
                        let _ = waiter_events.send(HostEvent::Exited(Some(code)));
                        let _ = exit_tx.send(Some(code));
                        break;
                    }
                    Ok(None) => thread::sleep(Duration::from_millis(50)),
                    Err(_) => break,
                }
            })
            .map_err(|error| format!("could not start host waiter thread: {error}"))?;

        Ok(Box::new(ProcessHostHandle {
            cmd_tx,
            exit_rx,
            child,
        }))
    }
}

#[cfg(not(windows))]
pub struct ProcessHostLauncher;

#[cfg(not(windows))]
impl HostLauncher for ProcessHostLauncher {
    fn launch(
        &self,
        _spec: &LaunchSpec,
        _events: mpsc::Sender<HostEvent>,
    ) -> Result<Box<dyn HostHandle>, String> {
        Err("Live wallpapers are only supported on Windows.".to_string())
    }
}

#[cfg(windows)]
struct ProcessHostHandle {
    cmd_tx: mpsc::Sender<String>,
    exit_rx: mpsc::Receiver<Option<i32>>,
    child: Arc<Mutex<std::process::Child>>,
}

#[cfg(windows)]
impl HostHandle for ProcessHostHandle {
    fn send(&self, line: &str) -> Result<(), String> {
        self.cmd_tx
            .send(line.to_string())
            .map_err(|_| "The live wallpaper control channel is closed.".to_string())
    }

    fn kill(&mut self) {
        if let Ok(mut child) = self.child.lock() {
            let _ = child.kill();
        }
    }

    fn wait_exit(&mut self, timeout_ms: u64) -> bool {
        self.exit_rx
            .recv_timeout(Duration::from_millis(timeout_ms))
            .is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn wallpaper() -> Wallpaper {
        Wallpaper {
            id: "w-1".to_string(),
            kind: crate::models::WallpaperKind::Live,
            title: "Rainy window".to_string(),
            path: "C:\\libs\\Wallpaper Studio\\Live\\rain.mp4".to_string(),
            thumb_path: Some("C:\\libs\\Wallpaper Studio\\cache\\thumbs\\w-1.jpg".to_string()),
            file_name: "rain.mp4".to_string(),
            format: "mp4".to_string(),
            file_size: 1024,
            width: None,
            height: None,
            duration_ms: None,
            favorite: false,
            origin: crate::models::Origin::Local,
            accent_color: None,
            source_id: None,
            source_url: None,
            author: None,
            license: None,
            license_url: None,
            credit_text: None,
            added_at: 0,
        }
    }

    struct RecordingHandle {
        sent: Arc<Mutex<Vec<String>>>,
        killed: Arc<Mutex<bool>>,
        waited: Arc<Mutex<Vec<u64>>>,
    }

    impl HostHandle for RecordingHandle {
        fn send(&self, line: &str) -> Result<(), String> {
            self.sent.lock().unwrap().push(line.to_string());
            Ok(())
        }

        fn kill(&mut self) {
            *self.killed.lock().unwrap() = true;
        }

        fn wait_exit(&mut self, timeout_ms: u64) -> bool {
            self.waited.lock().unwrap().push(timeout_ms);
            false
        }
    }

    struct FakeLauncher {
        events: Mutex<Option<mpsc::Sender<HostEvent>>>,
        calls: Mutex<Vec<LaunchSpec>>,
        sent: Arc<Mutex<Vec<String>>>,
        killed: Arc<Mutex<bool>>,
        waited: Arc<Mutex<Vec<u64>>>,
        fail: Mutex<Option<String>>,
        exit_immediately: bool,
    }

    impl FakeLauncher {
        fn new(exit_immediately: bool) -> Arc<Self> {
            Arc::new(Self {
                events: Mutex::new(None),
                calls: Mutex::new(Vec::new()),
                sent: Arc::new(Mutex::new(Vec::new())),
                killed: Arc::new(Mutex::new(false)),
                waited: Arc::new(Mutex::new(Vec::new())),
                fail: Mutex::new(None),
                exit_immediately,
            })
        }

        fn emit(&self, line: &str) {
            self.events
                .lock()
                .unwrap()
                .as_ref()
                .expect("launcher not used yet")
                .send(HostEvent::Line(line.to_string()))
                .unwrap();
        }

        fn emit_exit(&self) {
            self.events
                .lock()
                .unwrap()
                .as_ref()
                .expect("launcher not used yet")
                .send(HostEvent::Exited(Some(1)))
                .unwrap();
        }

        fn launch_count(&self) -> usize {
            self.calls.lock().unwrap().len()
        }

        fn commands(&self) -> Vec<String> {
            self.sent.lock().unwrap().clone()
        }
    }

    impl HostLauncher for FakeLauncher {
        fn launch(
            &self,
            spec: &LaunchSpec,
            events: mpsc::Sender<HostEvent>,
        ) -> Result<Box<dyn HostHandle>, String> {
            self.calls.lock().unwrap().push(spec.clone());
            if let Some(error) = self.fail.lock().unwrap().clone() {
                return Err(error);
            }
            *self.events.lock().unwrap() = Some(events.clone());
            if self.exit_immediately {
                events.send(HostEvent::Exited(Some(1))).unwrap();
            }
            Ok(Box::new(RecordingHandle {
                sent: self.sent.clone(),
                killed: self.killed.clone(),
                waited: self.waited.clone(),
            }))
        }
    }

    struct FakeClock {
        now: Mutex<Instant>,
    }

    impl FakeClock {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                now: Mutex::new(Instant::now()),
            })
        }

        fn advance(&self, millis: u64) {
            *self.now.lock().unwrap() += Duration::from_millis(millis);
        }
    }

    impl Clock for FakeClock {
        fn now(&self) -> Instant {
            *self.now.lock().unwrap()
        }
    }

    fn harness(
        launcher: Arc<FakeLauncher>,
        clock: Arc<FakeClock>,
        observed: Arc<Mutex<Vec<LiveStatus>>>,
    ) -> Arc<LiveManager> {
        Arc::new(LiveManager::with_io(
            launcher,
            clock,
            move |status| observed.lock().unwrap().push(status.clone()),
            false,
        ))
    }

    fn start(manager: &Arc<LiveManager>) -> Result<LiveStatus, String> {
        manager.start(&wallpaper(), &Settings::default())
    }

    #[test]
    fn start_launches_with_expected_args_and_moves_to_playing_on_status_event() {
        let launcher = FakeLauncher::new(false);
        let manager = harness(launcher.clone(), FakeClock::new(), Arc::new(Mutex::new(vec![])));
        start(&manager).unwrap();

        let calls = launcher.calls.lock().unwrap();
        let spec = &calls[0];
        assert_eq!(spec.file, Path::new("C:\\libs\\Wallpaper Studio\\Live\\rain.mp4"));
        assert_eq!(spec.id, "w-1");
        assert_eq!(spec.pipe_name, "wallpaper-studio-live-v1");
        assert_eq!(spec.parent_pid, std::process::id());
        assert!(spec.pause_on_fullscreen);
        assert!(!spec.pause_on_battery);
        assert_eq!(
            spec.poster.as_deref(),
            Some(Path::new("C:\\libs\\Wallpaper Studio\\cache\\thumbs\\w-1.jpg"))
        );
        assert!(!spec.windowed);
        assert_eq!(
            spec.args(),
            vec![
                "--file",
                "C:\\libs\\Wallpaper Studio\\Live\\rain.mp4",
                "--id",
                "w-1",
                "--pipe",
                "wallpaper-studio-live-v1",
                "--parent-pid",
                &std::process::id().to_string(),
                "--pause-on-fullscreen",
                "1",
                "--pause-on-battery",
                "0",
                "--poster",
                "C:\\libs\\Wallpaper Studio\\cache\\thumbs\\w-1.jpg",
            ]
        );
        drop(calls);

        launcher.emit(r#"{"type":"status","phase":"playing","message":null}"#);
        manager.pump();
        assert_eq!(manager.status().phase, LivePhase::Playing);
    }

    #[test]
    fn ready_then_status_playing_emits_live_status() {
        let launcher = FakeLauncher::new(false);
        let observed = Arc::new(Mutex::new(Vec::new()));
        let manager = harness(launcher.clone(), FakeClock::new(), observed.clone());
        start(&manager).unwrap();
        assert_eq!(observed.lock().unwrap().len(), 1);

        launcher.emit(r#"{"type":"ready","wallpaperId":"w-1"}"#);
        manager.pump();
        assert_eq!(observed.lock().unwrap().len(), 1);
        assert_eq!(manager.status().phase, LivePhase::Starting);

        launcher.emit(r#"{"type":"status","phase":"playing","message":null}"#);
        manager.pump();
        let phases: Vec<_> = observed
            .lock()
            .unwrap()
            .iter()
            .map(|status| status.phase)
            .collect();
        assert_eq!(phases, vec![LivePhase::Starting, LivePhase::Playing]);
    }

    #[test]
    fn user_pause_sends_pause_and_sets_paused_user_on_status() {
        let launcher = FakeLauncher::new(false);
        let manager = harness(launcher.clone(), FakeClock::new(), Arc::new(Mutex::new(vec![])));
        start(&manager).unwrap();
        launcher.emit(r#"{"type":"status","phase":"playing","message":null}"#);
        manager.pump();

        manager.pause(true).unwrap();
        assert!(launcher.commands().contains(&r#"{"cmd":"pause"}"#.to_string()));
        launcher.emit(r#"{"type":"status","phase":"paused_user","message":null}"#);
        manager.pump();
        assert_eq!(manager.status().phase, LivePhase::PausedUser);

        manager.pause(false).unwrap();
        assert!(launcher.commands().contains(&r#"{"cmd":"resume"}"#.to_string()));
    }

    #[test]
    fn policy_update_sends_policy_command() {
        let launcher = FakeLauncher::new(false);
        let manager = harness(launcher.clone(), FakeClock::new(), Arc::new(Mutex::new(vec![])));
        start(&manager).unwrap();

        manager.update_policy(&Settings {
            appearance: crate::models::Appearance::Darkroom,
            pause_on_fullscreen: false,
            pause_on_battery: true,
        });
        assert!(launcher
            .commands()
            .contains(&r#"{"cmd":"policy","pauseOnFullscreen":false,"pauseOnBattery":true}"#.to_string()));
        // The initial launch args reflect the settings at start; a later policy
        // update is delivered as a command, not by rewriting already-issued args.
    }

    #[test]
    fn stop_sends_stop_then_kills_after_timeout_and_sets_idle() {
        let launcher = FakeLauncher::new(false);
        let manager = harness(launcher.clone(), FakeClock::new(), Arc::new(Mutex::new(vec![])));
        start(&manager).unwrap();
        launcher.emit(r#"{"type":"status","phase":"playing","message":null}"#);
        manager.pump();

        let status = manager.stop();
        assert_eq!(status.phase, LivePhase::Idle);
        assert!(status.wallpaper_id.is_none());
        assert!(launcher.commands().contains(&r#"{"cmd":"stop"}"#.to_string()));
        assert!(*launcher.killed.lock().unwrap());
        assert_eq!(*launcher.waited.lock().unwrap(), vec![1500]);
        assert!(!manager.is_active());
    }

    #[test]
    fn host_error_event_sets_error_with_message_and_notifies() {
        let launcher = FakeLauncher::new(false);
        let observed = Arc::new(Mutex::new(Vec::new()));
        let manager = harness(launcher.clone(), FakeClock::new(), observed.clone());
        start(&manager).unwrap();

        launcher.emit(r#"{"type":"error","message":"media device lost"}"#);
        manager.pump();
        let status = manager.status();
        assert_eq!(status.phase, LivePhase::Error);
        assert_eq!(status.message.as_deref(), Some("media device lost"));
        assert!(!manager.is_active());
        assert!(*launcher.killed.lock().unwrap());
        assert_eq!(observed.lock().unwrap().last().unwrap().phase, LivePhase::Error);
    }

    #[test]
    fn unexpected_exit_relaunches_up_to_three_times_then_errors() {
        let launcher = FakeLauncher::new(true);
        let clock = FakeClock::new();
        let manager = harness(launcher.clone(), clock.clone(), Arc::new(Mutex::new(vec![])));
        start(&manager).unwrap();
        assert_eq!(launcher.launch_count(), 1);

        // First exit: schedule a retry one second out.
        manager.pump();
        assert_eq!(launcher.launch_count(), 1);
        assert_eq!(manager.status().phase, LivePhase::Starting);

        for (delay, expected_launches) in [(1000, 2), (2000, 3), (4000, 4)] {
            clock.advance(delay);
            manager.pump(); // perform the scheduled relaunch
            assert_eq!(launcher.launch_count(), expected_launches);
            manager.pump(); // process the immediate exit from that host
        }

        assert_eq!(launcher.launch_count(), 4); // 1 initial + 3 relaunches
        assert_eq!(manager.status().phase, LivePhase::Error);
        assert_eq!(
            manager.status().message.as_deref(),
            Some("Live wallpaper stopped unexpectedly.")
        );

        clock.advance(30_000);
        manager.pump();
        assert_eq!(launcher.launch_count(), 4);
    }

    #[test]
    fn planned_stop_does_not_relaunch() {
        let launcher = FakeLauncher::new(false);
        let clock = FakeClock::new();
        let manager = harness(launcher.clone(), clock.clone(), Arc::new(Mutex::new(vec![])));
        start(&manager).unwrap();
        launcher.emit(r#"{"type":"status","phase":"playing","message":null}"#);
        manager.pump();

        manager.stop();
        launcher.emit_exit();
        clock.advance(10_000);
        manager.pump();
        assert_eq!(launcher.launch_count(), 1);
        assert_eq!(manager.status().phase, LivePhase::Idle);
    }

    #[test]
    fn start_failure_sets_error_and_cleans_up() {
        let launcher = FakeLauncher::new(false);
        *launcher.fail.lock().unwrap() = Some("boom".to_string());
        let clock = FakeClock::new();
        let manager = harness(launcher.clone(), clock.clone(), Arc::new(Mutex::new(vec![])));

        let error = start(&manager).unwrap_err();
        assert_eq!(error, "boom");
        assert_eq!(manager.status().phase, LivePhase::Error);
        assert_eq!(manager.status().message.as_deref(), Some("boom"));
        assert!(!manager.is_active());

        clock.advance(10_000);
        manager.pump();
        assert_eq!(launcher.launch_count(), 1);
    }

    #[test]
    fn pause_or_stop_when_idle_is_noop_returning_idle() {
        let launcher = FakeLauncher::new(false);
        let manager = harness(launcher.clone(), FakeClock::new(), Arc::new(Mutex::new(vec![])));

        assert_eq!(manager.pause(true).unwrap().phase, LivePhase::Idle);
        assert_eq!(manager.stop().phase, LivePhase::Idle);
        assert_eq!(launcher.launch_count(), 0);
        assert!(launcher.commands().is_empty());
        assert!(!*launcher.killed.lock().unwrap());
    }

    #[test]
    fn starting_timeout_kills_host_and_sets_error() {
        let launcher = FakeLauncher::new(false);
        let clock = FakeClock::new();
        let manager = harness(launcher.clone(), clock.clone(), Arc::new(Mutex::new(vec![])));
        start(&manager).unwrap();

        clock.advance(15_000);
        manager.pump();
        let status = manager.status();
        assert_eq!(status.phase, LivePhase::Error);
        assert_eq!(
            status.message.as_deref(),
            Some("Live wallpaper did not start in time.")
        );
        assert!(*launcher.killed.lock().unwrap());
        assert_eq!(launcher.launch_count(), 1);
    }
}
