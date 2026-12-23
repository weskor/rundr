//! The window's right-click menus: which rows each has, their icons and their order (`docs/design-system.md`, "Menus"), and the command a picked row is. They are here together because they are one
//! system: every row leads with an icon of its own, and the groups come in one order: **open or make, open in another app, arrange, settings and name, end**. The window says what is known of the thing
//! pressed, adds the rows of Open in (`others`), opens the menu and runs the command.

use crate::icons;
use opencode_ui::popup::{Item, Menu};
use rune::Icon;
use rune_theme_opencode::icons as ic;
use serde_json::{Value, json};

/// The keycaps the live keymap has for a command.
pub type Caps<'a> = &'a dyn Fn(&str) -> Option<Vec<String>>;
/// A command and its arguments.
pub type Run = (&'static str, Value);

fn row(id: &str, title: &str, glyph: &'static Icon) -> Item {
    Item::new(id, title).icon(glyph)
}

fn keyed(caps: Caps, item: Item, action: &str) -> Item {
    match caps(action) {
        Some(caps) => item.keycaps(caps),
        None => item,
    }
}

fn end(id: &str, title: &str) -> Item {
    row(id, title, &ic::XMARK_SMALL).danger(true)
}

/// The rows of Open in, which the window adds where something can be opened.
pub type Others<'a> = Option<Box<dyn FnOnce(Menu) -> Menu + 'a>>;

fn with(menu: Menu, others: Others) -> Menu {
    match others {
        Some(add) => add(menu.separator()),
        None => menu,
    }
}

/// What is known of a space for its menu.
pub struct Space {
    /// The reason its folder cannot be read or branched here (it is on another machine).
    pub remote: Option<[&'static str; 2]>,
    /// It is in a repository a worktree can be made of.
    pub repo: bool,
    /// Its request is known.
    pub request: bool,
    /// Whether its worktrees are folded, where it has some.
    pub folded: Option<bool>,
}

/// A space's menu; `moves` is where it can go in the list.
pub fn space(at: &Space, caps: Caps, moves: Menu, others: Others) -> Menu {
    let files = row("files", "Open files", &ic::FILETREE);
    let worktree = keyed(caps, row("worktree", "New worktree\u{2026}", &ic::OUTLINE_WORKTREE), "worktree.new");
    let menu = Menu::new("Space").min_width(if at.remote.is_some() { 400.0 } else { 240.0 });
    let menu = menu.item(row("tab", "New tab", &ic::PLUS));
    let menu = match at.remote {
        Some([_, why]) => menu.item(worktree.enabled(false).hint(why)),
        None if at.repo => menu.item(worktree),
        None => menu,
    };
    let menu = menu.item(row("change", "Open changes", &ic::REVIEW)).item(match at.remote {
        Some([why, _]) => files.enabled(false).hint(why),
        None => files,
    });
    let menu = if at.request { menu.item(row("request", "Open request in browser", &ic::OUTLINE_ARROW_UP_RIGHT)) } else { menu };
    let menu = with(menu, others).separator().submenu_icon("move", "Move", &ic::CHEVRON_GRABBER_VERTICAL, moves);
    let menu = match at.folded {
        Some(true) => menu.item(row("fold", "Show worktrees", &ic::EXPAND)),
        Some(false) => menu.item(row("fold", "Fold worktrees", &ic::COLLAPSE)),
        None => menu,
    };
    menu.separator().item(row("automations", "Automations\u{2026}", &icons::CLOCK)).item(row("rename", "Rename\u{2026}", &ic::EDIT)).separator().item(end("close", "Close space"))
}

pub fn space_pick(id: &str, space: &str) -> Option<Run> {
    Some(match id {
        "tab" => ("tab.new", json!({ "space": space })),
        "worktree" => ("worktree.new", json!({ "space": space })),
        "change" => ("change.open", json!({ "space": space })),
        "files" => ("files.open", json!({ "space": space })),
        "request" => ("request.open", json!({ "space": space })),
        "up" | "down" => ("space.shift", json!({ "id": space, "to": id })),
        "fold" => ("space.fold", json!({ "id": space })),
        "automations" => ("automations.open", json!({ "space": space })),
        "rename" => ("space.rename", json!({ "id": space })),
        "close" => ("space.close", json!({ "id": space })),
        _ => return None,
    })
}

/// A tab's; `more`: its space has other tabs.
pub fn tab(more: bool, caps: Caps, others: Others) -> Menu {
    let menu = with(Menu::new("Tab").min_width(240.0).item(keyed(caps, row("new", "New tab", &ic::PLUS), "tab.new")), others);
    menu.separator()
        .item(row("settle", "Put away", &ic::ARCHIVE))
        .item(row("rename", "Rename\u{2026}", &ic::EDIT))
        .separator()
        .item(row("others", "Close other tabs\u{2026}", &icons::CLOSE_OTHERS).enabled(more))
        .item(keyed(caps, end("close", "Close tab"), "tab.close"))
}

pub fn tab_pick(id: &str, tab: &str, space: Option<&str>) -> Option<Run> {
    Some(match id {
        "new" => ("tab.new", json!({ "space": space })),
        "settle" => ("tab.settle", json!({ "id": tab })),
        "rename" => ("tab.rename", json!({ "id": tab })),
        "others" => ("tab.close_others", json!({ "id": tab })),
        "close" => ("tab.close", json!({ "id": tab })),
        _ => return None,
    })
}

/// What "Close other tabs" asks before it does: how many it ends. None when there is no other.
pub fn close_others_words(tabs: usize, terminals: usize) -> Option<(String, String)> {
    let many = |n: usize, word: &str| format!("{n} {word}{}", if n == 1 { "" } else { "s" });
    (tabs > 0).then(|| (format!("Close {}?", many(tabs, "other tab")), format!("Ends {} in them, with the agents that run there.", many(terminals, "terminal"))))
}

/// What a pane's menu says of it: it fills the tab, it floats.
#[derive(Clone, Copy, Default)]
pub struct Pane {
    pub zoomed: bool,
    pub floats: bool,
}

/// The rows that arrange a pane.
fn arrange(menu: Menu, at: Pane, caps: Caps) -> Menu {
    let zoom = if at.zoomed { row("zoom", "Show all panes", &icons::RESTORE) } else { row("zoom", "Zoom pane", &icons::MAXIMISE) };
    let float = if at.floats { row("float", "Dock pane", &icons::DOCK) } else { row("float", "Float pane", &icons::FLOAT) };
    menu.item(keyed(caps, row("right", "Split right", &ic::SPLIT), "pane.split:right"))
        .item(keyed(caps, row("down", "Split down", &ic::UNIFIED), "pane.split:down"))
        .item(keyed(caps, zoom, "pane.zoom"))
        .item(keyed(caps, float, "pane.float"))
}

/// A pane's, from its header.
pub fn pane(at: Pane, caps: Caps) -> Menu {
    arrange(Menu::new("Pane").min_width(260.0), at, caps).separator().item(keyed(caps, end("close", "Close pane"), "pane.close"))
}

/// A terminal's: the pane's rows, with what is done to its text first.
pub fn terminal(at: Pane, caps: Caps, others: Others) -> Menu {
    let menu = Menu::new("Terminal").min_width(260.0).item(keyed(caps, row("copy", "Copy", &ic::COPY), "terminal.copy")).item(keyed(caps, row("paste", "Paste", &icons::PASTE), "terminal.paste"));
    arrange(with(menu, others).separator(), at, caps).separator().item(keyed(caps, end("close", "Close pane"), "pane.close"))
}

/// The command of a row of [`pane`] or [`terminal`], for the pane `pane` (none: the one with the keyboard).
pub fn pane_pick(id: &str, pane: Option<&str>) -> Option<Run> {
    let on = |mut args: Value| {
        if let Some(pane) = pane {
            args["pane"] = json!(pane);
        }
        args
    };
    Some(match id {
        "copy" => ("terminal.copy", json!({})),
        "paste" => ("terminal.paste", json!({})),
        "right" | "down" => ("pane.split", on(json!({ "direction": id }))),
        "zoom" => ("pane.zoom", on(json!({}))),
        "float" => ("pane.float", on(json!({}))),
        "close" => ("pane.close", on(json!({}))),
        _ => return None,
    })
}

/// An agent's; `space`: the space it runs in is known.
pub fn agent(pinned: bool, space: bool) -> Menu {
    let menu = Menu::new("Agent").min_width(200.0).item(row("go", "Go to terminal", &ic::TERMINAL)).item(row("peek", "Peek", &ic::EYE));
    let menu = if space { menu.item(row("change", "Open changes", &ic::REVIEW)) } else { menu };
    menu.separator().item(row("pin", if pinned { "Unpin" } else { "Pin to the top" }, &icons::PIN)).separator().item(end("kill", "End terminal"))
}

/// A sub-agent's.
pub fn sub_agent() -> Menu {
    Menu::new("Sub-agent").min_width(200.0).item(row("peek", "Peek", &ic::EYE)).item(row("keep", "Keep as tab", &ic::PLUS)).separator().item(end("kill", "End terminal"))
}

/// The command of a row of [`agent`] or [`sub_agent`]; "pin" is the window's own.
pub fn agent_pick(id: &str, terminal: &str, space: Option<&str>) -> Option<Run> {
    Some(match id {
        "go" => ("agent.focus", json!({ "terminal": terminal })),
        "peek" => ("terminal.peek", json!({ "terminal": terminal })),
        "change" => ("change.open", json!({ "space": space })),
        "keep" => ("terminal.keep", json!({ "terminal": terminal })),
        "kill" => ("terminal.kill", json!({ "terminal": terminal })),
        _ => return None,
    })
}
