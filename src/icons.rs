use std::sync::OnceLock;

use craft_ui::icons::{SvgIconSet, SvgStyle};
use egui::ImageSource;

macro_rules! icon_svg {
    ($body:literal) => {
        concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">"#,
            $body,
            r#"</svg>"#
        )
        .as_bytes()
    };
}

static CATALOG: &[(&str, &[u8])] = &[
    (
        "select",
        icon_svg!(r#"<path d="M5 3l14 9-6.5 1.8L9 20z"/>"#),
    ),
    (
        "textbox",
        icon_svg!(r#"<rect x="3" y="4" width="18" height="16" rx="1"/><path d="M8 9h8M12 9v7"/>"#),
    ),
    (
        "picture",
        icon_svg!(
            r#"<rect x="3" y="4" width="18" height="16" rx="2"/><circle cx="8.5" cy="9.5" r="1.5"/><path d="M21 16l-5-5-8 8"/>"#
        ),
    ),
    (
        "table",
        icon_svg!(
            r#"<rect x="3" y="4" width="18" height="16" rx="1"/><path d="M3 10h18M3 15h18M9 4v16M15 4v16"/>"#
        ),
    ),
    (
        "shapes",
        icon_svg!(
            r#"<rect x="3" y="3" width="9" height="9" rx="1"/><circle cx="15.5" cy="15.5" r="5.5"/>"#
        ),
    ),
    (
        "wordart",
        icon_svg!(
            r#"<path d="M4 17L9 6l5 11M5.8 13.5h6.4"/><path d="M15 17l2.5-7 2.5 7M15.8 14.5h3.4"/>"#
        ),
    ),
    (
        "block",
        icon_svg!(
            r#"<rect x="3" y="4" width="18" height="5" rx="1"/><rect x="3" y="12" width="8" height="8" rx="1"/><rect x="13" y="12" width="8" height="8" rx="1"/>"#
        ),
    ),
    (
        "calendar",
        icon_svg!(
            r#"<rect x="3" y="5" width="18" height="16" rx="2"/><path d="M3 10h18M8 3v4M16 3v4M7 14h2M11 14h2M15 14h2M7 18h2M11 18h2"/>"#
        ),
    ),
    (
        "undo",
        icon_svg!(r#"<path d="M9 14L4 9l5-5"/><path d="M4 9h10a6 6 0 0 1 0 12h-3"/>"#),
    ),
    (
        "redo",
        icon_svg!(r#"<path d="M15 14l5-5-5-5"/><path d="M20 9H10a6 6 0 0 0 0 12h3"/>"#),
    ),
    (
        "save",
        icon_svg!(
            r#"<path d="M5 3h11l4 4v13a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1z"/><path d="M8 3v5h7V3M8 21v-6h8v6"/>"#
        ),
    ),
    (
        "open",
        icon_svg!(
            r#"<path d="M3 6a2 2 0 0 1 2-2h5l2 2h7a2 2 0 0 1 2 2v2H3V6z"/><path d="M3 10h18l-2 9H5l-2-9z"/>"#
        ),
    ),
    (
        "new",
        icon_svg!(r#"<path d="M6 3h8l4 4v14H6V3z"/><path d="M14 3v4h4M12 11v6M9 14h6"/>"#),
    ),
    (
        "pdf",
        icon_svg!(r#"<path d="M6 3h8l4 4v14H6V3z"/><path d="M14 3v4h4M9 15h6M9 12h3"/>"#),
    ),
    (
        "print",
        icon_svg!(
            r#"<path d="M7 8V3h10v5"/><rect x="3" y="8" width="18" height="9" rx="1"/><path d="M7 14h10v7H7z"/>"#
        ),
    ),
    (
        "cut",
        icon_svg!(
            r#"<circle cx="6" cy="18" r="2.5"/><circle cx="6" cy="6" r="2.5"/><path d="M8.2 7.5L19 17M8.2 16.5L19 7"/>"#
        ),
    ),
    (
        "copy",
        icon_svg!(
            r#"<rect x="8" y="8" width="12" height="13" rx="1"/><path d="M5 15H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h10a1 1 0 0 1 1 1v1"/>"#
        ),
    ),
    (
        "paste",
        icon_svg!(
            r#"<rect x="5" y="5" width="14" height="16" rx="1"/><path d="M9 3h6v3H9zM9 11h6M9 15h4"/>"#
        ),
    ),
    (
        "duplicate",
        icon_svg!(
            r#"<rect x="3" y="3" width="12" height="12" rx="1"/><rect x="9" y="9" width="12" height="12" rx="1"/>"#
        ),
    ),
    (
        "delete",
        icon_svg!(r#"<path d="M4 6h16M9 6V4h6v2M6 6l1 14h10l1-14M10 10v6M14 10v6"/>"#),
    ),
    (
        "bold",
        icon_svg!(r#"<path d="M7 5h6a3.5 3.5 0 0 1 0 7H7V5zM7 12h7a3.5 3.5 0 0 1 0 7H7v-7z"/>"#),
    ),
    (
        "italic",
        icon_svg!(r#"<path d="M11 5h7M6 19h7M14 5l-4 14"/>"#),
    ),
    (
        "underline",
        icon_svg!(r#"<path d="M7 5v7a5 5 0 0 0 10 0V5M5 20h14"/>"#),
    ),
    (
        "align_left",
        icon_svg!(r#"<path d="M4 6h16M4 10h10M4 14h16M4 18h11"/>"#),
    ),
    (
        "align_center",
        icon_svg!(r#"<path d="M4 6h16M7 10h10M4 14h16M6 18h12"/>"#),
    ),
    (
        "align_right",
        icon_svg!(r#"<path d="M4 6h16M10 10h10M4 14h16M9 18h11"/>"#),
    ),
    (
        "align_justify",
        icon_svg!(r#"<path d="M4 6h16M4 10h16M4 14h16M4 18h16"/>"#),
    ),
    (
        "bullets",
        icon_svg!(
            r#"<path d="M9 6h11M9 12h11M9 18h11"/><circle cx="4.5" cy="6" r="1"/><circle cx="4.5" cy="12" r="1"/><circle cx="4.5" cy="18" r="1"/>"#
        ),
    ),
    (
        "bring_front",
        icon_svg!(
            r#"<rect x="8" y="8" width="12" height="12" rx="1"/><path d="M4 14V5a1 1 0 0 1 1-1h9"/>"#
        ),
    ),
    (
        "send_back",
        icon_svg!(
            r#"<rect x="4" y="4" width="12" height="12" rx="1"/><path d="M20 10v9a1 1 0 0 1-1 1h-9"/>"#
        ),
    ),
    (
        "rotate",
        icon_svg!(r#"<path d="M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7"/>"#),
    ),
    (
        "pages",
        icon_svg!(r#"<rect x="4" y="3" width="12" height="15" rx="1"/><path d="M8 21h11V7"/>"#),
    ),
    (
        "add_page",
        icon_svg!(r#"<path d="M6 3h8l4 4v14H6V3z"/><path d="M12 10v6M9 13h6"/>"#),
    ),
    (
        "spread",
        icon_svg!(
            r#"<rect x="2" y="5" width="9" height="14" rx="1"/><rect x="13" y="5" width="9" height="14" rx="1"/>"#
        ),
    ),
    (
        "single_page",
        icon_svg!(r#"<rect x="6" y="4" width="12" height="16" rx="1"/>"#),
    ),
    (
        "guides",
        icon_svg!(
            r#"<rect x="3" y="4" width="18" height="16" rx="1"/><path d="M9 4v16M15 4v16M3 10h18"/>"#
        ),
    ),
    (
        "ruler",
        icon_svg!(
            r#"<rect x="3" y="7" width="18" height="10" rx="1"/><path d="M7 7v4M11 7v3M15 7v4M19 7v3"/>"#
        ),
    ),
    (
        "master",
        icon_svg!(
            r#"<rect x="4" y="4" width="16" height="16" rx="1"/><path d="M4 9h16M4 16h16"/>"#
        ),
    ),
    (
        "checker",
        icon_svg!(
            r#"<path d="M12 3l8 4v5c0 5-3.5 8-8 9-4.5-1-8-4-8-9V7l8-4z"/><path d="M9 12l2 2 4-4"/>"#
        ),
    ),
    (
        "zoom_in",
        icon_svg!(r#"<circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4M11 8v6M8 11h6"/>"#),
    ),
    (
        "zoom_out",
        icon_svg!(r#"<circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4M8 11h6"/>"#),
    ),
    (
        "zoom_fit",
        icon_svg!(r#"<path d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5"/>"#),
    ),
    (
        "inspector",
        icon_svg!(
            r#"<rect x="3" y="4" width="18" height="16" rx="1"/><path d="M14 4v16M17 9h2M17 13h2"/>"#
        ),
    ),
    (
        "link_frame",
        icon_svg!(
            r#"<path d="M10 13a5 5 0 0 0 7.5.5l2-2a5 5 0 0 0-7-7l-1.5 1.5"/><path d="M14 11a5 5 0 0 0-7.5-.5l-2 2a5 5 0 0 0 7 7l1.5-1.5"/>"#
        ),
    ),
];

pub fn icon_set() -> &'static SvgIconSet {
    static SET: OnceLock<SvgIconSet> = OnceLock::new();
    SET.get_or_init(|| {
        SvgIconSet::new(
            CATALOG,
            SvgStyle {
                current_color: "#ffffff",
                stroke_width: Some("1.9"),
            },
            "bytes://mspub-clone/icons/",
            "select",
        )
    })
}

pub fn icon_source(name: &str) -> ImageSource<'static> {
    icon_set().source(name)
}
