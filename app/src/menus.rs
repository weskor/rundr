//! The window's right-click menus (the terminal, a space, an agent, a sub-agent, a tab): `opencode-ui`'s drawn menus on every platform
//! (`Rundr::context_menu`), never the platform's pop-up menu, which Linux does not have (rune answers it with nothing there) and which looked
//! different on each system. A row's id is the one the platform menu had; its keys, where the live keymap binds the command, are its keycaps.
//!
//! Each opens at the press and runs the command the row names, the same command a key or the palette runs (`Rundr::run`).

use rundr_feature_walkthrough::traits::*;
use crate::state::Rundr;
use opencode_ui::popup::{Item, Menu};
use rune::Tx;
use serde_json::json;

/// A row for the command `action`, with the keys the keymap binds it to as keycaps.
fn keyed(s: &Rundr, id: &str, title: &str, action: &str) -> Item {
    let item = Item::new(id, title);
    match s.keymap.caps_for(action) {
        Some(caps) => item.keycaps(caps),
        None => item,
    }
}

/// The terminal's: copy and paste, the pane's splits, zoom, where it is open in an editor or the file manager (the terminal at `address`'s working directory, where
/// it is known and on this computer; with a file link under the press, that file instead, and "Open in rundr" where it is in the space's folder), and close.
pub fn terminal(s: &mut Rundr, address: &str, at: [f32; 2], link: Option<rundr_term::LinkTarget>, tx: &mut Tx) {
    let mut menu = Menu::new("Terminal")
        .min_width(260.0)
        .item(keyed(s, "copy", "Copy", "terminal.copy"))
        .item(keyed(s, "paste", "Paste", "terminal.paste"))
        .separator()
        .item(keyed(s, "right", "Split right", "pane.split:right"))
        .item(keyed(s, "down", "Split down", "pane.split:down"))
        .item(keyed(s, "zoom", "Zoom pane", "pane.zoom"))
        .item(keyed(s, "float", float_label(s, None), "pane.float"))
        .separator();
    let place = match link {
        Some(rundr_term::LinkTarget::Path(path)) if !address.contains('/') => Some(file_link_place(s, address, &path)),
        _ => s.open_in_terminal(address),
    };
    if let Some(place) = &place {
        if let (Some(shown), true) = (&place.shown, matches!(place.target, rundr_feature_open_in::Target::File { .. })) {
            menu = menu.group(shown.clone());
        }
        menu = rundr_feature_open_in::menu::add(s, menu, place).separator();
    }
    let menu = menu.item(keyed(s, "close", "Close pane", "pane.close").danger(true));
    s.context_menu(menu, at, tx, move |s: &mut Rundr, picked, tx| {
        if let (Some(id), Some(place)) = (picked, &place)
            && rundr_feature_open_in::menu::pick(s, id, place, tx)
        {
            return;
        }
        let action = match picked {
            Some("copy") => "terminal.copy",
            Some("paste") => "terminal.paste",
            Some("right") => "pane.split:right",
            Some("down") => "pane.split:down",
            Some("zoom") => "pane.zoom",
            Some("float") => "pane.float",
            Some("close") => "pane.close",
            _ => return,
        };
        s.run_action(action, tx);
    });
}

/// The menu row of `pane.float`: it docks the pane that floats and floats any other (which docks the one that does: said where it matters).
fn float_label(s: &Rundr, pane: Option<&str>) -> &'static str {
    match (s.float_pane(), pane) {
        (Some(f), Some(p)) if f == p => "Dock floating pane",
        (Some(_), _) => "Float pane (docks the floating one)",
        _ => "Float pane",
    }
}

/// A pane's own menu, from its header's ⋯ or a right-click on the header: that pane's splits, zoom and close, whichever pane has the keyboard.
fn pane_menu(s: &Rundr, pane: &str) -> Menu {
    let zoom = if s.model.active_tab().is_some_and(|t| t.zoomed.as_deref() == Some(pane)) { "Show all panes" } else { "Zoom pane" };
    Menu::new("Pane").min_width(260.0).item(keyed(s, "right", "Split right", "pane.split:right")).item(keyed(s, "down", "Split down", "pane.split:down")).item(keyed(s, "zoom", zoom, "pane.zoom")).item(keyed(s, "float", float_label(s, Some(pane)), "pane.float")).separator().item(keyed(s, "close", "Close pane", "pane.close").danger(true))
}

fn pane_pick(s: &mut Rundr, pane: &str, picked: Option<&str>, tx: &mut Tx) {
    let (name, args) = match picked {
        Some(way @ ("right" | "down")) => ("pane.split", json!({ "direction": way, "pane": pane })),
        Some("zoom") => ("pane.zoom", json!({ "pane": pane })),
        Some("float") => ("pane.float", json!({ "pane": pane })),
        Some("close") => ("pane.close", json!({ "pane": pane })),
        _ => return,
    };
    s.run(name, args, tx);
}

/// A right-click on a pane's header: the pane takes the keyboard and its menu opens at the press.
pub fn pane_at(s: &mut Rundr, pane: &str, at: [f32; 2], tx: &mut Tx) {
    pane_opened(s, pane, tx);
    s.run("pane.focus", json!({ "pane": pane }), tx);
    // The press gives the pane the keyboard (`pane.focus`), so it is the pane's terminal that gets it back, never the Changes view's place.
    let (menu, pane) = (pane_menu(s, pane), pane.to_owned());
    s.context_menu(menu, at, tx, move |s: &mut Rundr, picked, tx| { pane_closed(s, &pane, false, tx); pane_pick(s, &pane, picked, tx) });
}

/// The header's ⋯: the same menu under the button (`menu-<pane>`).
pub fn pane_under(s: &mut Rundr, pane: &str, tx: &mut Tx) {
    let (menu, anchor, owned, in_view) = (pane_menu(s, pane), format!("menu-{pane}"), pane.to_owned(), pane_opened(s, pane, tx));
    s.show_menu(menu, &anchor, tx, move |s: &mut Rundr, picked, tx| { pane_closed(s, &owned, in_view, tx); pane_pick(s, &owned, picked, tx) });
}

/// A pane's menu opened, however (⋯ or right-click): its group stays built until it closes however it closes (`rundr_ui::pane_lit`, which `menu_key` reads to know a pane's menu); whether the keyboard is in the Changes view's place.
fn pane_opened(s: &mut Rundr, pane: &str, tx: &Tx) -> bool {
    rundr_ui::pane_lit::step(&mut s.drag.lit, rundr_ui::pane_lit::Event::MenuOpened(pane.to_owned()));
    tx.focused() == Some(crate::change::host::SINK)
}

/// A pane's menu closed, by a pick or any other way: the keyboard goes back to where it was, the Changes view's place if it was there (the next key is the view's, never typed into an agent's terminal), else the
/// focused terminal; with none to take it, the view's place where the view is in front, never nothing.
fn pane_closed(s: &mut Rundr, pane: &str, in_view: bool, tx: &mut Tx) {
    rundr_ui::pane_lit::step(&mut s.drag.lit, rundr_ui::pane_lit::Event::MenuClosed(pane.to_owned()));
    if in_view || (s.focused_key.is_none() && s.change_front().is_some()) { tx.focus(crate::change::host::SINK, false) } else { s.focus_element(tx) }
}

/// The place a path link of the terminal at `address` is: the file or folder itself, and, where it is in the folder of the terminal's space, its row in the Files pane
/// ("Open in rundr").
fn file_link_place(s: &Rundr, address: &str, link: &rundr_term::PathLink) -> rundr_feature_open_in::menu::Place {
    let path = link.real.to_string_lossy();
    if link.dir {
        return rundr_feature_open_in::menu::Place::folder(&path);
    }
    let pane = link.rel.clone().zip(s.space_of_address(address)).map(|(path, space)| rundr_feature_open_in::menu::InPane { space, path, line: link.spot.line });
    rundr_feature_open_in::menu::Place::file(&path, link.spot.line, pane)
}

/// A space's: a new tab, its Changes view, the walkthrough instructions of its repository, its request (a space whose request is watched also has "Open request in browser"), rename and close.
pub fn space(s: &mut Rundr, space: &str, request: bool, at: [f32; 2], tx: &mut Tx) {
    let mut menu = Menu::new("Space").min_width(280.0).item(Item::new("tab", "New tab here")).item(Item::new("change", "Open changes"));
    // The folder is read on this computer only: for a space on another machine the row is there and off, with its reason.
    menu = if s.change_is_remote(space) { menu.width(400.0).item(rundr_ui::menu::off("files", "Open files", rundr_feature_files::REMOTE)) } else { menu.item(Item::new("files", "Open files")) };
    // Only for a space whose repository is on this computer: the instructions are kept per repository.
    if s.instructions_repo(space).is_some() {
        menu = menu.item(Item::new("instructions", rundr_feature_walkthrough::instructions::MENU_LABEL));
    }
    // A worktree is made on this computer, in a repository there: a space on another machine shows the row off with its reason, one outside git has none.
    if s.change_is_remote(space) {
        // Wide enough for each disabled row's label and its reason side by side ("Open in Cursor" is the longest).
        menu = menu.width(400.0).item(rundr_ui::menu::off("worktree", rundr_feature_worktree::dialog::MENU_LABEL, rundr_feature_worktree::dialog::REMOTE_ONLY));
    } else if s.worktree_repo_known(space) {
        menu = menu.item(keyed(s, "worktree", rundr_feature_worktree::dialog::MENU_LABEL, "worktree.new"));
    }
    if request {
        menu = menu.item(Item::new("request", "Open request in browser")).separator();
    } else {
        menu = menu.separator();
    }
    let place = s.open_in_space(space);
    if let Some(place) = &place {
        menu = rundr_feature_open_in::menu::add(s, menu, place).separator();
    }
    // Where it is in the list, without a pointer (what dragging its row does): off at the ends of its level.
    let (up, down) = s.space_shifts(space);
    let menu = menu
        .item(keyed(s, "up", "Move space up", "space.shift:up").enabled(up))
        .item(keyed(s, "down", "Move space down", "space.shift:down").enabled(down));
    let menu = rundr_feature_spaces::menu::add(s, menu, space, s.folded(&rundr_feature_spaces::menu::fold_key(space)))
        .separator()
        .item(Item::new("automations", "Automations for this space\u{2026}"))
        .item(Item::new("rename", "Rename"))
        .separator()
        .item(Item::new("close", "Close space").danger(true));
    let space = space.to_owned();
    s.context_menu(menu, at, tx, move |s: &mut Rundr, picked, tx| {
        if let (Some(id), Some(place)) = (picked, &place)
            && rundr_feature_open_in::menu::pick(s, id, place, tx)
        {
            return;
        }
        if let Some((command, args)) = picked.and_then(|id| rundr_feature_spaces::menu::pick(id, &space)) {
            return s.run(command, args, tx);
        }
        match picked {
            Some("tab") => s.run("tab.new", json!({ "space": space }), tx),
            Some("change") => s.run("change.open", json!({ "space": space }), tx),
            Some("files") => s.run("files.open", json!({ "space": space }), tx),
            Some("instructions") => s.run("change.instructions", json!({ "space": space }), tx),
            Some("worktree") => s.run("worktree.new", json!({ "space": space }), tx),
            Some("request") => s.run("request.open", json!({ "space": space }), tx),
            Some("automations") => s.run("automations.open", json!({ "space": space }), tx),
            Some("up") => s.run("space.shift", json!({ "id": space, "to": "up" }), tx),
            Some("down") => s.run("space.shift", json!({ "id": space, "to": "down" }), tx),
            Some("rename") => s.run("space.rename", json!({ "id": space }), tx),
            Some("close") => s.run("space.close", json!({ "id": space }), tx),
            _ => {}
        }
    });
}

/// A folder's in the Spaces list: rename, its place, remove.
pub fn folder(s: &mut Rundr, id: &str, at: [f32; 2], tx: &mut Tx) {
    let (menu, id) = (rundr_feature_spaces::menu::of_folder(s, id), id.to_owned());
    s.context_menu(menu, at, tx, move |s: &mut Rundr, picked, tx| {
        if let Some((command, args)) = picked.and_then(|row| rundr_feature_spaces::menu::pick_of_folder(row, &id)) {
            s.run(command, args, tx);
        }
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

/// A tab's: rename it, put it away, where it is open in an editor or the file manager (its focused pane's folder, else its space's), close it.
pub fn tab(s: &mut Rundr, id: &str, at: [f32; 2], tx: &mut Tx) {
    let mut menu = Menu::new("Tab").item(Item::new("rename", "Rename")).item(Item::new("settle", "Put away")).separator();
    let place = s.open_in_tab(id);
    if let Some(place) = &place {
        menu = rundr_feature_open_in::menu::add(s, menu, place).separator();
    }
    let menu = menu.item(Item::new("close", "Close tab").danger(true));
    let id = id.to_owned();
    s.context_menu(menu, at, tx, move |s: &mut Rundr, picked, tx| {
        if let (Some(picked), Some(place)) = (picked, &place)
            && rundr_feature_open_in::menu::pick(s, picked, place, tx)
        {
            return;
        }
        let (name, args) = match picked {
            Some("rename") => ("tab.rename", json!({ "id": id })),
            Some("settle") => ("tab.settle", json!({ "id": id })),
            Some("close") => ("tab.close", json!({ "id": id })),
            _ => return,
        };
        s.run(name, args, tx);
    });
}

