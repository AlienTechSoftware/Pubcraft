use std::os::windows::process::CommandExt;
use std::process::Command;

use super::{HighContrastPreference, parse_windows_high_contrast};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn reg_query(key: &str, value: &str) -> Option<String> {
    let out = Command::new("reg").args(["query", key, "/v", value]).creation_flags(CREATE_NO_WINDOW).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn detect_system_high_contrast() -> HighContrastPreference {
    let Some(flags) = reg_query(r"HKCU\Control Panel\Accessibility\HighContrast", "Flags") else {
        return HighContrastPreference::Off;
    };
    let window = reg_query(r"HKCU\Control Panel\Colors", "Window");
    parse_windows_high_contrast(&flags, window.as_deref())
}

pub fn text_scale() -> Option<u16> {
    super::windows_text_scale(&reg_query(r"HKCU\Software\Microsoft\Accessibility", "TextScaleFactor")?)
}
