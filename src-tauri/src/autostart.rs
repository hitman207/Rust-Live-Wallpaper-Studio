//! Start-with-Windows registration through the per-user Run key.

use std::path::Path;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};

const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "Wallpaper Studio";
/// Passed by Windows startup so the app opens hidden in the tray.
pub const AUTOSTART_ARG: &str = "--autostart";

/// Command line stored in the Run value: quoted exe path plus the hidden-launch flag.
pub fn startup_command(exe: &Path) -> String {
    format!("\"{}\" {AUTOSTART_ARG}", exe.display())
}

pub fn is_autostart_launch<I>(args: I) -> bool
where
    I: IntoIterator<Item = String>,
{
    args.into_iter().any(|arg| arg == AUTOSTART_ARG)
}

fn reg(args: &[&str]) -> Result<std::process::Output, String> {
    let mut command = Command::new("reg.exe");
    command.args(args).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    command
        .output()
        .map_err(|error| format!("could not run reg.exe: {error}"))
}

/// Add or remove the current user's startup entry. Idempotent.
pub fn set_enabled(enabled: bool, exe: &Path) -> Result<(), String> {
    let exists = reg(&["query", RUN_KEY, "/v", VALUE_NAME])
        .map(|output| output.status.success())
        .unwrap_or(false);
    if enabled {
        let value = startup_command(exe);
        let output = reg(&[
            "add", RUN_KEY, "/v", VALUE_NAME, "/t", "REG_SZ", "/d", &value, "/f",
        ])?;
        if !output.status.success() {
            return Err("could not enable start with Windows".to_string());
        }
    } else if exists {
        let output = reg(&["delete", RUN_KEY, "/v", VALUE_NAME, "/f"])?;
        if !output.status.success() {
            return Err("could not disable start with Windows".to_string());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_command_quotes_exe_and_requests_hidden_launch() {
        let command = startup_command(Path::new(
            r"C:\Program Files\Wallpaper Studio\Wallpaper Studio.exe",
        ));
        assert_eq!(
            command,
            r#""C:\Program Files\Wallpaper Studio\Wallpaper Studio.exe" --autostart"#
        );
    }

    #[test]
    fn autostart_launch_flag_is_recognized() {
        assert!(is_autostart_launch(
            ["app.exe", "--autostart"].map(String::from)
        ));
        assert!(!is_autostart_launch(
            ["app.exe", "--other"].map(String::from)
        ));
    }
}
