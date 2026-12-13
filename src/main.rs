//! Pubcraft: desktop publishing. The window is a thin layer over `pubcraft-core`, which holds the
//! document, its layout, drawing, export and editing, and knows nothing about windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod backstage;
mod canvas;
mod commands;
mod control;
mod dialogs;
mod files;
mod icons;
mod keytips;
mod panes;
mod pictures;
mod proof;
mod ribbon;
#[cfg(test)]
mod smoke;
mod theme;
mod versions;
mod widgets;

use std::path::PathBuf;

use app::{App, Startup};

/// `[FILE] [--screenshot PNG] [--scene WHAT] [--control PORT]`
fn parse_args(args: impl Iterator<Item = String>) -> Startup {
    let mut out = Startup::default();
    let mut args = args.peekable();
    while let Some(a) = args.next() {
        let (name, inline) = match a.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n.to_owned(), Some(v.to_owned())),
            _ => (a.clone(), None),
        };
        match name.as_str() {
            "--screenshot" => out.screenshot = inline.or_else(|| args.next()).map(PathBuf::from),
            "--scene" => out.scene = inline.or_else(|| args.next()),
            "--control" => out.control = inline.or_else(|| args.next()).and_then(|p| p.parse().ok()),
            _ if !name.starts_with('-') => out.file = Some(PathBuf::from(a)),
            _ => {}
        }
    }
    out
}

fn main() -> eframe::Result {
    let startup = parse_args(std::env::args().skip(1));
    let snapshot = startup.screenshot.is_some();

    let choice = craft_window::Choice::probe(craft_window::Prefix::new("PUBCRAFT"));
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Pubcraft")
        .with_app_id("pubcraft")
        .with_inner_size([1360.0, 860.0])
        .with_min_inner_size([900.0, 600.0])
        .with_drag_and_drop(true);
    viewport = craft_window::decorate(viewport, choice.frame());
    if snapshot {
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }

    #[cfg(target_os = "macos")]
    let event_loop_builder: Option<eframe::EventLoopBuilderHook> = snapshot.then(|| -> eframe::EventLoopBuilderHook {
        Box::new(|builder| {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            builder.with_activate_ignoring_other_apps(false);
        })
    });
    #[cfg(not(target_os = "macos"))]
    let event_loop_builder: Option<eframe::EventLoopBuilderHook> = None;

    let options = eframe::NativeOptions { viewport, event_loop_builder, ..Default::default() };
    eframe::run_native(
        "Pubcraft",
        options,
        Box::new(move |cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            Ok(Box::new(App::new(&cc.egui_ctx, startup)))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_line_takes_both_spellings() {
        let p = |a: &[&str]| parse_args(a.iter().map(|s| (*s).to_owned()));
        let want = Startup { file: Some("a.pubx".into()), screenshot: Some("x.png".into()), scene: Some("tab=insert".into()), control: None };
        assert_eq!(p(&["a.pubx", "--screenshot", "x.png", "--scene", "tab=insert"]), want);
        assert_eq!(p(&["--screenshot=x.png", "--scene=tab=insert", "a.pubx"]), want);
        assert_eq!(p(&["--unknown"]), Startup::default());
        assert_eq!(p(&["--control", "5000"]).control, Some(5000));
        assert_eq!(p(&["--control=0", "a.pubx"]).control, Some(0));
    }
}
