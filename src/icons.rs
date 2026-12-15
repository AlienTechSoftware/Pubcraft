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
    ("select", icon_svg!(r#"<path d="M5 3l14 9-6.5 1.8L9 20z"/>"#)),
    ("textbox", icon_svg!(r#"<rect x="3" y="4" width="18" height="16" rx="1"/><path d="M8 9h8M12 9v7"/>"#)),
    ("picture", icon_svg!(r#"<rect x="3" y="4" width="18" height="16" rx="2"/><circle cx="8.5" cy="9.5" r="1.5"/><path d="M21 16l-5-5-8 8"/>"#)),
    ("table", icon_svg!(r#"<rect x="3" y="4" width="18" height="16" rx="1"/><path d="M3 10h18M3 15h18M9 4v16M15 4v16"/>"#)),
    (
        "points",
        icon_svg!(
            r#"<path d="M5 18C7 8 13 5 19 6"/><rect x="3" y="16" width="4" height="4"/><rect x="17" y="4" width="4" height="4"/><rect x="8" y="8" width="4" height="4"/>"#
        ),
    ),
    ("shapes", icon_svg!(r#"<rect x="3" y="3" width="9" height="9" rx="1"/><circle cx="15.5" cy="15.5" r="5.5"/>"#)),
    ("wordart", icon_svg!(r#"<path d="M4 17L9 6l5 11M5.8 13.5h6.4"/><path d="M15 17l2.5-7 2.5 7M15.8 14.5h3.4"/>"#)),
    (
        "block",
        icon_svg!(
            r#"<rect x="3" y="4" width="18" height="5" rx="1"/><rect x="3" y="12" width="8" height="8" rx="1"/><rect x="13" y="12" width="8" height="8" rx="1"/>"#
        ),
    ),
    (
        "calendar",
        icon_svg!(r#"<rect x="3" y="5" width="18" height="16" rx="2"/><path d="M3 10h18M8 3v4M16 3v4M7 14h2M11 14h2M15 14h2M7 18h2M11 18h2"/>"#),
    ),
    ("undo", icon_svg!(r#"<path d="M9 14L4 9l5-5"/><path d="M4 9h10a6 6 0 0 1 0 12h-3"/>"#)),
    ("redo", icon_svg!(r#"<path d="M15 14l5-5-5-5"/><path d="M20 9H10a6 6 0 0 0 0 12h3"/>"#)),
    ("save", icon_svg!(r#"<path d="M5 3h11l4 4v13a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1z"/><path d="M8 3v5h7V3M8 21v-6h8v6"/>"#)),
    ("open", icon_svg!(r#"<path d="M3 6a2 2 0 0 1 2-2h5l2 2h7a2 2 0 0 1 2 2v2H3V6z"/><path d="M3 10h18l-2 9H5l-2-9z"/>"#)),
    ("new", icon_svg!(r#"<path d="M6 3h8l4 4v14H6V3z"/><path d="M14 3v4h4M12 11v6M9 14h6"/>"#)),
    ("pdf", icon_svg!(r#"<path d="M6 3h8l4 4v14H6V3z"/><path d="M14 3v4h4M9 15h6M9 12h3"/>"#)),
    ("print", icon_svg!(r#"<path d="M7 8V3h10v5"/><rect x="3" y="8" width="18" height="9" rx="1"/><path d="M7 14h10v7H7z"/>"#)),
    ("cut", icon_svg!(r#"<circle cx="6" cy="18" r="2.5"/><circle cx="6" cy="6" r="2.5"/><path d="M8.2 7.5L19 17M8.2 16.5L19 7"/>"#)),
    ("copy", icon_svg!(r#"<rect x="8" y="8" width="12" height="13" rx="1"/><path d="M5 15H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h10a1 1 0 0 1 1 1v1"/>"#)),
    ("paste", icon_svg!(r#"<rect x="5" y="5" width="14" height="16" rx="1"/><path d="M9 3h6v3H9zM9 11h6M9 15h4"/>"#)),
    ("duplicate", icon_svg!(r#"<rect x="3" y="3" width="12" height="12" rx="1"/><rect x="9" y="9" width="12" height="12" rx="1"/>"#)),
    ("delete", icon_svg!(r#"<path d="M4 6h16M9 6V4h6v2M6 6l1 14h10l1-14M10 10v6M14 10v6"/>"#)),
    ("bold", icon_svg!(r#"<path d="M7 5h6a3.5 3.5 0 0 1 0 7H7V5zM7 12h7a3.5 3.5 0 0 1 0 7H7v-7z"/>"#)),
    ("italic", icon_svg!(r#"<path d="M11 5h7M6 19h7M14 5l-4 14"/>"#)),
    ("underline", icon_svg!(r#"<path d="M7 5v7a5 5 0 0 0 10 0V5M5 20h14"/>"#)),
    ("align_left", icon_svg!(r#"<path d="M4 6h16M4 10h10M4 14h16M4 18h11"/>"#)),
    ("align_center", icon_svg!(r#"<path d="M4 6h16M7 10h10M4 14h16M6 18h12"/>"#)),
    ("align_right", icon_svg!(r#"<path d="M4 6h16M10 10h10M4 14h16M9 18h11"/>"#)),
    ("align_justify", icon_svg!(r#"<path d="M4 6h16M4 10h16M4 14h16M4 18h16"/>"#)),
    (
        "bullets",
        icon_svg!(
            r#"<path d="M9 6h11M9 12h11M9 18h11"/><circle cx="4.5" cy="6" r="1"/><circle cx="4.5" cy="12" r="1"/><circle cx="4.5" cy="18" r="1"/>"#
        ),
    ),
    ("bring_front", icon_svg!(r#"<rect x="8" y="8" width="12" height="12" rx="1"/><path d="M4 14V5a1 1 0 0 1 1-1h9"/>"#)),
    ("send_back", icon_svg!(r#"<rect x="4" y="4" width="12" height="12" rx="1"/><path d="M20 10v9a1 1 0 0 1-1 1h-9"/>"#)),
    ("rotate", icon_svg!(r#"<path d="M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7"/>"#)),
    ("pages", icon_svg!(r#"<rect x="4" y="3" width="12" height="15" rx="1"/><path d="M8 21h11V7"/>"#)),
    ("add_page", icon_svg!(r#"<path d="M6 3h8l4 4v14H6V3z"/><path d="M12 10v6M9 13h6"/>"#)),
    ("spread", icon_svg!(r#"<rect x="2" y="5" width="9" height="14" rx="1"/><rect x="13" y="5" width="9" height="14" rx="1"/>"#)),
    ("single_page", icon_svg!(r#"<rect x="6" y="4" width="12" height="16" rx="1"/>"#)),
    ("guides", icon_svg!(r#"<rect x="3" y="4" width="18" height="16" rx="1"/><path d="M9 4v16M15 4v16M3 10h18"/>"#)),
    ("ruler", icon_svg!(r#"<rect x="3" y="7" width="18" height="10" rx="1"/><path d="M7 7v4M11 7v3M15 7v4M19 7v3"/>"#)),
    ("master", icon_svg!(r#"<rect x="4" y="4" width="16" height="16" rx="1"/><path d="M4 9h16M4 16h16"/>"#)),
    ("checker", icon_svg!(r#"<path d="M12 3l8 4v5c0 5-3.5 8-8 9-4.5-1-8-4-8-9V7l8-4z"/><path d="M9 12l2 2 4-4"/>"#)),
    ("zoom_in", icon_svg!(r#"<circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4M11 8v6M8 11h6"/>"#)),
    ("zoom_out", icon_svg!(r#"<circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4M8 11h6"/>"#)),
    ("zoom_fit", icon_svg!(r#"<path d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5"/>"#)),
    ("inspector", icon_svg!(r#"<rect x="3" y="4" width="18" height="16" rx="1"/><path d="M14 4v16M17 9h2M17 13h2"/>"#)),
    (
        "link_frame",
        icon_svg!(r#"<path d="M10 13a5 5 0 0 0 7.5.5l2-2a5 5 0 0 0-7-7l-1.5 1.5"/><path d="M14 11a5 5 0 0 0-7.5-.5l-2 2a5 5 0 0 0 7 7l1.5-1.5"/>"#),
    ),
    ("find", icon_svg!(r#"<circle cx="11" cy="11" r="6"/><path d="M20 20l-4.5-4.5"/>"#)),
    ("replace", icon_svg!(r#"<path d="M4 8h11l-3-3M20 16H9l3 3"/>"#)),
    ("brush", icon_svg!(r#"<path d="M4 4h12v5H4zM10 9v4h-1v7h3v-7h-1"/><path d="M16 6h4v5h-9"/>"#)),
    ("font_color", icon_svg!(r#"<path d="M6 17L12 4l6 13M8.3 12.5h7.4"/>"#)),
    ("highlight", icon_svg!(r#"<path d="M9 14l-3 3v3h4l2-2M9 14l7-9 4 3-8 9z"/>"#)),
    ("fill", icon_svg!(r#"<path d="M11 4l8 8-7 7-8-8z"/><path d="M4 11h15M20 15c1 2 1 4 0 4s-1-2 0-4"/>"#)),
    ("outline", icon_svg!(r#"<rect x="4" y="4" width="16" height="16" rx="1"/><path d="M15 9l-5 5-2 .8.8-2L14 8z"/>"#)),
    ("effects", icon_svg!(r#"<rect x="4" y="4" width="12" height="12" rx="1"/><path d="M20 8v12H8"/>"#)),
    (
        "strike",
        icon_svg!(
            r#"<path d="M16 6.5C15 5 13.500 4.500 12 4.500c-2.500 0-4 1.300-4 3.200 0 4.300 8.500 2.700 8.500 7.300 0 2.500-2 4-4.500 4-2 0-3.700-.8-4.500-2.500M4 12h16"/>"#
        ),
    ),
    ("numbers", icon_svg!(r#"<path d="M10 6h10M10 12h10M10 18h10M4 4.500h1.500V9M4 14h2l-2 3.500h2.200"/>"#)),
    ("indent_more", icon_svg!(r#"<path d="M4 5h16M11 10h9M11 14h9M4 19h16M4 9l3 3-3 3"/>"#)),
    ("indent_less", icon_svg!(r#"<path d="M4 5h16M11 10h9M11 14h9M4 19h16M7 9l-3 3 3 3"/>"#)),
    ("line_spacing", icon_svg!(r#"<path d="M11 6h9M11 12h9M11 18h9M5 5v14M3 7l2-2 2 2M3 17l2 2 2-2"/>"#)),
    ("pilcrow", icon_svg!(r#"<path d="M18 4h-8a4 4 0 0 0 0 8h3M13 4v16M17 4v16"/>"#)),
    ("grow", icon_svg!(r#"<path d="M3 18L8 6l5 12M4.800 14h6.400M17 9l2.500-3L22 9"/>"#)),
    ("shrink", icon_svg!(r#"<path d="M3 18L8 6l5 12M4.800 14h6.400M17 6l2.500 3L22 6"/>"#)),
    ("clear", icon_svg!(r#"<path d="M4 18L9 6l3 7M5.800 14h4"/><path d="M14 13l6 6M20 13l-6 6"/>"#)),
    ("styles", icon_svg!(r#"<path d="M5 18L10 5l5 13M6.800 13.500h6.400"/><path d="M17 5h4M17 9h4"/>"#)),
    ("wrap", icon_svg!(r#"<rect x="8" y="8" width="8" height="8"/><path d="M3 4h18M3 20h18M3 8h2M3 12h2M3 16h2M19 8h2M19 12h2M19 16h2"/>"#)),
    ("align", icon_svg!(r#"<path d="M4 3v18"/><rect x="7" y="5" width="12" height="5"/><rect x="7" y="14" width="7" height="5"/>"#)),
    ("group", icon_svg!(r#"<rect x="4" y="4" width="9" height="9"/><rect x="11" y="11" width="9" height="9"/>"#)),
    ("ungroup", icon_svg!(r#"<rect x="3" y="3" width="8" height="8"/><rect x="13" y="13" width="8" height="8"/>"#)),
    ("flip_h", icon_svg!(r#"<path d="M12 3v18M9 7l-5 10h5zM15 7l5 10h-5z"/>"#)),
    ("lock", icon_svg!(r#"<rect x="5" y="11" width="14" height="9" rx="1"/><path d="M8 11V7a4 4 0 0 1 8 0v4"/>"#)),
    (
        "link",
        icon_svg!(
            r#"<path d="M10 13a5 5 0 0 0 7.500.5l2-2a5 5 0 0 0-7-7l-1.500 1.500"/><path d="M14 11a5 5 0 0 0-7.500-.5l-2 2a5 5 0 0 0 7 7l1.500-1.500"/>"#
        ),
    ),
    ("unlink", icon_svg!(r#"<path d="M15 7h2a5 5 0 0 1 0 10h-2M9 17H7A5 5 0 0 1 7 7h2M4 4l16 16"/>"#)),
    ("bookmark", icon_svg!(r#"<path d="M7 3h10v18l-5-4-5 4z"/>"#)),
    ("symbol", icon_svg!(r#"<path d="M5 20h5v-3a7 7 0 1 1 4 0v3h5"/>"#)),
    ("date", icon_svg!(r#"<rect x="3" y="5" width="18" height="16" rx="2"/><path d="M3 10h18M8 3v4M16 3v4M12 13v3l2 1"/>"#)),
    ("file_text", icon_svg!(r#"<path d="M6 3h8l4 4v14H6zM14 3v4h4M9 11h6M9 14h6M9 17h4"/>"#)),
    ("qr", icon_svg!(r#"<path d="M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h2v2h-2zM18 14h2M14 18v2M18 18h2v2h-2z"/>"#)),
    ("border", icon_svg!(r#"<rect x="3" y="3" width="18" height="18"/><rect x="7" y="7" width="10" height="10"/>"#)),
    ("megaphone", icon_svg!(r#"<path d="M4 10v4h3l9 5V5l-9 5zM19 9v6"/>"#)),
    ("header", icon_svg!(r#"<rect x="4" y="3" width="16" height="18" rx="1"/><path d="M4 8h16"/>"#)),
    ("footer", icon_svg!(r#"<rect x="4" y="3" width="16" height="18" rx="1"/><path d="M4 16h16"/>"#)),
    ("page_number", icon_svg!(r#"<rect x="4" y="3" width="16" height="18" rx="1"/><path d="M10 13h4M10 16h4M11.500 11l-1 7M14 11l-1 7"/>"#)),
    ("template", icon_svg!(r#"<rect x="4" y="3" width="16" height="18" rx="1"/><path d="M7 7h10M7 11h4v6H7zM14 11h3M14 14h3M14 17h3"/>"#)),
    ("margins", icon_svg!(r#"<rect x="4" y="3" width="16" height="18" rx="1"/><path d="M7 3v18M17 3v18M4 6h16M4 18h16"/>"#)),
    ("orientation", icon_svg!(r#"<rect x="3" y="4" width="10" height="14"/><path d="M15 10h6v10H9"/>"#)),
    ("size", icon_svg!(r#"<rect x="4" y="3" width="16" height="18" rx="1"/><path d="M8 12h8M8 12l2-2M8 12l2 2M16 12l-2-2M16 12l-2 2"/>"#)),
    (
        "palette",
        icon_svg!(
            r#"<path d="M12 3a9 9 0 1 0 0 18c1.500 0 2-1 1.500-2-.8-1.700.3-3 2-3H18a3 3 0 0 0 3-3c0-5.500-4-10-9-10z"/><circle cx="8" cy="10" r="1"/><circle cx="12" cy="7.500" r="1"/><circle cx="16" cy="10" r="1"/>"#
        ),
    ),
    ("fonts", icon_svg!(r#"<path d="M4 19L10 5l6 14M6 14.500h8"/><path d="M18 19v-8M15.500 11h5"/>"#)),
    ("background", icon_svg!(r#"<rect x="3" y="4" width="18" height="16" rx="1"/><path d="M3 14l5-5 6 6 3-3 4 4"/>"#)),
    ("envelope", icon_svg!(r#"<rect x="3" y="5" width="18" height="14" rx="1"/><path d="M3 7l9 7 9-7"/>"#)),
    (
        "people",
        icon_svg!(r#"<circle cx="9" cy="8" r="3"/><path d="M3 20c0-4 2.500-6 6-6s6 2 6 6M16 5.500a3 3 0 0 1 0 5M17 14c2.500.5 4 2.500 4 6"/>"#),
    ),
    ("field", icon_svg!(r#"<path d="M8 6l-4 6 4 6M16 6l4 6-4 6M11 9h2M11 15h2M12 9v6"/>"#)),
    ("preview", icon_svg!(r#"<path d="M2 12s4-7 10-7 10 7 10 7-4 7-10 7S2 12 2 12z"/><circle cx="12" cy="12" r="3"/>"#)),
    ("finish", icon_svg!(r#"<path d="M5 4v17M5 5h13l-3 4 3 4H5"/>"#)),
    ("first", icon_svg!(r#"<path d="M6 5v14M18 5l-9 7 9 7z"/>"#)),
    ("prev", icon_svg!(r#"<path d="M16 5l-9 7 9 7z"/>"#)),
    ("next", icon_svg!(r#"<path d="M8 5l9 7-9 7z"/>"#)),
    ("last", icon_svg!(r#"<path d="M18 5v14M6 5l9 7-9 7z"/>"#)),
    ("spelling", icon_svg!(r#"<path d="M4 13L8 4l4 9M5.500 10h5M14 17l3 3 5-7"/>"#)),
    ("thesaurus", icon_svg!(r#"<path d="M5 3h13v18H6a2 2 0 0 1-2-2V4z"/><path d="M4 18h14M8 7h6M8 10h6"/>"#)),
    ("language", icon_svg!(r#"<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c3 3 3 15 0 18M12 3c-3 3-3 15 0 18"/>"#)),
    ("count", icon_svg!(r#"<path d="M5 4h14M5 8h14M5 12h8M14 20v-5M17 20v-8M20 20v-3"/>"#)),
    ("graphics", icon_svg!(r#"<rect x="3" y="5" width="13" height="11"/><path d="M7 20h14V9M3 13l4-4 5 5"/>"#)),
    ("baselines", icon_svg!(r#"<path d="M4 6h16M4 11h16M4 16h16M4 21h16" stroke-dasharray="2 2"/>"#)),
    ("zoom_width", icon_svg!(r#"<path d="M3 5v14M21 5v14M6 12h12M8 10l-2 2 2 2M16 10l2 2-2 2"/>"#)),
    ("crop", icon_svg!(r#"<path d="M7 2v15h15M2 7h15v15"/>"#)),
    ("brightness", icon_svg!(r#"<circle cx="12" cy="12" r="4"/><path d="M12 2v3M12 19v3M2 12h3M19 12h3M5 5l2 2M17 17l2 2M19 5l-2 2M7 17l-2 2"/>"#)),
    ("contrast", icon_svg!(r#"<circle cx="12" cy="12" r="8"/><path d="M12 4v16M12 8h6.500M12 12h8M12 16h6.500"/>"#)),
    ("recolor", icon_svg!(r#"<rect x="3" y="4" width="18" height="16" rx="1"/><path d="M12 4v16M14 8h5M14 12h5M14 16h5"/>"#)),
    ("compress", icon_svg!(r#"<path d="M4 9h5V4M20 9h-5V4M4 15h5v5M20 15h-5v5"/>"#)),
    ("reset", icon_svg!(r#"<path d="M4 12a8 8 0 1 0 3-6.200M4 4v5h5"/>"#)),
    ("caption", icon_svg!(r#"<rect x="4" y="3" width="16" height="12"/><path d="M6 19h12"/>"#)),
    ("swap", icon_svg!(r#"<path d="M4 8h14l-3-3M20 16H6l3 3"/>"#)),
    ("columns", icon_svg!(r#"<path d="M4 5h6M4 9h6M4 13h6M4 17h6M14 5h6M14 9h6M14 13h6M14 17h6"/>"#)),
    ("direction", icon_svg!(r#"<path d="M5 18L9 7l4 11M6.500 14h5M18 5v13M16 16l2 2 2-2"/>"#)),
    ("fit", icon_svg!(r#"<rect x="3" y="5" width="18" height="14"/><path d="M7 12h10M9 10l-2 2 2 2M15 10l2 2-2 2"/>"#)),
    ("hyphen", icon_svg!(r#"<path d="M4 16L8 6l4 10M5.500 13h5M15 12h5"/>"#)),
    ("typography", icon_svg!(r#"<path d="M3 18h4M5 18V9a4 4 0 0 1 6-3M3 11h8M13 18h6M16 18v-8h-3M11 11h3M16 6v.5M11 6v12"/>"#)),
    ("drop_cap", icon_svg!(r#"<path d="M4 14L8 4l4 10M5.500 11h5M15 5h6M15 9h6M15 13h6M4 18h17"/>"#)),
    ("valign_top", icon_svg!(r#"<path d="M4 4h16M8 8h8M8 11h8"/>"#)),
    ("valign_mid", icon_svg!(r#"<path d="M4 4h16M4 20h16M8 10.500h8M8 13.500h8"/>"#)),
    ("valign_bottom", icon_svg!(r#"<path d="M4 20h16M8 13h8M8 16h8"/>"#)),
    ("insert_row", icon_svg!(r#"<rect x="3" y="4" width="18" height="8"/><path d="M12 15v6M9 18h6"/>"#)),
    ("insert_col", icon_svg!(r#"<rect x="4" y="3" width="8" height="18"/><path d="M15 12h6M18 9v6"/>"#)),
    ("delete_row", icon_svg!(r#"<rect x="3" y="4" width="18" height="8"/><path d="M9 18h6"/>"#)),
    ("delete_col", icon_svg!(r#"<rect x="4" y="3" width="8" height="18"/><path d="M15 12h6"/>"#)),
    ("merge", icon_svg!(r#"<rect x="3" y="5" width="18" height="14"/><path d="M6 12h4M8 10l2 2-2 2M18 12h-4M16 10l-2 2 2 2"/>"#)),
    ("split", icon_svg!(r#"<rect x="3" y="5" width="18" height="14"/><path d="M12 5v14"/>"#)),
    ("diagonal", icon_svg!(r#"<rect x="3" y="5" width="18" height="14"/><path d="M3 5l18 14"/>"#)),
    ("borders", icon_svg!(r#"<rect x="4" y="4" width="16" height="16"/><path d="M12 4v16M4 12h16"/>"#)),
    ("image", icon_svg!(r#"<rect x="3" y="4" width="18" height="16" rx="2"/><circle cx="8.500" cy="9.500" r="1.500"/><path d="M21 16l-5-5-8 8"/>"#)),
    ("web", icon_svg!(r#"<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c3 3 3 15 0 18M12 3c-3 3-3 15 0 18"/>"#)),
    ("pack", icon_svg!(r#"<path d="M4 7l8-4 8 4v10l-8 4-8-4zM4 7l8 4 8-4M12 11v10"/>"#)),
    ("warning", icon_svg!(r#"<path d="M12 4L3 20h18zM12 10v5M12 17v.5"/>"#)),
    ("info", icon_svg!(r#"<circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 7.500v.5"/>"#)),
    ("object", icon_svg!(r#"<rect x="5" y="5" width="14" height="14"/><path d="M3 5h4M5 3v4M17 19h4M19 17v4"/>"#)),
    ("spacing", icon_svg!(r#"<path d="M5 4v16M19 4v16M8 12h8M10 10l-2 2 2 2M14 10l2 2-2 2"/>"#)),
    ("text_fx", icon_svg!(r#"<path d="M6 18L12 5l6 13M8.300 13.500h7.400"/><path d="M19 4v4M17 6h4"/>"#)),
    ("macros", icon_svg!(r#"<rect x="4" y="4" width="16" height="16" rx="2"/><path d="M10 9l5 3-5 3z"/>"#)),
    (
        "discord",
        icon_svg!(
            r#"<path d="M6.5 6.5C9 5.2 15 5.2 17.5 6.5c2 2.7 2.9 6.7 2 10.5-1.5 1.2-3 1.7-4.5 1.4l-1-1.5c-1.3.3-2.7.3-4 0l-1 1.5c-1.5.3-3-.2-4.5-1.4-.9-3.8 0-7.8 2-10.5z"/><circle cx="9.2" cy="12" r="1.3"/><circle cx="14.8" cy="12" r="1.3"/>"#
        ),
    ),
];

pub fn icon_set() -> &'static SvgIconSet {
    static SET: OnceLock<SvgIconSet> = OnceLock::new();
    SET.get_or_init(|| {
        SvgIconSet::new(CATALOG, SvgStyle { current_color: "#ffffff", stroke_width: Some("1.9") }, "bytes://pubcraft/icons/", "select")
    })
}

/// Whether there is a picture of that name; the tests check the ones the ribbon asks for.
#[cfg(test)]
pub fn exists(name: &str) -> bool {
    CATALOG.iter().any(|(n, _)| *n == name)
}

pub fn icon_source(name: &str) -> ImageSource<'static> {
    #[cfg(test)]
    assert!(exists(name), "there is no icon called {name}");
    icon_set().source(name)
}
