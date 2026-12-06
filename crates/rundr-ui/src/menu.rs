//! What the drawn menus (`opencode_ui::popup`) are made of that a feature builds the same way.

use opencode_ui::popup::Item;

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
