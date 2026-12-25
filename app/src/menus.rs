//! The window's right-click menus (the terminal, a space, an agent, a sub-agent, a tab): `opencode-ui`'s drawn menus on every platform
//! (`Rundr::context_menu`), never the platform's pop-up menu, which Linux does not have (rune answers it with nothing there) and which looked
//! different on each system. A row's id is the one the platform menu had; its keys, where the live keymap binds the command, are its keycaps.
//!
//! Which rows each has, their icons and their order are `rundr_ui::menus`'. Each opens at the press and runs the command the row names, the same command a key or the palette runs (`Rundr::run`).

use crate::state::Rundr;
use opencode_ui::popup::{Item, Menu};
use rundr_ui::menus;
use rune::Tx;
use serde_json::json;

/// The keycaps the live keymap has for a command.
fn caps(s: &Rundr) -> impl Fn(&str) -> Option<Vec<String>> + '_ {
    |action| s.keys.map.caps_for(action)
}

/// The rows of Open in for `place`, where there is one.
fn open_rows<'a>(s: &'a Rundr, place: &'a Option<rundr_feature_open_in::menu::Place>) -> menus::Others<'a> {
    place.as_ref().map(|place| Box::new(move |menu| rundr_feature_open_in::menu::add(s, menu, place)) as Box<dyn FnOnce(Menu) -> Menu>)
}

/// The terminal's: with a file link under the press, Open in is that file's, and "Open in rundr" where it is in the space's folder.
pub fn terminal(s: &mut Rundr, address: &str, at: [f32; 2], link: Option<rundr_term::LinkTarget>, tx: &mut Tx) {
    let place = match link {
        Some(rundr_term::LinkTarget::Path(path)) if !address.contains('/') => Some(file_link_place(s, address, &path)),
        _ => s.open_in_terminal(address),
    };
    let rows = place.as_ref().map(|place| {
        let s = &*s;
        Box::new(move |menu: Menu| {
            let menu = match (&place.shown, &place.target) {
                (Some(shown), rundr_feature_open_in::Target::File { .. }) => menu.group(shown.clone()),
                _ => menu,
            };
            rundr_feature_open_in::menu::add(s, menu, place)
        }) as Box<dyn FnOnce(Menu) -> Menu>
    });
    let menu = menus::terminal(pane_state(s, s.model.focused_pane().as_deref()), &caps(s), rows);
    s.context_menu(menu, at, tx, move |s: &mut Rundr, picked, tx| {
        if let (Some(id), Some(place)) = (picked, &place)
            && rundr_feature_open_in::menu::pick(s, id, place, tx)
        {
            return;
        }
        go(s, picked.and_then(|id| menus::pane_pick(id, None)), tx);
    });
}

fn go(s: &mut Rundr, run: Option<menus::Run>, tx: &mut Tx) {
    if let Some((name, args)) = run {
        s.run(name, args, tx);
    }
}

fn pane_state(s: &Rundr, pane: Option<&str>) -> menus::Pane {
    menus::Pane { zoomed: pane.is_some() && s.model.active_tab().is_some_and(|t| t.zoomed.as_deref() == pane), floats: pane.is_some() && s.float_pane() == pane }
}

/// A pane's own menu, from its header's ⋯ or a right-click on the header: that pane's splits, zoom and close, whichever pane has the keyboard.
fn pane_menu(s: &Rundr, pane: &str) -> Menu {
    menus::pane(pane_state(s, Some(pane)), &caps(s))
}

fn pane_pick(s: &mut Rundr, pane: &str, picked: Option<&str>, tx: &mut Tx) {
    go(s, picked.and_then(|id| menus::pane_pick(id, Some(pane))), tx);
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
    if in_view || (s.panes.focused_key.is_none() && s.change_front().is_some()) { tx.focus(crate::change::host::SINK, false) } else { s.focus_element(tx) }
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

/// A space's (`request`: its request is watched). What needs its folder is off, with the reason, for a space on another machine.
pub fn space(s: &mut Rundr, space: &str, request: bool, at: [f32; 2], tx: &mut Tx) {
    let place = s.open_in_space(space);
    let (up, down) = s.space_shifts(space);
    let shift = |id: &str, title: &str, on| {
        let item = Item::new(id, title).enabled(on);
        match caps(s)(&format!("space.shift:{id}")) { Some(caps) => item.keycaps(caps), None => item }
    };
    let moves = rundr_feature_spaces::menu::moves(s, space, shift("up", "Move up", up), shift("down", "Move down", down));
    let known = menus::Space {
        remote: s.change_is_remote(space).then_some([rundr_feature_files::REMOTE, rundr_feature_worktree::dialog::REMOTE_ONLY]),
        repo: s.worktree_repo_known(space),
        request,
        folded: rundr_feature_spaces::menu::has_trees(s, space).then(|| s.folded(&rundr_feature_spaces::menu::fold_key(space))),
    };
    let menu = menus::space(&known, &caps(s), moves, open_rows(s, &place));
    let space = space.to_owned();
    s.context_menu(menu, at, tx, move |s: &mut Rundr, picked, tx| {
        if let (Some(id), Some(place)) = (picked, &place)
            && rundr_feature_open_in::menu::pick(s, id, place, tx)
        {
            return;
        }
        go(s, picked.and_then(|id| rundr_feature_spaces::menu::pick(id, &space).or_else(|| menus::space_pick(id, &space))), tx);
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

/// An agent's: go to its terminal, peek at it, its space's changes, pin it to the top of the list (or let it go), end its terminal.
pub fn agent(s: &mut Rundr, address: &str, at: [f32; 2], tx: &mut Tx) {
    let space = s.space_of_address(address);
    let menu = menus::agent(s.tracker.pins.iter().any(|p| p == address), space.is_some());
    let address = address.to_owned();
    s.context_menu(menu, at, tx, move |s: &mut Rundr, picked, tx| {
        if picked == Some("pin") {
            s.tracker.toggle_pin(&address);
            s.save_tracker();
        }
        go(s, picked.and_then(|id| menus::agent_pick(id, &address, space.as_deref())), tx);
    });
}

/// A sub-agent's: peek at it, keep it as a tab, end its terminal.
pub fn sub_agent(s: &mut Rundr, address: &str, at: [f32; 2], tx: &mut Tx) {
    let address = address.to_owned();
    s.context_menu(menus::sub_agent(), at, tx, move |s: &mut Rundr, picked, tx| go(s, picked.and_then(|id| menus::agent_pick(id, &address, None)), tx));
}

/// A tab's; Open in is its focused pane's folder, else its space's.
pub fn tab(s: &mut Rundr, id: &str, at: [f32; 2], tx: &mut Tx) {
    let place = s.open_in_tab(id);
    let (space, more) = s.model.space_of(id).map_or((None, false), |sp| (Some(sp.id.clone()), sp.tabs.len() > 1));
    let menu = menus::tab(more, &caps(s), open_rows(s, &place));
    let id = id.to_owned();
    s.context_menu(menu, at, tx, move |s: &mut Rundr, picked, tx| {
        if let (Some(picked), Some(place)) = (picked, &place)
            && rundr_feature_open_in::menu::pick(s, picked, place, tx)
        {
            return;
        }
        go(s, picked.and_then(|row| menus::tab_pick(row, &id, space.as_deref())), tx);
    });
}
