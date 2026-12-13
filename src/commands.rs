use craft_keymap::{Bindable, Binding, CommandRef, Keymap, Platform, Scope, Scopes};
use craft_menu::{
    Item, ItemRole, ItemState, LayoutOptions, Menu, MenuBar, MenuRole, Node, Target, apply_keymap,
    apply_state, layout,
};
use serde_json::json;

pub const CMD_NEW: &str = "file.new";
pub const CMD_OPEN: &str = "file.open";
pub const CMD_SAVE: &str = "file.save";
pub const CMD_SAVE_AS: &str = "file.save_as";
pub const CMD_EXPORT_PDF: &str = "file.export_pdf";
pub const CMD_PRINT: &str = "file.print";
pub const CMD_QUIT: &str = "file.quit";

pub const CMD_UNDO: &str = "edit.undo";
pub const CMD_REDO: &str = "edit.redo";
pub const CMD_CUT: &str = "edit.cut";
pub const CMD_COPY: &str = "edit.copy";
pub const CMD_PASTE: &str = "edit.paste";
pub const CMD_DUPLICATE: &str = "edit.duplicate";
pub const CMD_DELETE: &str = "edit.delete";
pub const CMD_SELECT_ALL: &str = "edit.select_all";

pub const CMD_TOOL_SELECT: &str = "tool.select";
pub const CMD_TOOL_TEXTBOX: &str = "tool.textbox";
pub const CMD_INSERT_PICTURE: &str = "insert.picture";
pub const CMD_INSERT_TABLE: &str = "insert.table";
pub const CMD_INSERT_SHAPE: &str = "insert.shape";
pub const CMD_INSERT_WORDART: &str = "insert.wordart";
pub const CMD_INSERT_CALENDAR: &str = "insert.calendar";
pub const CMD_INSERT_PAGE: &str = "page.insert";
pub const CMD_DUPLICATE_PAGE: &str = "page.duplicate";
pub const CMD_DELETE_PAGE: &str = "page.delete";

pub const CMD_BRING_FRONT: &str = "arrange.bring_front";
pub const CMD_SEND_BACK: &str = "arrange.send_back";
pub const CMD_BRING_FORWARD: &str = "arrange.bring_forward";
pub const CMD_SEND_BACKWARD: &str = "arrange.send_backward";
pub const CMD_ROTATE_90: &str = "arrange.rotate_90";
pub const CMD_GROUP: &str = "arrange.group";
pub const CMD_UNGROUP: &str = "arrange.ungroup";

pub const CMD_TOGGLE_GUIDES: &str = "view.guides";
pub const CMD_TOGGLE_RULERS: &str = "view.rulers";
pub const CMD_TOGGLE_BOUNDARIES: &str = "view.boundaries";
pub const CMD_TOGGLE_SPREAD: &str = "view.spread";
pub const CMD_TOGGLE_MASTER: &str = "view.master";
pub const CMD_TOGGLE_NAV_PANE: &str = "view.nav_pane";
pub const CMD_TOGGLE_INSPECTOR: &str = "view.inspector";
pub const CMD_ZOOM_IN: &str = "view.zoom_in";
pub const CMD_ZOOM_OUT: &str = "view.zoom_out";
pub const CMD_ZOOM_FIT: &str = "view.zoom_fit";
pub const CMD_ZOOM_100: &str = "view.zoom_100";
pub const CMD_RUN_CHECKER: &str = "review.design_checker";

pub fn build_keymap(platform: Platform) -> Keymap {
    let bind = |text: &str| Binding::parse(text).ok();
    let mut catalog = Vec::new();
    let mut add = |id: &str, title: &str, path: &[&str], shortcut: Option<&str>| {
        let mut entry = Bindable::new(id, title, Scope::app())
            .with_path(path.iter().map(|s| (*s).to_owned()).collect());
        if let Some(sc) = shortcut.and_then(bind) {
            entry = entry.with_default(sc);
        }
        catalog.push(entry);
    };

    add(
        CMD_NEW,
        "New from Template...",
        &["File", "New"],
        Some("Cmd+N"),
    );
    add(CMD_OPEN, "Open...", &["File", "Open"], Some("Cmd+O"));
    add(CMD_SAVE, "Save", &["File", "Save"], Some("Cmd+S"));
    add(
        CMD_SAVE_AS,
        "Save As...",
        &["File", "Save As"],
        Some("Cmd+Shift+S"),
    );
    add(
        CMD_EXPORT_PDF,
        "Export as PDF...",
        &["File", "Export PDF"],
        Some("Cmd+E"),
    );
    add(CMD_PRINT, "Print...", &["File", "Print"], Some("Cmd+P"));
    add(CMD_QUIT, "Exit", &["File", "Exit"], Some("Cmd+Q"));

    add(CMD_UNDO, "Undo", &["Edit", "Undo"], Some("Cmd+Z"));
    add(CMD_REDO, "Redo", &["Edit", "Redo"], Some("Cmd+Y"));
    add(CMD_CUT, "Cut", &["Edit", "Cut"], Some("Cmd+X"));
    add(CMD_COPY, "Copy", &["Edit", "Copy"], Some("Cmd+C"));
    add(CMD_PASTE, "Paste", &["Edit", "Paste"], Some("Cmd+V"));
    add(
        CMD_DUPLICATE,
        "Duplicate",
        &["Edit", "Duplicate"],
        Some("Cmd+D"),
    );
    add(CMD_DELETE, "Delete", &["Edit", "Delete"], Some("Delete"));
    add(
        CMD_SELECT_ALL,
        "Select All",
        &["Edit", "Select All"],
        Some("Cmd+A"),
    );

    add(
        CMD_INSERT_PAGE,
        "Insert Blank Page",
        &["Insert", "Blank Page"],
        Some("Cmd+Shift+N"),
    );
    add(
        CMD_TOOL_TEXTBOX,
        "Draw Text Box",
        &["Insert", "Text Box"],
        None,
    );
    add(
        CMD_INSERT_PICTURE,
        "Insert Picture Placeholder",
        &["Insert", "Picture"],
        None,
    );
    add(CMD_INSERT_TABLE, "Insert Table", &["Insert", "Table"], None);
    add(
        CMD_INSERT_WORDART,
        "Insert WordArt",
        &["Insert", "WordArt"],
        None,
    );
    add(
        CMD_INSERT_CALENDAR,
        "Insert Calendar",
        &["Insert", "Calendar"],
        None,
    );

    add(
        CMD_BRING_FRONT,
        "Bring to Front",
        &["Arrange", "Bring to Front"],
        Some("Cmd+Shift+]"),
    );
    add(
        CMD_SEND_BACK,
        "Send to Back",
        &["Arrange", "Send to Back"],
        Some("Cmd+Shift+["),
    );
    add(
        CMD_BRING_FORWARD,
        "Bring Forward",
        &["Arrange", "Bring Forward"],
        Some("Cmd+]"),
    );
    add(
        CMD_SEND_BACKWARD,
        "Send Backward",
        &["Arrange", "Send Backward"],
        Some("Cmd+["),
    );
    add(
        CMD_ROTATE_90,
        "Rotate 90° Right",
        &["Arrange", "Rotate"],
        Some("Cmd+R"),
    );
    add(CMD_GROUP, "Group", &["Arrange", "Group"], Some("Cmd+G"));
    add(
        CMD_UNGROUP,
        "Ungroup",
        &["Arrange", "Ungroup"],
        Some("Cmd+Shift+G"),
    );

    add(
        CMD_TOGGLE_GUIDES,
        "Guides",
        &["View", "Guides"],
        Some("Cmd+;"),
    );
    add(CMD_TOGGLE_RULERS, "Rulers", &["View", "Rulers"], None);
    add(
        CMD_TOGGLE_BOUNDARIES,
        "Object Boundaries",
        &["View", "Boundaries"],
        None,
    );
    add(
        CMD_TOGGLE_SPREAD,
        "Two-Page Spread",
        &["View", "Two-Page Spread"],
        None,
    );
    add(
        CMD_TOGGLE_MASTER,
        "Master Page View",
        &["View", "Master Page"],
        None,
    );
    add(
        CMD_TOGGLE_NAV_PANE,
        "Page Navigation Pane",
        &["View", "Page Navigation"],
        Some("F9"),
    );
    add(
        CMD_TOGGLE_INSPECTOR,
        "Format & Design Checker Pane",
        &["View", "Inspector"],
        Some("F10"),
    );
    add(
        CMD_ZOOM_IN,
        "Zoom In",
        &["View", "Zoom In"],
        Some("Cmd+Equals"),
    );
    add(
        CMD_ZOOM_OUT,
        "Zoom Out",
        &["View", "Zoom Out"],
        Some("Cmd+Minus"),
    );
    add(
        CMD_ZOOM_FIT,
        "Fit Page in Window",
        &["View", "Fit Page"],
        Some("Cmd+0"),
    );
    add(
        CMD_ZOOM_100,
        "Actual Size (100%)",
        &["View", "100%"],
        Some("Cmd+1"),
    );
    add(
        CMD_RUN_CHECKER,
        "Run Design Checker",
        &["Review", "Design Checker"],
        Some("F7"),
    );

    // Shape quick commands
    let _ = json!({});

    Keymap::new(catalog, Scopes::new(), platform)
}

#[derive(Clone, Copy, Debug)]
pub struct MenuUiState {
    pub can_undo: bool,
    pub can_redo: bool,
    pub has_selection: bool,
    pub multi_selected: bool,
    pub has_clipboard: bool,
    pub can_delete_page: bool,
    pub show_guides: bool,
    pub show_rulers: bool,
    pub show_boundaries: bool,
    pub two_page_spread: bool,
    pub editing_master: bool,
    pub show_nav_pane: bool,
    pub show_inspector: bool,
}

pub fn build_menu_bar(keymap: &Keymap, state: MenuUiState) -> MenuBar {
    let item = |id: &str, label: &str| Node::Item(Item::new(CommandRef::from(id), label));
    let check =
        |id: &str, label: &str| Node::Item(Item::new(CommandRef::from(id), label).check(false));
    let sep = || Node::Separator;

    let file_menu = Menu::new(
        "File",
        vec![
            item(CMD_NEW, "New from Template..."),
            item(CMD_OPEN, "Open..."),
            sep(),
            item(CMD_SAVE, "Save"),
            item(CMD_SAVE_AS, "Save As..."),
            sep(),
            item(CMD_EXPORT_PDF, "Export as PDF..."),
            item(CMD_PRINT, "Print..."),
            sep(),
            Node::Item(Item::new(CommandRef::from(CMD_QUIT), "Exit").role(ItemRole::Quit)),
        ],
    )
    .role(MenuRole::File);

    let edit_menu = Menu::new(
        "Edit",
        vec![
            item(CMD_UNDO, "Undo"),
            item(CMD_REDO, "Redo"),
            sep(),
            item(CMD_CUT, "Cut"),
            item(CMD_COPY, "Copy"),
            item(CMD_PASTE, "Paste"),
            item(CMD_DUPLICATE, "Duplicate"),
            item(CMD_DELETE, "Delete"),
            sep(),
            item(CMD_SELECT_ALL, "Select All"),
        ],
    )
    .role(MenuRole::Edit);

    let insert_menu = Menu::new(
        "Insert",
        vec![
            item(CMD_INSERT_PAGE, "Blank Page"),
            item(CMD_DUPLICATE_PAGE, "Duplicate Current Page"),
            item(CMD_DELETE_PAGE, "Delete Current Page"),
            sep(),
            item(CMD_TOOL_TEXTBOX, "Text Box"),
            item(CMD_INSERT_PICTURE, "Picture Placeholder"),
            item(CMD_INSERT_TABLE, "Table (4 x 3)"),
            item(CMD_INSERT_SHAPE, "Rectangle Shape"),
            item(CMD_INSERT_WORDART, "WordArt Banner"),
            item(CMD_INSERT_CALENDAR, "Monthly Calendar"),
        ],
    );

    let arrange_menu = Menu::new(
        "Arrange",
        vec![
            item(CMD_BRING_FRONT, "Bring to Front"),
            item(CMD_SEND_BACK, "Send to Back"),
            item(CMD_BRING_FORWARD, "Bring Forward"),
            item(CMD_SEND_BACKWARD, "Send Backward"),
            sep(),
            item(CMD_ROTATE_90, "Rotate 90° Right"),
            sep(),
            item(CMD_GROUP, "Group"),
            item(CMD_UNGROUP, "Ungroup"),
        ],
    );

    let view_menu = Menu::new(
        "View",
        vec![
            check(CMD_TOGGLE_SPREAD, "Two-Page Spread"),
            check(CMD_TOGGLE_MASTER, "Master Page"),
            sep(),
            check(CMD_TOGGLE_RULERS, "Rulers"),
            check(CMD_TOGGLE_GUIDES, "Guides"),
            check(CMD_TOGGLE_BOUNDARIES, "Boundaries"),
            sep(),
            check(CMD_TOGGLE_NAV_PANE, "Page Navigation"),
            check(CMD_TOGGLE_INSPECTOR, "Format & Design Checker"),
            sep(),
            item(CMD_ZOOM_IN, "Zoom In"),
            item(CMD_ZOOM_OUT, "Zoom Out"),
            item(CMD_ZOOM_FIT, "Fit Page"),
            item(CMD_ZOOM_100, "100%"),
        ],
    )
    .role(MenuRole::View);

    let tools_menu = Menu::new("Review", vec![item(CMD_RUN_CHECKER, "Run Design Checker")]);

    let mut bar = MenuBar {
        menus: vec![
            file_menu,
            edit_menu,
            insert_menu,
            arrange_menu,
            view_menu,
            tools_menu,
        ],
        documents: Vec::new(),
    };

    apply_keymap(&mut bar, keymap);
    apply_state(&mut bar, |cmd| {
        let enabled = |on| ItemState {
            enabled: on,
            checked: None,
        };
        let checked = |on| ItemState {
            enabled: true,
            checked: Some(on),
        };
        match cmd.id.as_str() {
            CMD_UNDO => enabled(state.can_undo),
            CMD_REDO => enabled(state.can_redo),
            CMD_CUT | CMD_COPY | CMD_DUPLICATE | CMD_DELETE | CMD_BRING_FRONT | CMD_SEND_BACK
            | CMD_BRING_FORWARD | CMD_SEND_BACKWARD | CMD_ROTATE_90 => enabled(state.has_selection),
            CMD_GROUP => enabled(state.multi_selected),
            CMD_UNGROUP => enabled(state.has_selection),
            CMD_PASTE => enabled(state.has_clipboard),
            CMD_DELETE_PAGE => enabled(state.can_delete_page),
            CMD_TOGGLE_GUIDES => checked(state.show_guides),
            CMD_TOGGLE_RULERS => checked(state.show_rulers),
            CMD_TOGGLE_BOUNDARIES => checked(state.show_boundaries),
            CMD_TOGGLE_SPREAD => checked(state.two_page_spread),
            CMD_TOGGLE_MASTER => checked(state.editing_master),
            CMD_TOGGLE_NAV_PANE => checked(state.show_nav_pane),
            CMD_TOGGLE_INSPECTOR => checked(state.show_inspector),
            _ => enabled(true),
        }
    });

    let laid = layout(&bar, Target::current(), &LayoutOptions::new("Publisher"));
    laid.bar
}
