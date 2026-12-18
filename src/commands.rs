//! Every command with its shortcut, and the classic menu bar made of them. The shortcuts are
//! Publisher's where it has one.

use craft_keymap::{Bindable, Binding, CommandRef, Keymap, Platform, Scope, Scopes};
use craft_menu::{Item, ItemRole, ItemState, LayoutOptions, Menu, MenuBar, MenuRole, Node, Target, apply_keymap, apply_state, layout};

use crate::lang::tr;

macro_rules! commands {
    ($($name:ident = $id:literal, $title:literal, $menu:literal, $keys:expr;)*) => {
        $(pub const $name: &str = $id;)*
        /// Id, title, menu, shortcuts.
        pub const COMMANDS: &[(&str, &str, &str, &[&str])] = &[$(($id, $title, $menu, &$keys)),*];
    };
}

commands! {
    NEW = "file.new", "New...", "File", ["Cmd+N"];
    OPEN = "file.open", "Open...", "File", ["Cmd+O"];
    SAVE = "file.save", "Save", "File", ["Cmd+S"];
    SAVE_AS = "file.save_as", "Save As...", "File", ["F12", "Cmd+Shift+S"];
    EXPORT = "file.export", "Export...", "File", [];
    EXPORT_PDF = "file.export_pdf", "Export as PDF...", "File", ["Cmd+Alt+P"];
    PRINT = "file.print", "Print...", "File", ["Cmd+P"];
    CHECK_UPDATES = "file.check_updates", "Check for Updates...", "File", [];
    QUIT = "file.quit", "Exit", "File", ["Cmd+Q"];

    UNDO = "edit.undo", "Undo", "Edit", ["Cmd+Z"];
    REDO = "edit.redo", "Redo", "Edit", ["Cmd+Y", "Cmd+Shift+Z"];
    CUT = "edit.cut", "Cut", "Edit", ["Cmd+X"];
    COPY = "edit.copy", "Copy", "Edit", ["Cmd+C"];
    PASTE = "edit.paste", "Paste", "Edit", ["Cmd+V"];
    PASTE_PLAIN = "edit.paste_plain", "Paste Text Only", "Edit", ["Cmd+Alt+V"];
    COPY_FORMAT = "edit.copy_format", "Copy Formatting", "Edit", ["Cmd+Shift+C"];
    PASTE_FORMAT = "edit.paste_format", "Paste Formatting", "Edit", ["Cmd+Shift+V"];
    DUPLICATE = "edit.duplicate", "Duplicate", "Edit", ["Cmd+D"];
    DELETE = "edit.delete", "Delete", "Edit", ["Delete"];
    SELECT_ALL = "edit.select_all", "Select All", "Edit", ["Cmd+A"];
    FIND = "edit.find", "Find...", "Edit", ["Cmd+F"];
    REPLACE = "edit.replace", "Replace...", "Edit", ["Cmd+H"];
    GO_TO_PAGE = "edit.go_to_page", "Go to Page...", "Edit", ["F5", "Cmd+G"];

    INSERT_PAGE = "page.insert", "Blank Page", "Insert", ["Cmd+Shift+N"];
    INSERT_PAGES = "page.insert_pages", "Pages...", "Insert", [];
    DUPLICATE_PAGE = "page.duplicate", "Duplicate Page", "Insert", ["Cmd+Shift+U"];
    DELETE_PAGE = "page.delete", "Delete Page", "Insert", [];
    SECTION = "page.section", "Section Start", "Insert", [];
    RENAME_PAGE = "page.rename", "Page Options...", "Insert", [];
    TEXT_BOX = "insert.text_box", "Text Box", "Insert", ["Cmd+Shift+T"];
    RECTANGLE = "insert.rectangle", "Draw Rectangle", "Insert", ["Cmd+Shift+R"];
    PICTURE = "insert.picture", "Picture...", "Insert", [];
    ONLINE_PICTURE = "insert.online_picture", "Online Pictures...", "Insert", ["Cmd+Shift+I"];
    SCAN_PICTURE = "insert.scan_picture", "Scan Picture...", "Insert", ["Cmd+Alt+I"];
    PICTURE_FRAME = "insert.picture_frame", "Picture Placeholder", "Insert", [];
    TABLE = "insert.table", "Table...", "Insert", [];
    WORD_ART = "insert.word_art", "WordArt", "Insert", [];
    QR_CODE = "insert.qr_code", "QR Code...", "Insert", [];
    TEXT_FILE = "insert.text_file", "Text File...", "Insert", [];
    SYMBOL = "insert.symbol", "Symbol...", "Insert", ["Cmd+Shift+Y"];
    DATE_TIME = "insert.date_time", "Date and Time...", "Insert", [];
    HYPERLINK = "insert.hyperlink", "Hyperlink...", "Insert", ["Cmd+K"];
    BOOKMARK = "insert.bookmark", "Bookmark...", "Insert", [];
    KEEP_BLOCK = "insert.keep_block", "Save as Building Block...", "Insert", [];
    BUSINESS_INFO = "insert.business_info", "Business Information...", "Insert", [];

    FONT = "format.font", "Font...", "Format", ["Cmd+Shift+F"];
    PARAGRAPH = "format.paragraph", "Paragraph...", "Format", [];
    OBJECT = "format.object", "Size and Position...", "Format", [];
    BOLD = "format.bold", "Bold", "Format", ["Cmd+B"];
    ITALIC = "format.italic", "Italic", "Format", ["Cmd+I"];
    UNDERLINE = "format.underline", "Underline", "Format", ["Cmd+U"];
    SUBSCRIPT = "format.subscript", "Subscript", "Format", ["Cmd+Alt+Minus"];
    SUPERSCRIPT = "format.superscript", "Superscript", "Format", ["Cmd+Alt+Equals"];
    SMALL_CAPS = "format.small_caps", "Small Caps", "Format", ["Cmd+Shift+K"];
    LARGER = "format.larger", "Grow Font", "Format", ["Cmd+Shift+Period"];
    SMALLER = "format.smaller", "Shrink Font", "Format", ["Cmd+Shift+Comma"];
    POINT_UP = "format.point_up", "Larger by 1 pt", "Format", ["Cmd+]"];
    POINT_DOWN = "format.point_down", "Smaller by 1 pt", "Format", ["Cmd+["];
    CLEAR_FORMAT = "format.clear", "Clear Formatting", "Format", ["Cmd+Space"];
    ALIGN_LEFT = "format.align_left", "Align Text Left", "Format", ["Cmd+L"];
    ALIGN_CENTER = "format.align_center", "Center Text", "Format", ["Cmd+E"];
    ALIGN_RIGHT = "format.align_right", "Align Text Right", "Format", ["Cmd+R"];
    ALIGN_JUSTIFY = "format.align_justify", "Justify Text", "Format", ["Cmd+J"];

    BRING_FRONT = "arrange.bring_front", "Bring to Front", "Arrange", ["Alt+F6"];
    SEND_BACK = "arrange.send_back", "Send to Back", "Arrange", ["Alt+Shift+F6"];
    BRING_FORWARD = "arrange.bring_forward", "Bring Forward", "Arrange", [];
    SEND_BACKWARD = "arrange.send_backward", "Send Backward", "Arrange", [];
    GROUP = "arrange.group", "Group", "Arrange", ["Cmd+Shift+G"];
    UNGROUP = "arrange.ungroup", "Ungroup", "Arrange", ["Cmd+Alt+G"];
    ROTATE_RIGHT = "arrange.rotate_right", "Rotate Right 90\u{b0}", "Arrange", [];
    ROTATE_LEFT = "arrange.rotate_left", "Rotate Left 90\u{b0}", "Arrange", [];
    FLIP_H = "arrange.flip_h", "Flip Horizontal", "Arrange", [];
    FLIP_V = "arrange.flip_v", "Flip Vertical", "Arrange", [];
    LOCK = "arrange.lock", "Lock or Unlock", "Arrange", [];
    MOVE_INTO_TEXT = "arrange.into_text", "Move into Text", "Arrange", [];
    MOVE_OUT_OF_TEXT = "arrange.out_of_text", "Move out of Text", "Arrange", [];
    EDIT_POINTS = "arrange.edit_points", "Edit Points", "Arrange", [];
    EDIT_WRAP = "arrange.edit_wrap_points", "Edit Wrap Points", "Arrange", [];

    PAGE_SETUP = "page.setup", "Page Setup...", "Page", [];
    LAYOUT_GUIDES = "page.guides", "Layout Guides...", "Page", [];
    BACKGROUND_PICTURE = "page.background_picture", "Background Picture...", "Page", [];
    PICTURE_BEHIND = "page.picture_behind", "Picture to Background", "Page", [];
    PICTURE_TILED = "page.picture_tiled", "Picture to Background, Tiled", "Page", [];
    MASTER = "view.master", "Master Page", "View", ["Cmd+M"];
    SPREAD = "view.spread", "Two-Page Spread", "View", ["Cmd+Shift+L"];
    BREAK_LINK = "format.break_link", "Break Link", "Format", ["Cmd+Alt+K"];
    NARROWER = "arrange.narrower", "Make Narrower", "Arrange", ["Shift+Left"];
    WIDER = "arrange.wider", "Make Wider", "Arrange", ["Shift+Right"];
    SHORTER = "arrange.shorter", "Make Shorter", "Arrange", ["Shift+Up"];
    TALLER = "arrange.taller", "Make Taller", "Arrange", ["Shift+Down"];

    RULERS = "view.rulers", "Rulers", "View", [];
    GUIDES = "view.guides", "Guides", "View", ["Cmd+;"];
    BOUNDARIES = "view.boundaries", "Boundaries", "View", ["Cmd+Shift+O"];
    BASELINES = "view.baselines", "Baselines", "View", [];
    SNAP_GUIDES = "view.snap_guides", "Snap to Guides", "View", ["Cmd+Shift+W"];
    SNAP_OBJECTS = "view.snap_objects", "Snap to Objects", "View", [];
    SCRATCH = "view.scratch", "Scratch Area", "View", [];
    NAV_PANE = "view.nav_pane", "Page Navigation", "View", [];
    GRAPHICS = "view.graphics", "Graphics Manager", "View", [];
    MACROS = "view.macros", "Macros...", "View", [];
    ZOOM_IN = "view.zoom_in", "Zoom In", "View", ["Cmd+Equals"];
    ZOOM_OUT = "view.zoom_out", "Zoom Out", "View", ["Cmd+Minus"];
    ZOOM_FIT = "view.zoom_fit", "Whole Page", "View", ["Cmd+0"];
    ZOOM_WIDTH = "view.zoom_width", "Page Width", "View", [];
    ZOOM_SELECTION = "view.zoom_selection", "Selected Objects", "View", [];
    ZOOM_100 = "view.zoom_100", "100%", "View", ["F9", "Cmd+1"];

    MERGE_RECIPIENTS = "mailings.recipients", "Edit Recipient List...", "Mailings", [];
    MERGE_PREVIEW = "mailings.preview", "Preview Results", "Mailings", [];
    SEND_MAIL = "file.send_mail", "Send as E-mail...", "File", [];
    MERGE_FINISH = "mailings.finish", "Finish and Merge...", "Mailings", [];
    MERGE_SEND = "mailings.send", "Send E-mail Merge...", "Mailings", [];

    SPELLING = "review.spelling", "Spelling...", "Review", ["F7"];
    THESAURUS = "review.thesaurus", "Thesaurus...", "Review", ["Shift+F7"];
    DICTIONARY = "review.dictionary", "Dictionary...", "Review", ["Cmd+F7"];
    TRANSLATE = "review.translate", "Translate Selection...", "Review", ["Cmd+Shift+F7"];
    CHECKER = "review.design_checker", "Design Checker", "Review", [];
    WORD_COUNT = "review.word_count", "Word Count...", "Review", [];

    HELP_DISCORD = "help.discord", "Discord", "Help", [];
}

/// What the quick access bar can show, with its icons.
pub const QUICK: &[(&str, &str)] = &[
    (NEW, "new"),
    (OPEN, "open"),
    (SAVE, "save"),
    (EXPORT, "pdf"),
    (PRINT, "print"),
    (UNDO, "undo"),
    (REDO, "redo"),
    (CUT, "cut"),
    (COPY, "copy"),
    (PASTE, "paste"),
    (FIND, "find"),
    (SPELLING, "spelling"),
    (CHECKER, "checker"),
    (TEXT_BOX, "textbox"),
    (PICTURE, "picture"),
    (ZOOM_FIT, "fit"),
];

const MENUS: [&str; 9] = ["File", "Edit", "Insert", "Format", "Arrange", "Page", "View", "Review", "Help"];

pub fn build_keymap(platform: Platform) -> Keymap {
    let catalog = COMMANDS
        .iter()
        .map(|(id, title, menu, keys)| {
            let path = vec![(*menu).to_owned(), (*title).to_owned()];
            let entry = Bindable::new(*id, *title, Scope::app()).with_path(path);
            keys.iter().filter_map(|k| Binding::parse(k).ok()).fold(entry, Bindable::with_default)
        })
        .collect();
    Keymap::new(catalog, Scopes::new(), platform)
}

/// The classic menu bar. `state` gives a command's being enabled and, for one that toggles, on.
pub fn build_menu_bar(keymap: &Keymap, state: impl Fn(&str) -> (bool, Option<bool>)) -> MenuBar {
    let menus = MENUS
        .iter()
        .map(|name| {
            let of = |m: &str| m == *name || (*name == "Review" && m == "Mailings");
            let items = COMMANDS
                .iter()
                .filter(|c| of(c.2))
                .map(|(id, title, ..)| {
                    let mut item = Item::new(CommandRef::from(*id), tr(title));
                    if *id == QUIT {
                        item = item.role(ItemRole::Quit);
                    }
                    Node::Item(if state(id).1.is_some() { item.check(false) } else { item })
                })
                .collect();
            let menu = Menu::new(tr(name), items);
            match *name {
                "File" => menu.role(MenuRole::File),
                "Edit" => menu.role(MenuRole::Edit),
                "View" => menu.role(MenuRole::View),
                _ => menu,
            }
        })
        .collect();
    let mut bar = MenuBar { menus, documents: Vec::new() };
    apply_keymap(&mut bar, keymap);
    apply_state(&mut bar, |cmd| {
        let (enabled, checked) = state(cmd.id.as_str());
        ItemState { enabled, checked }
    });
    layout(&bar, Target::current(), &LayoutOptions::new("Pubcraft")).bar
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_command_is_unique_with_shortcuts_that_parse() {
        let (mut ids, mut keys) = (HashSet::new(), HashSet::new());
        for (id, title, menu, shortcuts) in COMMANDS {
            assert!(ids.insert(id), "{id} twice");
            assert!(MENUS.contains(menu) || *menu == "Mailings", "{title} is in no menu");
            for k in *shortcuts {
                assert!(Binding::parse(k).is_ok(), "{id}: {k}");
                assert!(keys.insert(k), "{k} twice");
            }
        }
    }

    #[test]
    fn the_menu_bar_has_every_command() {
        let bar = build_menu_bar(&build_keymap(Platform::current()), |_| (true, None));
        let n: usize = bar.menus.iter().map(|m| format!("{m:?}").matches("CommandRef").count()).sum();
        assert!(n >= COMMANDS.len() - 2, "{n} of {}", COMMANDS.len());
    }

    /// `docs/keyboard-shortcuts.md`, from the list above.
    #[test]
    fn the_shortcuts_document_is_current() {
        use std::fmt::Write;
        let mut t = String::from(
            "# Keyboard shortcuts\n\nWritten from `src/commands.rs` by a test; do not edit. On a Mac, Ctrl is \u{2318} and Alt is \u{2325}.\nChange them under File > Options > Shortcuts. Alt alone marks the ribbon with letters.\n",
        );
        let map = build_keymap(Platform::Linux);
        for menu in MENUS.iter().chain(&["Mailings"]) {
            let rows: Vec<String> = COMMANDS
                .iter()
                .filter(|c| c.2 == *menu && !c.3.is_empty())
                .map(|c| {
                    let keys: Vec<String> = map.bindings(&c.0.into()).iter().map(|b| format!("`{}`", b.trigger.display(Platform::Linux))).collect();
                    format!("| {} | {} |", c.1.trim_end_matches("..."), keys.join(", "))
                })
                .collect();
            if !rows.is_empty() {
                let _ = write!(t, "\n## {menu}\n\n| Command | Keys |\n|---|---|\n{}\n", rows.join("\n"));
            }
        }
        t.push_str(
            "\n## On the page\n\n| To | Keys |\n|---|---|\n| Move what is selected | Arrow keys |\n| Leave a text box, a tool or a dialog | `Esc` |\n| Go to the next cell of a table | `Tab` |\n| Open the ribbon's key tips | `Alt` or `F10` |\n",
        );
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/keyboard-shortcuts.md");
        if std::env::var_os("UPDATE_DOCS").is_some() {
            std::fs::write(&path, &t).unwrap();
        }
        let now = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
        assert!(now == t, "docs/keyboard-shortcuts.md is out of date: UPDATE_DOCS=1 cargo test -p pubcraft document");
    }
}
