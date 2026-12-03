//! What the drawn menus (`opencode_ui::popup`) are made of that a feature builds the same way.

use opencode_ui::popup::Item;

/// A menu row for a command: its title, the keys that do the same as keycaps at the row's end ("space w": `Space` `W`), enabled or not.
pub fn cmd(id: &str, title: &str, keys: &str, enabled: bool) -> Item {
    let item = Item::new(id, title).enabled(enabled);
    if keys.is_empty() {
        return item;
    }
    let cap = |word: &str| match word {
        "space" => "Space".to_owned(),
        "ctrl" => "Ctrl".to_owned(),
        "enter" => "Enter".to_owned(),
        w if w.chars().count() == 1 => w.to_uppercase(),
        w => w.to_owned(),
    };
    item.keycaps(keys.split([' ', '+']).filter(|w| !w.is_empty()).map(cap).collect())
}
