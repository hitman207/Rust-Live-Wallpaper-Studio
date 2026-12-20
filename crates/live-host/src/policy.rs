//! Pure pause policy: decide the reported live phase from user and environment inputs.
//!
//! Session lock is deliberately *not* a reported phase. It pauses playback but
//! leaves the phase unchanged, so the main app never sees a misleading
//! `PausedFullscreen` while the screen is merely locked.

/// Phase the host reports to the main app over IPC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LivePhase {
    Playing,
    PausedFullscreen,
    PausedBattery,
    PausedUser,
}

impl LivePhase {
    /// Wire value used in `{"type":"status","phase":...}` events.
    pub fn as_str(self) -> &'static str {
        match self {
            LivePhase::Playing => "playing",
            LivePhase::PausedFullscreen => "paused_fullscreen",
            LivePhase::PausedBattery => "paused_battery",
            LivePhase::PausedUser => "paused_user",
        }
    }
}

/// Toggles coming from settings / the `policy` IPC command.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Policy {
    pub pause_on_fullscreen: bool,
    pub pause_on_battery: bool,
}

/// Observed inputs. `session_locked` only affects [`media_paused`], not the phase.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Inputs {
    pub user_paused: bool,
    pub fullscreen: bool,
    pub on_battery: bool,
    pub session_locked: bool,
}

/// Precedence: user > fullscreen > battery. Lock is not a phase.
pub fn desired_phase(policy: &Policy, inputs: &Inputs) -> LivePhase {
    if inputs.user_paused {
        LivePhase::PausedUser
    } else if policy.pause_on_fullscreen && inputs.fullscreen {
        LivePhase::PausedFullscreen
    } else if policy.pause_on_battery && inputs.on_battery {
        LivePhase::PausedBattery
    } else {
        LivePhase::Playing
    }
}

/// True when media should actually be paused. A locked session pauses media
/// even when every automatic toggle is off.
pub fn media_paused(phase: LivePhase, inputs: &Inputs) -> bool {
    inputs.session_locked || phase != LivePhase::Playing
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playing_when_nothing_applies() {
        let policy = Policy {
            pause_on_fullscreen: true,
            pause_on_battery: true,
        };
        let inputs = Inputs::default();
        assert_eq!(desired_phase(&policy, &inputs), LivePhase::Playing);
    }

    #[test]
    fn user_pause_wins_over_everything() {
        let policy = Policy {
            pause_on_fullscreen: true,
            pause_on_battery: true,
        };
        let inputs = Inputs {
            user_paused: true,
            fullscreen: true,
            on_battery: true,
            session_locked: false,
        };
        assert_eq!(desired_phase(&policy, &inputs), LivePhase::PausedUser);
    }

    #[test]
    fn fullscreen_phase_shown_when_fullscreen_and_battery_both_true() {
        let policy = Policy {
            pause_on_fullscreen: true,
            pause_on_battery: true,
        };
        let inputs = Inputs {
            fullscreen: true,
            on_battery: true,
            ..Inputs::default()
        };
        assert_eq!(desired_phase(&policy, &inputs), LivePhase::PausedFullscreen);
    }

    #[test]
    fn fullscreen_pause_respects_toggle() {
        let policy = Policy {
            pause_on_fullscreen: false,
            pause_on_battery: true,
        };
        let inputs = Inputs {
            fullscreen: true,
            ..Inputs::default()
        };
        assert_eq!(desired_phase(&policy, &inputs), LivePhase::Playing);
    }

    #[test]
    fn battery_pause_respects_toggle() {
        let policy = Policy {
            pause_on_fullscreen: true,
            pause_on_battery: false,
        };
        let inputs = Inputs {
            on_battery: true,
            ..Inputs::default()
        };
        assert_eq!(desired_phase(&policy, &inputs), LivePhase::Playing);

        let policy_on = Policy {
            pause_on_battery: true,
            ..policy
        };
        assert_eq!(
            desired_phase(&policy_on, &inputs),
            LivePhase::PausedBattery
        );
    }

    #[test]
    fn session_lock_pauses_even_if_toggles_off() {
        let policy = Policy {
            pause_on_fullscreen: false,
            pause_on_battery: false,
        };
        let inputs = Inputs {
            session_locked: true,
            ..Inputs::default()
        };
        // No phase change for a lock, but playback must stop.
        assert_eq!(desired_phase(&policy, &inputs), LivePhase::Playing);
        assert!(media_paused(desired_phase(&policy, &inputs), &inputs));
    }
}
