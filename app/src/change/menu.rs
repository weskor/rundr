//! The bar's `⋯` menu: everything the old header and sub-bar spread over their controls, one list of 28 pt rows, drawn by `opencode-ui`'s popup engine
//! (`menu-v2`: a 6 pt surface on `layer1`, submenus beside their row, the keys that do the same as keycaps at the row's end, a check at the right). Each entry
//! runs the command it always had (a key, the palette and a press are one path), none of them starts a generation or a send by itself: "Regenerate
//! walkthrough…" asks first (its own dialog), "Send review…" opens the preview whose confirm button is the only thing that sends. The request's own
//! settings (Refresh) are here too, since the Overview page has no controls of its own.

use rundr_feature_review::traits::*;
use rundr_change::options::{Opt, split_cramped};
use rundr_change::bar::Id;
use rundr_change::tree::followed;
use super::ChangeView;
use rundr_feature_walkthrough::traits::InstructionsActs;
use rundr_change::Mode;
use rundr_ui::buttons::icon_button;
use rundr_ui::menu::cmd as row;
use rundr_settings::ChangeLayout;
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
    let p = rundr_feature_review::pal(s);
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
        "automations" => run(s, "automations.open", json!({ "space": space }), tx),
        "export" => s.change_export(tx),
        "send" => run(s, "change.send", Value::Null, tx),
        "refresh" => run(s, "requests.refresh", Value::Null, tx),
        "prev-file" | "next-file" => run(s, "change.move", json!({ "to": id }), tx),
        "back" => run(s, "change.mode", json!({ "mode": "walkthrough" }), tx),
        "step-previous" | "step-next" => run(s, "change.walk", json!({ "to": &id[5..] }), tx),
        "speak" => run(s, "change.walk", json!({ "to": "play" }), tx),
        "open-review" => run(s, "change.walk", json!({ "to": "open" }), tx),
        "request" => run(s, "request.open", json!({ "space": space }), tx),
        "checks" => run(s, "change.overview", json!({ "section": "checks" }), tx),
        "expand" => s.fold_every_range(true, tx),
        "collapse" => s.fold_every_range(false, tx),
        "threads" => run(s, "change.discussion", json!({ "to": "unresolved" }), tx),
        "notes" => run(s, "change.notes", Value::Null, tx),
        "viewed" => {
            if let Some(f) = s.changes.get(space).and_then(|v| followed(&v.body.rows, v.nav.cursor, &v.nav.visible)) {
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
    // The walkthrough's model and the instructions it is written with: the dialogs its menu and its cards open.
    if on_range && s.instructions_repo(space).is_some() {
        menu = menu.item(row("instructions", rundr_feature_walkthrough::instructions::BUTTON_LABEL, "", true));
    }
    menu = menu.item(row("model", "Walkthrough model\u{2026}", "", true));
    menu = menu.item(row("export", "Export notes", "", ready));
    menu = menu.item(row("send", "Send review\u{2026}", "", ready));
    if has_request {
        menu = menu.separator().item(row("refresh", "Refresh request", "", true));
    }
    // What the bar has no room for at this width (`rundr_change::bar`), in the order it gave them up: each is an item here, so nothing is out of reach.
    let (plan, _) = super::header::plan_of(s, v, space);
    let gone = |id: Id| !plan.shown(id);
    let review = v.is_some_and(|v| v.mode == Mode::Review && v.ready_to_read());
    if review && gone(Id::Fold) {
        menu = menu.separator().item(row("expand", "Expand all unchanged lines", "z R", true)).item(row("collapse", "Collapse all unchanged lines", "z M", true));
    }
    if review && gone(Id::Counts) {
        let (open, notes) = v.map_or((0, 0), |v| (v.all_ref().discuss.unresolved(), v.listed_notes().len()));
        menu = menu.separator();
        if open > 0 {
            menu = menu.item(row("threads", &format!("{open} {}", if open == 1 { "thread waits for your answer" } else { "threads wait for your answer" }), "] d", true));
        }
        menu = menu.item(row("notes", &if notes == 0 { "Notes".to_owned() } else { format!("{notes} {}", if notes == 1 { "note" } else { "notes" }) }, "space n", true));
    }
    if review
        && gone(Id::Viewed)
        && let Some((viewed, allowed)) = v.and_then(|v| followed(&v.body.rows, v.nav.cursor, &v.nav.visible).map(|f| (v.tick(f) == Some(Tick::Viewed), v.tick_allowed(f))))
    {
        menu = menu.separator().item(row("viewed", "Viewed", "M", allowed).checked(viewed));
    }
    if review && gone(Id::Nav) {
        menu = menu.separator().item(row("prev-file", "Previous file", "[", true)).item(row("next-file", "Next file", "]", true));
    }
    if review && gone(Id::Back) {
        menu = menu.separator().item(row("back", "Back to the walkthrough", "w", true));
    }
    let walk = v.is_some_and(|v| v.mode == Mode::Walkthrough && rundr_feature_walkthrough::bar::applies(v));
    let writing = v.is_some_and(|v| v.lesson.generation.running());
    let speaks = rundr_feature_walkthrough::host::WalkSpeech::voice(s).supported;
    type Group<'a> = (bool, &'a [(&'a str, &'a str)], &'a str);
    let groups: [Group; 4] = [
        (walk && gone(Id::Arrows) && !writing, &[("step-previous", "Previous step"), ("step-next", "Next step")], ""),
        (walk && plan.level(Id::Open) == 2, &[("open-review", "Open this step in Review")], "Enter"),
        (walk && gone(Id::Speak) && speaks, &[("speak", "Speak this step")], ""),
        (gone(Id::Request) && has_request, &[("request", "Open the request in the browser"), ("checks", "Show the checks")], ""),
    ];
    for (_, items, keys) in groups.into_iter().filter(|g| g.0) {
        menu = items.iter().fold(menu.separator(), |m, (id, label)| m.item(row(id, label, keys, true)));
    }
    let st = &s.settings;
    let mut options = Menu::new("Diff options").min_width(OPTIONS_W)
        .item(row("whitespace", "Hide whitespace changes", "space w", true).checked(st.change_hide_whitespace))
        .item(row("tests", "Hide test files", "space h", true).checked(st.change_hide_tests))
        .item(row("wrap", "Wrap lines", "space l", true).checked(st.change_wrap_lines));
    if has_request {
        options = options.item(row("discussion", "Show discussion", "space d", true).checked(st.change_discussion));
    }
    let cramped = v.is_some_and(|v| v.split_no_room());
    for layout in ChangeLayout::ALL {
        let id = match layout {
            ChangeLayout::Unified => "unified",
            ChangeLayout::Split => "split",
        };
        let mut item = row(id, layout.label(), "", true).checked(st.change_layout == layout);
        if layout == ChangeLayout::Split && cramped {
            item = item.hint(split_cramped(v.map_or(0.0, |v| v.body.diff_w)));
        }
        options = options.item(item);
    }
    menu = menu.separator().submenu_enabled("diff-options", "Diff options", v.is_some_and(|v| v.mode == Mode::Review), options);
    menu.separator().item(row("automations", "Automations for this workspace\u{2026}", "", true)).item(row("keys", "Keyboard shortcuts", "?", true))
}

/// Opens the menu under the button: built from the state as it is at the press, answered by [`act`].
fn open_menu(s: &mut Rundr, tx: &mut Tx) {
    let Some(space) = s.change_front().map(str::to_owned) else { return };
    let menu = menu_of(s, s.changes.get(&space), &space);
    s.show_menu(menu, ANCHOR, tx, move |s: &mut Rundr, id: Option<&str>, tx: &mut Tx| {
        if let Some(id) = id {
            act(s, id, &space, tx);
        }
    });
}

/// The menu open, for a scene (a scene has no press to open it with).
pub fn open_in_scene(s: &mut Rundr) {
    open_menu(s, &mut Tx::default());
}
