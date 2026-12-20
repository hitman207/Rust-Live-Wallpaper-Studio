//! Reconcile the real Windows desktop wallpaper with the app's idea of the
//! desktop mode. The pure `reconcile` helper is driven by small traits so it can
//! be unit tested with fakes; `DesktopMonitor` runs the same logic on a timer.

use crate::models::DesktopMode;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Reads the wallpaper Windows is currently showing.
pub trait WallpaperSource {
    fn get_current(&self) -> Option<String>;
}

/// Minimal view of the live player needed by the monitor.
pub trait LiveOps {
    fn is_active(&self) -> bool;
    fn stop_live(&self);
}

/// The last desktop state the monitor knows about, plus the bookkeeping needed
/// to tell an external change from an in-app change.
#[derive(Debug, Clone, PartialEq)]
pub struct DesktopSnapshot {
    pub mode: DesktopMode,
    pub static_id: Option<String>,
    pub expected_path: Option<String>,
    pub live_baseline: Option<String>,
}

impl Default for DesktopSnapshot {
    fn default() -> Self {
        Self {
            mode: DesktopMode::None,
            static_id: None,
            expected_path: None,
            live_baseline: None,
        }
    }
}

/// Side effects requested by a reconcile pass. The caller performs the emits;
/// `reconcile` itself only talks to the injected traits.
#[derive(Debug, Clone, PartialEq)]
pub enum DesktopAction {
    /// The wallpaper changed outside the app while live was active.
    StoppedLive,
    /// Mode or static id changed; emit `desktop-changed` with these values.
    DesktopChanged {
        mode: DesktopMode,
        static_wallpaper_id: Option<String>,
    },
}

/// Pure reconciliation step. `known_paths` maps normalized wallpaper paths to
/// library ids (including the converted-WebP cache path stored in meta).
pub fn reconcile(
    snapshot: &mut DesktopSnapshot,
    source: &dyn WallpaperSource,
    live: &dyn LiveOps,
    known_paths: &[(String, String)],
    forced: bool,
) -> Vec<DesktopAction> {
    let current = source
        .get_current()
        .map(|path| crate::static_wallpaper::normalize_wallpaper_path(&path))
        .filter(|path| !path.is_empty());

    if live.is_active() {
        if let Some(baseline) = snapshot.live_baseline.clone() {
            let baseline = crate::static_wallpaper::normalize_wallpaper_path(&baseline);
            if current.as_deref() != Some(baseline.as_str()) {
                live.stop_live();
                snapshot.live_baseline = None;
                snapshot.mode = DesktopMode::None;
                snapshot.static_id = None;
                snapshot.expected_path = None;
                return vec![
                    DesktopAction::StoppedLive,
                    DesktopAction::DesktopChanged {
                        mode: DesktopMode::None,
                        static_wallpaper_id: None,
                    },
                ];
            }
        }
        return Vec::new();
    }

    let matched = current.as_ref().and_then(|path| {
        known_paths
            .iter()
            .find(|(_, candidate)| crate::static_wallpaper::normalize_wallpaper_path(candidate) == *path)
            .map(|(id, _)| id.clone())
    });
    let mode = if matched.is_some() {
        DesktopMode::Static
    } else {
        DesktopMode::None
    };
    let changed = mode != snapshot.mode || matched != snapshot.static_id;
    snapshot.mode = mode;
    snapshot.static_id = matched.clone();
    snapshot.expected_path = current;
    snapshot.live_baseline = None;

    if changed || (forced && matched.is_some()) {
        vec![DesktopAction::DesktopChanged {
            mode,
            static_wallpaper_id: matched,
        }]
    } else {
        Vec::new()
    }
}

/// Timer-driven owner of the snapshot. It never holds a database lock while
/// calling COM or the live manager.
pub struct DesktopMonitor {
    inner: Mutex<MonitorInner>,
}

struct MonitorInner {
    snapshot: DesktopSnapshot,
    forced: bool,
}

impl DesktopMonitor {
    pub fn new(snapshot: DesktopSnapshot) -> Self {
        Self {
            inner: Mutex::new(MonitorInner {
                snapshot,
                forced: true,
            }),
        }
    }

    pub fn snapshot(&self) -> DesktopSnapshot {
        self.inner.lock().unwrap().snapshot.clone()
    }

    /// Replace the snapshot (used after an in-app static apply and after live
    /// start/stop). The next tick is forced.
    pub fn set_snapshot(&self, snapshot: DesktopSnapshot) {
        let mut inner = self.inner.lock().unwrap();
        inner.snapshot = snapshot;
        inner.forced = true;
    }

    pub fn force_tick(&self) {
        self.inner.lock().unwrap().forced = true;
    }

    pub fn tick(
        &self,
        source: &dyn WallpaperSource,
        live: &dyn LiveOps,
        known_paths: &[(String, String)],
    ) -> Vec<DesktopAction> {
        let (mut snapshot, forced) = {
            let mut inner = self.inner.lock().unwrap();
            (
                std::mem::take(&mut inner.snapshot),
                std::mem::replace(&mut inner.forced, false),
            )
        };
        let actions = reconcile(&mut snapshot, source, live, known_paths, forced);
        self.inner.lock().unwrap().snapshot = snapshot;
        actions
    }

    /// Start the 1.5 s poll loop. Callers provide the path lookup and emit
    /// callbacks so this module stays free of DB/Tauri dependencies.
    pub fn spawn<S, L, F, E>(self: Arc<Self>, source: S, live: L, known_paths: F, emit: E)
    where
        S: WallpaperSource + Send + Sync + 'static,
        L: LiveOps + Send + Sync + 'static,
        F: Fn() -> Vec<(String, String)> + Send + Sync + 'static,
        E: Fn(DesktopMode, Option<String>) + Send + Sync + 'static,
    {
        std::thread::spawn(move || loop {
            let paths = known_paths();
            for action in self.tick(&source, &live, &paths) {
                if let DesktopAction::DesktopChanged {
                    mode,
                    static_wallpaper_id,
                } = action
                {
                    emit(mode, static_wallpaper_id);
                }
            }
            std::thread::sleep(Duration::from_millis(1500));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct FakeSource {
        value: RefCell<Option<String>>,
    }

    impl WallpaperSource for FakeSource {
        fn get_current(&self) -> Option<String> {
            self.value.borrow().clone()
        }
    }

    struct FakeLive {
        active: RefCell<bool>,
        stops: RefCell<u32>,
    }

    impl LiveOps for FakeLive {
        fn is_active(&self) -> bool {
            *self.active.borrow()
        }

        fn stop_live(&self) {
            *self.stops.borrow_mut() += 1;
            *self.active.borrow_mut() = false;
        }
    }

    fn paths() -> Vec<(String, String)> {
        vec![(
            "wp1".to_string(),
            r"C:\lib\one.png".to_string(),
        )]
    }

    fn live(active: bool) -> FakeLive {
        FakeLive {
            active: RefCell::new(active),
            stops: RefCell::new(0),
        }
    }

    #[test]
    fn no_change_returns_no_actions() {
        let source = FakeSource {
            value: RefCell::new(Some(r"C:\lib\one.png".to_string())),
        };
        let live = live(false);
        let mut snap = DesktopSnapshot {
            mode: DesktopMode::Static,
            static_id: Some("wp1".to_string()),
            expected_path: Some(r"C:\lib\one.png".to_string()),
            live_baseline: None,
        };
        let actions = reconcile(&mut snap, &source, &live, &paths(), false);
        assert!(actions.is_empty());
        assert_eq!(*live.stops.borrow(), 0);
    }

    #[test]
    fn external_wallpaper_change_while_live_stops_live_then_reports_none() {
        let source = FakeSource {
            value: RefCell::new(Some(r"C:\lib\other.png".to_string())),
        };
        let live = live(true);
        let mut snap = DesktopSnapshot {
            mode: DesktopMode::Static,
            static_id: Some("wp1".to_string()),
            expected_path: Some(r"C:\lib\one.png".to_string()),
            live_baseline: Some(r"C:\lib\one.png".to_string()),
        };
        let actions = reconcile(&mut snap, &source, &live, &paths(), false);
        assert_eq!(*live.stops.borrow(), 1);
        assert!(actions.contains(&DesktopAction::StoppedLive));
        assert!(actions.contains(&DesktopAction::DesktopChanged {
            mode: DesktopMode::None,
            static_wallpaper_id: None,
        }));
        assert!(snap.live_baseline.is_none());
    }

    #[test]
    fn setting_static_in_app_reports_static_with_id_and_emits_once() {
        let source = FakeSource {
            value: RefCell::new(Some(r"C:\lib\one.png".to_string())),
        };
        let live = live(false);
        // The command has applied the image and set expected_path/id but has
        // not yet reconciled the mode; a forced tick reports it exactly once.
        let mut snap = DesktopSnapshot {
            mode: DesktopMode::None,
            static_id: None,
            expected_path: Some(r"C:\lib\one.png".to_string()),
            live_baseline: None,
        };
        let actions = reconcile(&mut snap, &source, &live, &paths(), true);
        assert_eq!(
            actions,
            vec![DesktopAction::DesktopChanged {
                mode: DesktopMode::Static,
                static_wallpaper_id: Some("wp1".to_string()),
            }]
        );
        assert_eq!(snap.mode, DesktopMode::Static);
        assert_eq!(snap.static_id.as_deref(), Some("wp1"));
    }

    #[test]
    fn live_start_baseline_equal_to_live_start_wallpaper_is_not_an_external_change() {
        let source = FakeSource {
            value: RefCell::new(Some(r"C:\lib\one.png".to_string())),
        };
        let live = live(true);
        let mut snap = DesktopSnapshot {
            mode: DesktopMode::Static,
            static_id: Some("wp1".to_string()),
            expected_path: Some(r"C:\lib\one.png".to_string()),
            live_baseline: Some(r"C:/LIB/ONE.PNG".to_string()),
        };
        let actions = reconcile(&mut snap, &source, &live, &paths(), false);
        assert!(actions.is_empty());
        assert_eq!(*live.stops.borrow(), 0);
    }

    #[test]
    fn empty_wallpaper_path_is_handled_without_panicking() {
        for value in [Some(String::new()), None] {
            let source = FakeSource {
                value: RefCell::new(value),
            };
            let live = live(false);
            let mut snap = DesktopSnapshot::default();
            let actions = reconcile(&mut snap, &source, &live, &paths(), false);
            assert!(actions.is_empty());
            assert_eq!(snap.mode, DesktopMode::None);
        }
    }

    #[test]
    fn cache_path_for_converted_webp_maps_back_to_static_id() {
        let cache_path = r"C:\cache\desktop\wp2.jpg".to_string();
        let source = FakeSource {
            value: RefCell::new(Some(cache_path.clone())),
        };
        let live = live(false);
        let mut snap = DesktopSnapshot::default();
        let known = vec![("wp2".to_string(), cache_path.clone())];
        let actions = reconcile(&mut snap, &source, &live, &known, false);
        assert!(actions.contains(&DesktopAction::DesktopChanged {
            mode: DesktopMode::Static,
            static_wallpaper_id: Some("wp2".to_string()),
        }));
    }
}
