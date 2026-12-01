//! The header's `⋯` menu: everything the old header and sub-bar spread over their controls, one list of 28 pt rows, drawn by `opencode-ui`'s popup engine
//! (`menu-v2`: a 6 pt surface on `layer1`, submenus beside their row, the keys that do the same as keycaps at the row's end, a check at the right). Each entry
//! runs the command it always had (a key, the palette and a press are one path), none of them starts a generation or a send by itself: "Regenerate
//! walkthrough…" asks first (its own dialog), "Send review…" opens the preview whose confirm button is the only thing that sends. The request's own
//! settings (Refresh, Tell the agent) are here too, since the Overview page has no controls of its own.

use super::super::options::{Opt, SPLIT_CRAMPED};
use super::super::tree::followed;
use super::super::{ChangeView, Mode};
use super::frame::icon_button;
use super::host::cmd as row;
use crate::settings::ChangeLayout;
use crate::state::Rundr;
use opencode_ui::popup::{Align, Menu, MenuButton as _};
use rune::{El, Tx};
use rundr_explain::coverage::Tick;
use rune_theme_opencode::icons as ic;
use serde_json::{Value, json};

/// The menu's anchor, and the key of the button that opens it.
pub const ANCHOR: &str = "change-menu";

/// The least width of the menu: the longest entry and its keys.
const MENU_W: f32 = 232.0;

/// The least width of the Diff options submenu: "Hide whitespace changes" and its keys.
const OPTIONS_W: f32 = 264.0;

/// The `⋯` button, which opens the menu under it. It does not take the keyboard, so however the menu closes the keys are the view's again.
pub fn build(s: &Rundr) -> El {
    let p = super::pal(s);
    let open = s.oc.popup.open_at(ANCHOR);
    icon_button(p, ANCHOR, &ic::OUTLINE_DOTS, "More", 28.0, open).expanded(open).menu_button(ANCHOR, |s: &mut Rundr, tx: &mut Tx| open_menu(s, tx))
}

/// What a row does once it is picked: the id the row had, and what the menu stood on when it was built.
fn act(s: &mut Rundr, id: &str, space: &str, tx: &mut Tx) {
    let run = |s: &mut Rundr, name: &str, args: Value, tx: &mut Tx| s.run(name, args, tx);
    match id {
        "compare" => run(s, "change.commits", Value::Null, tx),
        "regenerate" => run(s, "change.generate", Value::Null, tx),
        "instructions" => run(s, "change.instructions", json!({ "space": space }), tx),
        "model" => run(s, "app.settings", json!({ "section": crate::settings_page::models::SECTION }), tx),
        "export" => s.change_export(tx),
        "send" => run(s, "change.send", Value::Null, tx),
        "refresh" => run(s, "requests.refresh", Value::Null, tx),
        "tell" | "enter" => {
            let setting = s.tell_setting(space);
            let (command, on) = if id == "tell" { ("request.tell", setting.on) } else { ("request.tell_enter", setting.enter) };
            run(s, command, json!({ "space": space, "value": if on { "off" } else { "on" } }), tx);
        }
        "expand" => s.next_fold_all(true, tx),
        "collapse" => s.next_fold_all(false, tx),
        "threads" => run(s, "change.discussion", json!({ "to": "unresolved" }), tx),
        "notes" => run(s, "change.notes", Value::Null, tx),
        "viewed" => {
            if let Some(f) = s.changes.get(space).and_then(|v| followed(&v.rows, v.cursor, &v.visible)) {
                s.change_tick(f, tx);
            }
        }
        "whitespace" => s.change_pick_option(Opt::Whitespace, None, tx),
        "tests" => s.change_pick_option(Opt::HideTests, None, tx),
        "wrap" => s.change_pick_option(Opt::Wrap, None, tx),
        "discussion" => s.change_pick_option(Opt::Discussion, None, tx),
        "unified" => s.change_pick_option(Opt::Layout, Some("unified"), tx),
        "split" => s.change_pick_option(Opt::Layout, Some("split"), tx),
        "keys" => run(s, "app.help", Value::Null, tx),
        _ => {}
    }
}

/// The menu as the view stands now.
fn menu_of(s: &Rundr, v: Option<&ChangeView>, space: &str) -> Menu {
    let on_range = v.is_some_and(|v| v.on_range());
    let ready = v.is_some_and(|v| v.ready_to_read());
    let has_request = s.request_info(space).is_some() || s.request_details_of(space).is_some();
    let mut menu = Menu::new("More").align(Align::End).min_width(MENU_W);
    if v.is_some_and(|v| v.has_picker()) {
        menu = menu.item(row("compare", "Compare against\u{2026}", "space c", true));
    }
    menu = menu.item(row("regenerate", "Regenerate walkthrough\u{2026}", "", ready && on_range));
    // The walkthrough's model and the instructions it is written with: the dialogs the classic view opens from its menu and its cards.
    if on_range && s.instructions_repo(space).is_some() {
        menu = menu.item(row("instructions", super::super::instructions::BUTTON_LABEL, "", true));
    }
    menu = menu.item(row("model", "Walkthrough model\u{2026}", "", true));
    menu = menu.item(row("export", "Export notes", "", ready));
    menu = menu.item(row("send", "Send review\u{2026}", "", ready));
    if has_request {
        let tell = s.tell_setting(space);
        menu = menu
            .separator()
            .item(row("refresh", "Refresh request", "", true))
            .item(row("tell", "Tell the agent", "", true).checked(tell.on))
            .item(row("enter", "Press Enter after it", "", tell.on).checked(tell.enter));
    }
    // What the toolbar has no room for at this width (see `review::Folded`), in the order it gave them up.
    let gone = v.filter(|v| v.mode == Mode::Review && v.ready_to_read()).map(|v| super::review::folded(s, v, space)).unwrap_or_default();
    if gone.fold {
        menu = menu.separator().item(row("expand", "Expand all unmodified lines", "z R", true)).item(row("collapse", "Collapse all unmodified lines", "z M", true));
    }
    if gone.counts {
        let (open, notes) = v.map_or((0, 0), |v| (v.all_ref().discuss.unresolved(), v.listed_notes().len()));
        menu = menu.separator();
        if open > 0 {
            menu = menu.item(row("threads", &format!("{open} open {}", if open == 1 { "thread" } else { "threads" }), "] d", true));
        }
        menu = menu.item(row("notes", &if notes == 0 { "Notes".to_owned() } else { format!("{notes} {}", if notes == 1 { "note" } else { "notes" }) }, "space n", true));
    }
    if gone.viewed
        && let Some((viewed, allowed)) = v.and_then(|v| followed(&v.rows, v.cursor, &v.visible).map(|f| (v.tick(f) == Some(Tick::Viewed), v.tick_allowed(f))))
    {
        menu = menu.separator().item(row("viewed", "Viewed", "M", allowed).checked(viewed));
    }
    let st = &s.settings;
    let mut options = Menu::new("Diff options").min_width(OPTIONS_W)
        .item(row("whitespace", "Hide whitespace changes", "space w", true).checked(st.change_hide_whitespace))
        .item(row("tests", "Hide test files", "space h", true).checked(st.change_hide_tests))
        .item(row("wrap", "Wrap lines", "space l", true).checked(st.change_next_wrap));
    if has_request {
        options = options.item(row("discussion", "Show discussion", "space d", true).checked(st.change_discussion));
    }
    let cramped = v.is_some_and(|v| v.split_wanted_but_cramped(st.change_layout));
    for layout in ChangeLayout::ALL {
        let id = match layout {
            ChangeLayout::Unified => "unified",
            ChangeLayout::Split => "split",
        };
        let mut item = row(id, layout.label(), "", true).checked(st.change_layout == layout);
        if layout == ChangeLayout::Split && cramped {
            item = item.hint(SPLIT_CRAMPED);
        }
        options = options.item(item);
    }
    menu = menu.separator().submenu_enabled("diff-options", "Diff options", v.is_some_and(|v| v.mode == Mode::Review), options);
    menu.item(row("keys", "Keyboard shortcuts", "?", true))
}

/// Opens the menu under the button: built from the state as it is at the press, answered by [`act`].
fn open_menu(s: &mut Rundr, tx: &mut Tx) {
    let Some(space) = s.change_front().map(str::to_owned) else { return };
    let menu = menu_of(s, s.changes.get(&space), &space);
    s.next_menu(menu, ANCHOR, tx, move |s: &mut Rundr, id: Option<&str>, tx: &mut Tx| {
        if let Some(id) = id {
            act(s, id, &space, tx);
        }
    });
}

/// The menu open, for a scene (a scene has no press to open it with).
pub fn open_in_scene(s: &mut Rundr) {
    open_menu(s, &mut Tx::default());
}
