//! Create a Desktop shortcut on first launch. An existing shortcut is left alone.

use std::path::Path;
#[cfg(windows)]
use std::os::windows::process::CommandExt;

fn ps_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

/// Returns `true` when a shortcut was created, `false` when one already existed.
pub fn ensure_desktop_shortcut(desktop: &Path, exe: &Path) -> Result<bool, String> {
    let link = desktop.join("Wallpaper Studio.lnk");
    if link.exists() {
        return Ok(false);
    }

    let link = ps_quote(&link.to_string_lossy());
    let target = ps_quote(&exe.to_string_lossy());
    let workdir = exe
        .parent()
        .map(|path| ps_quote(&path.to_string_lossy()))
        .unwrap_or_else(|| target.clone());
    let icon = ps_quote(&format!("{},0", exe.to_string_lossy()));
    let script = format!(
        "$ws = New-Object -ComObject WScript.Shell; \
         $sc = $ws.CreateShortcut({link}); \
         $sc.TargetPath = {target}; \
         $sc.WorkingDirectory = {workdir}; \
         $sc.IconLocation = {icon}; \
         $sc.Description = 'Wallpaper Studio'; \
         $sc.Save()"
    );

    let mut command = std::process::Command::new("powershell.exe");
    command.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW

    let status = command
        .status()
        .map_err(|e| format!("could not create desktop shortcut: {e}"))?;
    if !status.success() {
        return Err("could not create desktop shortcut".to_string());
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn existing_shortcut_is_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let link = dir.path().join("Wallpaper Studio.lnk");
        std::fs::write(&link, b"existing").unwrap();

        assert!(!ensure_desktop_shortcut(dir.path(), Path::new("C:\\app.exe")).unwrap());
        assert_eq!(std::fs::read(&link).unwrap(), b"existing");
    }
}
