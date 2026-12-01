//! The window's right-click menus (the terminal, a space, an agent, a sub-agent, a tab): `opencode-ui`'s drawn menus on every platform
//! (`Rundr::context_menu`), never the platform's pop-up menu, which Linux does not have (rune answers it with nothing there) and which looked
//! different on each system. A row's id is the one the platform menu had; its keys, where the live keymap binds the command, are its keycaps.
//!
//! Each opens at the press and runs the command the row names, the same command a key or the palette runs (`Rundr::run`).

use crate::state::Rundr;
use opencode_ui::popup::{Item, Menu};
use rune::Tx;
use serde_json::json;

/// A row for the command `action`, with the keys the keymap binds it to as keycaps.
fn keyed(s: &Rundr, id: &str, title: &str, action: &str) -> Item {
    let item = Item::new(id, title);
    match s.keymap.label_for(action) {
        Some(label) => item.keycaps(crate::views::keycaps(&label)),
        None => item,
    }
}

/// The terminal's: copy and paste, the pane's splits, zoom, and close.
pub fn terminal(s: &mut Rundr, at: [f32; 2], tx: &mut Tx) {
    let menu = Menu::new("Terminal")
        .width(260.0)
        .item(keyed(s, "copy", "Copy", "terminal.copy"))
        .item(keyed(s, "paste", "Paste", "terminal.paste"))
        .separator()
        .item(keyed(s, "right", "Split right", "pane.split:right"))
        .item(keyed(s, "down", "Split down", "pane.split:down"))
        .item(keyed(s, "zoom", "Zoom pane", "pane.zoom"))
        .separator()
        .item(keyed(s, "close", "Close pane", "pane.close").danger(true));
    s.context_menu(menu, at, tx, |s: &mut Rundr, picked, tx| {
        let action = match picked {
            Some("copy") => "terminal.copy",
            Some("paste") => "terminal.paste",
            Some("right") => "pane.split:right",
            Some("down") => "pane.split:down",
            Some("zoom") => "pane.zoom",
            Some("close") => "pane.close",
            _ => return,
        };
        s.run_action(action, tx);
    });
}

/// A space's: a new tab, its Changes view, the walkthrough instructions of its repository, its request (a space whose request is watched also has "Tell the
/// agent" and "Press Enter after it" as checked rows, the same two as the Changes view's `⋯` menu), rename and close.
pub fn space(s: &mut Rundr, space: &str, request: bool, at: [f32; 2], tx: &mut Tx) {
    let mut menu = Menu::new("Space").item(Item::new("tab", "New tab here")).item(Item::new("change", "Open change"));
    // Only for a space whose repository is on this computer: the instructions are kept per repository.
    if s.instructions_repo(space).is_some() {
        menu = menu.item(Item::new("instructions", crate::change::instructions::MENU_LABEL));
    }
    if request {
        let tell = s.tell_setting(space);
        menu = menu
            .item(Item::new("request", "Open request in browser"))
            .separator()
            .item(Item::new("tell", "Tell the agent").checked(tell.on))
            .item(Item::new("tell-enter", "Press Enter after it").checked(tell.enter).enabled(tell.on))
            .separator();
    } else {
        menu = menu.separator();
    }
    let menu = menu.item(Item::new("rename", "Rename")).separator().item(Item::new("close", "Close space").danger(true));
    let space = space.to_owned();
    s.context_menu(menu, at, tx, move |s: &mut Rundr, picked, tx| match picked {
        Some("tab") => s.run("tab.new", json!({ "space": space }), tx),
        Some("change") => s.run("change.open", json!({ "space": space }), tx),
        Some("instructions") => s.run("change.instructions", json!({ "space": space }), tx),
        Some("request") => s.run("request.open", json!({ "space": space }), tx),
        Some("tell") => s.run("request.tell", json!({ "space": space }), tx),
        Some("tell-enter") => s.run("request.tell_enter", json!({ "space": space }), tx),
        Some("rename") => s.run("space.rename", json!({ "id": space }), tx),
        Some("close") => s.run("space.close", json!({ "id": space }), tx),
        _ => {}
    });
}

/// An agent's: peek at it, pin it to the top of the list (or let it go), end its terminal.
pub fn agent(s: &mut Rundr, address: &str, at: [f32; 2], tx: &mut Tx) {
    let pinned = s.tracker.pins.iter().any(|p| p == address);
    let menu = Menu::new("Agent")
        .item(Item::new("peek", "Peek"))
        .item(Item::new("pin", if pinned { "Unpin" } else { "Pin to the top" }))
        .separator()
        .item(Item::new("kill", "End terminal").danger(true));
    let address = address.to_owned();
    s.context_menu(menu, at, tx, move |s: &mut Rundr, picked, tx| match picked {
        Some("peek") => s.run("terminal.peek", json!({ "terminal": address }), tx),
        Some("kill") => s.run("terminal.kill", json!({ "terminal": address }), tx),
        Some("pin") => {
            s.tracker.toggle_pin(&address);
            s.save_tracker();
        }
        _ => {}
    });
}

/// A sub-agent's: peek at it, keep it as a tab, end its terminal.
pub fn sub_agent(s: &mut Rundr, address: &str, at: [f32; 2], tx: &mut Tx) {
    let menu = Menu::new("Sub-agent").item(Item::new("peek", "Peek")).item(Item::new("keep", "Keep as tab")).separator().item(Item::new("kill", "End terminal").danger(true));
    let address = address.to_owned();
    s.context_menu(menu, at, tx, move |s: &mut Rundr, picked, tx| match picked {
        Some("peek") => s.run("terminal.peek", json!({ "terminal": address }), tx),
        Some("keep") => s.run("terminal.keep", json!({ "terminal": address }), tx),
        Some("kill") => s.run("terminal.kill", json!({ "terminal": address }), tx),
        _ => {}
    });
}

/// A tab's: rename it, put it away, close it.
pub fn tab(s: &mut Rundr, id: &str, at: [f32; 2], tx: &mut Tx) {
    let menu = Menu::new("Tab").item(Item::new("rename", "Rename")).item(Item::new("settle", "Put away")).separator().item(Item::new("close", "Close tab").danger(true));
    let id = id.to_owned();
    s.context_menu(menu, at, tx, move |s: &mut Rundr, picked, tx| {
        let (name, args) = match picked {
            Some("rename") => ("tab.rename", json!({ "id": id })),
            Some("settle") => ("tab.settle", json!({ "id": id })),
            Some("close") => ("tab.close", json!({ "id": id })),
            _ => return,
        };
        s.run(name, args, tx);
    });
}

/// The Changes tab's: only Close tab (it is the app's own, not a tab of the synced layout).
pub fn changes_tab(s: &mut Rundr, at: [f32; 2], tx: &mut Tx) {
    let menu = Menu::new("Tab").item(Item::new("close", "Close tab").danger(true));
    s.context_menu(menu, at, tx, |s: &mut Rundr, picked, tx| {
        if picked == Some("close") {
            s.run("tab.close", json!({ "id": crate::change::CHANGES_TAB }), tx);
        }
    });
}
