//! What the drawn menus (`opencode_ui::popup`) are made of that a feature builds the same way.

use opencode_ui::popup::{Item, Menu};

/// A menu row for a command: its title, the keys that do the same as keycaps at the row's end ("space w": `Space` `W`), enabled or not.
pub fn cmd(id: &str, title: &str, keys: &str, enabled: bool) -> Item {
    let item = Item::new(id, title).enabled(enabled);
    if keys.is_empty() {
        return item;
    }
    item.keycaps(crate::widgets::keycaps(keys))
}

/// A row that toggles something: its state is a check, shown when it is on (`Item::checked`). Every menu's toggles are this, so a reader sees what is on without opening the thing the row does.
pub fn toggle(id: &str, title: &str, on: bool) -> Item {
    Item::new(id, title).checked(on)
}

/// A toggle in a menu whose other rows lead with icons: off, it is an empty 14 pt box outline in the slot's muted ink; on, the check in the icon ink, in the slot the others' icons are in (a check at the row's end,
/// [`toggle`]'s, would leave a hole where its neighbours have icons, and a row that reads as having none).
pub fn toggle_among_icons(id: &str, title: &str, on: bool) -> Item {
    if on { Item::new(id, title).icon(&rune_theme_opencode::icons::CHECK) } else { Item::new(id, title).slot_icon(&crate::icons::BOX_OUTLINE) }
}

/// A row that cannot be used: dimmed, and its reason after a `\u{b7}` in `muted` (`Item::hint`), never a faint word at the end (`Item::note` is a status). One reason said once for a group of rows is [`off_group`].
pub fn off(id: &str, title: &str, why: &str) -> Item {
    Item::new(id, title).enabled(false).hint(why)
}

/// A group of rows that one reason disables: the reason is on the first row, the others are dimmed and say nothing, so the menu does not repeat it.
pub fn off_group<'a>(rows: impl IntoIterator<Item = (&'a str, &'a str)>, why: &str) -> Vec<Item> {
    rows.into_iter().enumerate().map(|(i, (id, title))| if i == 0 { off(id, title, why) } else { Item::new(id, title).enabled(false) }).collect()
}

/// The trigger of an open menu stays `pressed` while the menu is open: its wash is the pressed one, and it says it is expanded. `open` is whether the menu that opens from this trigger is showing (the window asks its popup).
pub fn trigger(e: rune::El, c: &crate::tokens::Colors, open: bool) -> rune::El {
    if open { e.fill(c.pressed).expanded(true) } else { e }
}

/// The rows a menu may show before they scroll, from `top` (a trigger's lower edge, or a press) to 16 pt above the bottom of a window `window` high, both in layout points (what the zoom leaves of the
/// window's): never fewer than the 11.5 it has by default.
pub fn rows_under(top: f32, window: f32) -> f32 {
    let look = opencode_ui::popover::MENU;
    // Before the first frame (a scene opens its menu while it builds) nothing was measured: the scenes' own 800.
    let window = if window > 0.0 { window } else { 800.0 };
    ((window - top - 16.0 - 2.0 * look.inset) / look.row_h).floor().max(11.5)
}

/// `menu` that grows to the window's free height under `top` before its rows scroll (`Menu::rows_before_scroll`, [`rows_under`]).
pub fn fitted(menu: Menu, top: f32, window: f32) -> Menu {
    let rows = rows_under(top, window);
    if rows > 11.5 { menu.rows_before_scroll(rows) } else { menu }
}
