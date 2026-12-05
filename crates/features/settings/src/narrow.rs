//! The Settings page in a narrow window (`crate::narrow`; OpenCode's `features/settings/src/shell.rs`, `narrow_bar`): the rail has no room beside the page, so
//! the page has a bar at the top, "Back" at its leading end and, at the other, a button naming the section that opens a menu of them all (OpenCode's popup menu,
//! the one the Changes view's `⋯` uses), and the search field under it. The sections, their rows and the search's results are the page's own.

use super::{Section, search_field};
use crate::*;
use opencode_ui::popup::{Align, Item, Menu, MenuButton as _};
use rune::{El, Tx, col, icon, row, text};
use rune_kit::Kit;
use rune_theme_opencode::icons as ic;

/// The menu's anchor, and the key of the button that opens it.
pub const ANCHOR: &str = "settings-mobile-menu";

/// The bar: Back to the app, and the section selector (while the search shows its results, "Results").
pub fn bar<H: PageView>(s: &H, k: &Kit, searching: bool) -> El {
    let c = &k.c;
    let back = row()
        .key("settings-back")
        .role("button")
        .label("Back to app")
        .h(28.0)
        .px(6.0)
        .gap(8.0)
        .center_y().radius(rundr_ui::tokens::radius::CONTROL)
        .hover(c.hover)
        .on_press(|s: &mut H| close_settings(s))
        .child(icon(&ic::ARROW_LEFT, 16.0).color(c.icon_muted))
        .child(text("Back").font(k.ty.ui).color(c.text_muted));
    let back = rundr_ui::widgets::help_keys(rundr_ui::widgets::tip(back, "Back to app"), ["Esc"]);
    let current = if searching { "Results" } else { s.page().section.title() };
    let open = s.menu_open_at(ANCHOR);
    let trigger = row()
        .key(ANCHOR)
        .role("button")
        .label(format!("Section: {current}"))
        .expanded(open)
        .h(28.0)
        .px(10.0)
        .gap(6.0)
        .center_y().radius(rundr_ui::tokens::radius::CONTROL)
        .fill(if open { c.layer_02 } else { c.layer_01 })
        .hover(c.layer_02)
        .child(text(current).font(k.ty.ui_medium).color(c.text_base))
        .child(icon(&ic::CHEVRON_DOWN, 16.0).color(c.icon_muted))
        .menu_button(ANCHOR, |s: &mut H, tx: &mut Tx| open_menu(s, tx));
    row().key("settings-mobile-nav").w_full().px(8.0).py(8.0).center_y().justify_between().child(back).child(trigger)
}

/// The search field under the bar.
pub fn search<H: PageView>(s: &H, k: &Kit) -> El {
    col().key("settings-mobile-search").w_full().px(8.0).pb(8.0).child(search_field(s, k))
}

fn open_menu<H: PageView>(s: &mut H, tx: &mut Tx) {
    let searching = !s.page().search.text.trim().is_empty();
    let mut menu = Menu::new("Settings").align(Align::End).min_width(200.0);
    for section in Section::ALL {
        menu = menu.item(Item::new(section.id(), section.title()).checked(!searching && s.page().section == section));
    }
    s.show_menu(menu, ANCHOR, tx, Box::new(|s: &mut H, id: Option<&str>, _tx: &mut Tx| {
        if let Some((section, _)) = id.and_then(Section::locate::<H>) {
            s.page_mut().section = section;
            s.page_mut().search = rune::TextEdit::new("");
            s.page_mut().shortcuts.leave();
        }
    }));
}
