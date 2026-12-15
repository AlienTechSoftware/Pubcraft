use std::process::Command;

use super::{HighContrastPreference, parse_macos_high_contrast};

fn defaults_read(domain: &str, key: &str) -> Option<String> {
    let out = Command::new("defaults").args(["read", domain, key]).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn detect_system_high_contrast() -> HighContrastPreference {
    let increase = defaults_read("com.apple.universalaccess", "increaseContrast");
    let style = defaults_read("-g", "AppleInterfaceStyle");
    parse_macos_high_contrast(increase.as_deref(), style.as_deref())
}
