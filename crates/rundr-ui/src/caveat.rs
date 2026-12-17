//! The caveat mark: a small warning glyph next to a figure that is partial or left something out, whose tooltip says exactly what. One helper draws every mark, so every mark reads alike; what the tooltip
//! says and which marks a figure has is the model's (`rundr_change::caveat`: pure, tested there). The tooltip is the element's `help` and its accessible label is `Caveat: <what>`.

use rune::{El, icon};
use rune_kit::Kit;
use rune_theme_opencode::icons as ic;

/// The mark's size, a 14 pt glyph: next to `text_xsmall` and `small` figures without outweighing them.
pub const SIZE: f32 = crate::layout::icon::SMALL;

/// The mark: a 14 pt warning glyph (`warning.icon`) with `what` as its tooltip and `Caveat: <what>` as its accessible name, keyed `key`.
/// It is a picture, not a control: nothing on it presses and it never takes the keyboard.
pub fn mark(k: &Kit, key: impl rune::IntoMemoKey, what: impl Into<String>) -> El {
    let what = what.into();
    icon(&ic::CIRCLE_EXCLAMATION, SIZE).color(k.c.warning.icon).key(key).role("img").label(format!("Caveat: {what}")).help(what)
}

/// [`mark`] in `ink` (`icon_muted`) for a caveat that does not need the person: a figure that leaves something out says so quietly. `warning` is for what is to be looked at again (`mark`).
pub fn quiet(ink: rune::Color, key: impl rune::IntoMemoKey, what: impl Into<String>) -> El {
    let what = what.into();
    icon(&ic::CIRCLE_EXCLAMATION, SIZE).color(ink).key(key).role("img").label(format!("Caveat: {what}")).help(what)
}
