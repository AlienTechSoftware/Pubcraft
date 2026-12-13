#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod canvas;
mod checker;
mod commands;
mod icons;
mod model;
mod pdf_export;
mod text_layout;
mod theme;
mod ui;

use std::path::PathBuf;

use ui::PublisherApp;

fn parse_screenshot_arg() -> Option<PathBuf> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--screenshot"
            && let Some(path) = args.next()
        {
            return Some(PathBuf::from(path));
        }
        if let Some(rest) = arg.strip_prefix("--screenshot=") {
            return Some(PathBuf::from(rest));
        }
    }
    None
}

fn main() -> eframe::Result {
    let screenshot_target = parse_screenshot_arg();
    let is_screenshot = screenshot_target.is_some();

    let choice = craft_window::Choice::probe(craft_window::Prefix::new("MSPUB"));
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Publisher — Craft")
        .with_inner_size([1360.0, 860.0])
        .with_min_inner_size([900.0, 600.0]);
    viewport = craft_window::decorate(viewport, choice.frame());

    if is_screenshot {
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }

    #[cfg(target_os = "macos")]
    let event_loop_builder: Option<eframe::EventLoopBuilderHook> = if is_screenshot {
        Some(Box::new(|builder| {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            builder.with_activate_ignoring_other_apps(false);
        }))
    } else {
        None
    };

    #[cfg(not(target_os = "macos"))]
    let event_loop_builder: Option<eframe::EventLoopBuilderHook> = None;

    let options = eframe::NativeOptions {
        viewport,
        event_loop_builder,
        ..Default::default()
    };

    eframe::run_native(
        "Craft Publisher",
        options,
        Box::new(move |cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            Ok(Box::new(PublisherApp::new(screenshot_target)))
        }),
    )
}
