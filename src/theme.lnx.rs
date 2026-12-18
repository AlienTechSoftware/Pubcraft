use std::ffi::OsStr;
use std::path::PathBuf;
use std::process::Command;

use super::{HighContrastPreference, parse_linux_high_contrast};

fn find_exe(name: &str, path: Option<&OsStr>) -> Option<PathBuf> {
    let dirs = path.map(std::env::split_paths).into_iter().flatten().filter(|p| p.is_absolute());
    dirs.chain(["/usr/bin", "/bin", "/usr/local/bin"].map(PathBuf::from)).map(|p| p.join(name)).find(|p| p.is_file())
}

fn run_exe(name: &str, args: &[&str]) -> Option<String> {
    let exe = find_exe(name, std::env::var_os("PATH").as_deref())?;
    let out = Command::new(exe).args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn portal_setting(key: &str) -> Option<String> {
    run_exe(
        "gdbus",
        &[
            "call",
            "--session",
            "--dest",
            "org.freedesktop.portal.Desktop",
            "--object-path",
            "/org/freedesktop/portal/desktop",
            "--method",
            "org.freedesktop.portal.Settings.ReadOne",
            "org.freedesktop.appearance",
            key,
        ],
    )
}

pub fn detect_system_high_contrast() -> HighContrastPreference {
    let gtk_env = std::env::var("GTK_THEME").ok();
    if let Some(theme) = gtk_env.as_deref() {
        let env_only = parse_linux_high_contrast(Some(theme), None, None, None, None);
        if env_only != HighContrastPreference::Off {
            return env_only;
        }
    }

    let portal_contrast = portal_setting("contrast");
    let portal_scheme = portal_setting("color-scheme");
    let from_portal = parse_linux_high_contrast(gtk_env.as_deref(), portal_contrast.as_deref(), portal_scheme.as_deref(), None, None);
    if from_portal != HighContrastPreference::Off {
        return from_portal;
    }

    let gsettings_hc = run_exe("gsettings", &["get", "org.gnome.desktop.a11y.interface", "high-contrast"]);
    let gsettings_theme = run_exe("gsettings", &["get", "org.gnome.desktop.interface", "gtk-theme"]);
    let gsettings_scheme = run_exe("gsettings", &["get", "org.gnome.desktop.interface", "color-scheme"]);

    let gtk_theme = gtk_env.as_deref().or(gsettings_theme.as_deref());
    parse_linux_high_contrast(gtk_theme, portal_contrast.as_deref(), portal_scheme.as_deref(), gsettings_hc.as_deref(), gsettings_scheme.as_deref())
}

pub fn text_scale() -> Option<u16> {
    let scale: f32 = run_exe("gsettings", &["get", "org.gnome.desktop.interface", "text-scaling-factor"])?.trim().parse().ok()?;
    scale.is_finite().then_some((scale * 100.0).round() as u16)
}
