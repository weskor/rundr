//! The Settings page in one column (a page under 720 pt: `rundr_ui::page::split`): the nav has no room beside the section, so the section has at its top a button naming it that opens a menu of them all
//! (OpenCode's popup menu, the one the Changes view's `⋯` uses). Back and the search are the page header's. The sections, their rows and the search's results are the page's own.

use super::Section;
use crate::*;
use opencode_ui::popup::{Align, Item, Menu, MenuButton as _};
use rune::{El, Tx, icon, row, text};
use rune_kit::Kit;
use rune_theme_opencode::icons as ic;

/// The menu's anchor, and the key of the button that opens it.
pub const ANCHOR: &str = "settings-mobile-menu";

/// The bar: Back to the app, and the section selector (while the search shows its results, "Results").
pub fn bar<H: PageView>(s: &H, k: &Kit, searching: bool) -> El {
    let c = &k.c;
    let current = if searching { "Results" } else { s.page().section.title() };
    let open = s.menu_open_at(ANCHOR);
    let trigger = row()
        .key(ANCHOR)
        .role("button")
        .focusable(true)
        .preserve_focus_on_press(false)
        .label(format!("Section: {current}"))
        .h(28.0)
        .px(10.0)
        .gap(6.0)
        .center_y().radius(rundr_ui::tokens::radius::CONTROL)
        .fill(c.layer_01)
        .hover(c.layer_02)
        .child(text(current).font(k.ty.ui_medium).color(c.text_base))
        .child(icon(&ic::CHEVRON_DOWN, 16.0).color(c.icon_muted))
        .menu_button(ANCHOR, |s: &mut H, tx: &mut Tx| open_menu(s, tx));
    let trigger = rundr_ui::menu::trigger(trigger, rundr_ui::tokens::colors(k.dark), open);
    row().key("settings-mobile-nav").w_full().center_y().child(trigger)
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
