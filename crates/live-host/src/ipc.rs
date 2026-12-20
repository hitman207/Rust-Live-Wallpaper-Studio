//! JSON-lines protocol shared with the main app.
//!
//! Host -> main: `ready`, `status`, `error`.
//! Main -> host: `pause`, `resume`, `policy`, `stop`.

use crate::policy::LivePhase;
use serde::{Deserialize, Serialize};

/// Commands the host accepts from the main app over the pipe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Pause,
    Resume,
    Policy {
        pause_on_fullscreen: bool,
        pause_on_battery: bool,
    },
    Stop,
}

/// Events the host emits to the main app over the pipe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Ready { wallpaper_id: String },
    Status { phase: LivePhase, message: Option<String> },
    Error { message: String },
}

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
enum CommandWire {
    Pause,
    Resume,
    Stop,
    Policy {
        #[serde(rename = "pauseOnFullscreen")]
        pause_on_fullscreen: bool,
        #[serde(rename = "pauseOnBattery")]
        pause_on_battery: bool,
    },
}

/// Parse one JSON line. Unknown commands and malformed JSON return `None`.
pub fn parse_command(line: &str) -> Option<Command> {
    let wire: CommandWire = serde_json::from_str(line).ok()?;
    Some(match wire {
        CommandWire::Pause => Command::Pause,
        CommandWire::Resume => Command::Resume,
        CommandWire::Stop => Command::Stop,
        CommandWire::Policy {
            pause_on_fullscreen,
            pause_on_battery,
        } => Command::Policy {
            pause_on_fullscreen,
            pause_on_battery,
        },
    })
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum EventWire<'a> {
    Ready {
        #[serde(rename = "wallpaperId")]
        wallpaper_id: &'a str,
    },
    Status {
        phase: &'a str,
        message: Option<&'a str>,
    },
    Error {
        message: &'a str,
    },
}

/// Encode one event as a single JSON line (without the trailing newline).
pub fn encode_event(event: &Event) -> String {
    let encoded = match event {
        Event::Ready { wallpaper_id } => {
            let wallpaper_id = single_line(wallpaper_id);
            serde_json::to_string(&EventWire::Ready {
                wallpaper_id: wallpaper_id.as_str(),
            })
        }
        Event::Status { phase, message } => {
            let message = message.as_deref().map(single_line);
            serde_json::to_string(&EventWire::Status {
                phase: phase.as_str(),
                message: message.as_deref(),
            })
        }
        Event::Error { message } => {
            let message = single_line(message);
            serde_json::to_string(&EventWire::Error {
                message: message.as_str(),
            })
        }
    };
    // Serializing a struct of strings cannot fail, but never let a bad event
    // take down the wallpaper host.
    encoded.unwrap_or_else(|_| r#"{"type":"error","message":"encode failed"}"#.to_string())
}

/// Replace CR/LF with spaces so an event can never span multiple pipe lines.
fn single_line(value: &str) -> String {
    value
        .chars()
        .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_each_command_and_rejects_garbage() {
        assert_eq!(parse_command(r#"{"cmd":"pause"}"#), Some(Command::Pause));
        assert_eq!(parse_command(r#"{"cmd":"resume"}"#), Some(Command::Resume));
        assert_eq!(parse_command(r#"{"cmd":"stop"}"#), Some(Command::Stop));
        assert_eq!(
            parse_command(r#"{"cmd":"policy","pauseOnFullscreen":true,"pauseOnBattery":false}"#),
            Some(Command::Policy {
                pause_on_fullscreen: true,
                pause_on_battery: false,
            })
        );

        for garbage in [
            "",
            "not json",
            "{}",
            r#"{"cmd":"bogus"}"#,
            r#"{"cmd":"policy"}"#,
            r#"{"cmd":"policy","pauseOnFullscreen":true}"#,
            r#"{"cmd":"policy","pauseOnFullscreen":"yes","pauseOnBattery":false}"#,
        ] {
            assert_eq!(parse_command(garbage), None, "should reject: {garbage}");
        }
    }

    #[test]
    fn encodes_events_as_single_line_json() {
        let ready = encode_event(&Event::Ready {
            wallpaper_id: "wp-1".to_string(),
        });
        assert_eq!(ready, r#"{"type":"ready","wallpaperId":"wp-1"}"#);
        assert!(!ready.contains('\n'));

        let status = encode_event(&Event::Status {
            phase: LivePhase::PausedBattery,
            message: None,
        });
        assert_eq!(
            status,
            r#"{"type":"status","phase":"paused_battery","message":null}"#
        );
        assert!(!status.contains('\n'));

        let error = encode_event(&Event::Error {
            message: "line one\nline two\r\nline three".to_string(),
        });
        assert!(!error.contains('\n'));
        assert!(!error.contains('\r'));
        assert!(error.contains("line one line two  line three"));

        // Round-trip through serde_json to confirm it is valid JSON.
        let value: serde_json::Value = serde_json::from_str(&error).unwrap();
        assert_eq!(value["type"], "error");
    }
}
