//! The header's `⋯` menu: everything the old header and sub-bar spread over their controls, one list of 28 pt rows. Each entry runs the command it
//! always had (a key, the palette and a press are one path), none of them starts a generation or a send by itself: "Regenerate walkthrough…"
//! asks first (its own dialog), "Send review…" opens the preview whose confirm button is the only thing that sends.

use super::super::options::{Opt, SPLIT_CRAMPED};
use super::super::tree::followed;
use rundr_explain::coverage::Tick;
use super::super::{ChangeView, Mode};
use super::frame::icon_button;
use crate::settings::ChangeLayout;
use crate::state::Rundr;
use opencode_ui::palette::kit;
use rune::{El, Key, KeyEvent, Tx};
use rune_kit::{Menu, MenuEntry, MenuItem, Placement};
use rune_theme_opencode::icons as ic;
use serde_json::json;

/// The menu's least width: the longest entry and its key.
const MENU_W: f32 = 232.0;

/// The button and, while the menu is open, its popover (put into `layer`). The button is the Diff options button's kind: it does not take the
/// keyboard, so whichever way the menu closes the keys are the view's again; while the menu is open a key it does not use closes it and goes to the
/// view (`Rundr::change_options_key`).
pub fn build(s: &Rundr, v: Option<&ChangeView>, space: &str, layer: &mut Vec<El>) -> El {
    let p = super::pal(s);
    let k = kit(p);
    let button = icon_button(p, "change-menu", &ic::OUTLINE_DOTS, "More", 28.0, s.change_options_open).expanded(s.change_options_open).on_press_tx(|s: &mut Rundr, _tx: &mut Tx| {
        s.change_options_open = !s.change_options_open;
        s.next_sub_open = false;
    });
    let mut menu = Menu::new("change-menu-pop")
        .trigger(button)
        .open(s.change_options_open)
        .min_width(MENU_W)
        .placement(Placement::BottomEnd)
        .gutter(4.0)
        .on_close(|s: &mut Rundr| {
            s.change_options_open = false;
            s.next_sub_open = false;
        });
    let on_range = v.is_some_and(|v| v.on_range());
    let ready = v.is_some_and(|v| v.ready_to_read());
    let run = |name: &'static str, args: serde_json::Value| {
        move |s: &mut Rundr, tx: &mut Tx| {
            s.change_options_open = false;
            s.next_sub_open = false;
            s.run(name, args.clone(), tx)
        }
    };
    if v.is_some_and(|v| v.has_picker()) {
        menu = menu.item(MenuItem::new("Compare against\u{2026}").shortcut("space c").on_select_tx(run("change.commits", serde_json::Value::Null)));
    }
    menu = menu.item(MenuItem::new("Regenerate walkthrough\u{2026}").disabled(!ready || !on_range).on_select_tx(run("change.generate", serde_json::Value::Null)));
    menu = menu.item(MenuItem::new("Export notes").disabled(!ready).on_select_tx(|s: &mut Rundr, tx: &mut Tx| {
        s.change_options_open = false;
        s.change_export(tx);
    }));
    menu = menu.item(MenuItem::new("Send review\u{2026}").disabled(!ready).on_select_tx(run("change.send", serde_json::Value::Null)));
    if s.request_info(space).is_some() || s.request_details_of(space).is_some() {
        let tell = s.tell_setting(space);
        let target = space.to_owned();
        menu = menu.separator().item(MenuItem::new("Tell the agent").checked(tell.on).on_select_tx(move |s: &mut Rundr, tx: &mut Tx| {
            s.run("request.tell", json!({ "space": target, "value": if tell.on { "off" } else { "on" } }), tx);
        }));
    }
    // What the toolbar has no room for at this width (see `review::Folded`), in the order it gave them up.
    let gone = v.filter(|v| v.mode == Mode::Review && v.ready_to_read()).map(|v| super::review::folded(s, v, space)).unwrap_or_default();
    if gone.fold {
        menu = menu
            .separator()
            .item(MenuItem::new("Expand all unmodified lines").shortcut("z R").on_select_tx(|s: &mut Rundr, tx: &mut Tx| {
                s.change_options_open = false;
                s.next_fold_all(true, tx);
            }))
            .item(MenuItem::new("Collapse all unmodified lines").shortcut("z M").on_select_tx(|s: &mut Rundr, tx: &mut Tx| {
                s.change_options_open = false;
                s.next_fold_all(false, tx);
            }));
    }
    if gone.counts {
        let (open, notes) = v.map_or((0, 0), |v| (v.all_ref().discuss.unresolved(), v.listed_notes().len()));
        menu = menu.separator();
        if open > 0 {
            menu = menu.item(MenuItem::new(format!("{open} open {}", if open == 1 { "thread" } else { "threads" })).shortcut("] d").on_select_tx(run("change.discussion", json!({ "to": "unresolved" }))));
        }
        menu = menu.item(MenuItem::new(if notes == 0 { "Notes".to_owned() } else { format!("{notes} {}", if notes == 1 { "note" } else { "notes" }) }).shortcut("space n").on_select_tx(run("change.notes", serde_json::Value::Null)));
    }
    if gone.viewed
        && let Some((f, viewed, allowed)) = v.and_then(|v| followed(&v.rows, v.cursor, &v.visible).map(|f| (f, v.tick(f) == Some(Tick::Viewed), v.tick_allowed(f))))
    {
        menu = menu.separator().item(MenuItem::new("Viewed").checked(viewed).shortcut("M").disabled(!allowed).on_select_tx(move |s: &mut Rundr, tx: &mut Tx| {
            s.change_options_open = false;
            s.change_tick(f, tx);
        }));
    }
    let st = &s.settings;
    let mut options = vec![
        MenuEntry::item(MenuItem::new("Hide whitespace changes").checked(st.change_hide_whitespace).shortcut("space w").on_select_tx(|s: &mut Rundr, tx: &mut Tx| s.change_pick_option(Opt::Whitespace, None, tx))),
        MenuEntry::item(MenuItem::new("Hide test files").checked(st.change_hide_tests).shortcut("space h").on_select_tx(|s: &mut Rundr, tx: &mut Tx| s.change_pick_option(Opt::HideTests, None, tx))),
        MenuEntry::item(MenuItem::new("Wrap lines").checked(st.change_next_wrap).shortcut("space l").on_select_tx(|s: &mut Rundr, tx: &mut Tx| s.change_pick_option(Opt::Wrap, None, tx))),
    ];
    if s.request_info(space).is_some() || s.request_details_of(space).is_some() {
        options.push(MenuEntry::item(MenuItem::new("Show discussion").checked(st.change_discussion).shortcut("space d").on_select_tx(|s: &mut Rundr, tx: &mut Tx| s.change_pick_option(Opt::Discussion, None, tx))));
    }
    let cramped = v.is_some_and(|v| v.split_wanted_but_cramped(st.change_layout));
    for layout in ChangeLayout::ALL {
        let name = match layout {
            ChangeLayout::Unified => "unified",
            ChangeLayout::Split => "split",
        };
        let mut item = MenuItem::new(layout.label()).checked(st.change_layout == layout).on_select_tx(move |s: &mut Rundr, tx: &mut Tx| s.change_pick_option(Opt::Layout, Some(name), tx));
        if layout == ChangeLayout::Split && cramped {
            item = item.description(SPLIT_CRAMPED);
        }
        options.push(MenuEntry::item(item));
    }
    menu = menu.separator().item(MenuItem::new("Diff options").disabled(v.is_none_or(|v| v.mode != Mode::Review)).submenu(options, s.next_sub_open).on_submenu(|s: &mut Rundr, open| s.next_sub_open = open));
    menu = menu.item(MenuItem::new("Keyboard shortcuts").shortcut("?").on_select_tx(run("app.help", serde_json::Value::Null)));
    let trigger = menu.build(k, layer);
    // The open menu's surface is the last thing the kit put in the layer: its keys are offered here before the kit's items and focus navigation see
    // them, as the Diff options menu does.
    if s.change_options_open
        && !s.next_sub_open
        && let Some(surface) = layer.pop()
    {
        layer.push(surface.on_key(|s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| {
            if matches!(ev.key, Key::Right | Key::Left) {
                return false;
            }
            s.change_options_key(ev, tx)
        }));
    }
    trigger
}
