//! Live numbers that roll like an odometer, backed by Kit's `RollingText` port: each digit
//! place is a wheel behind a tight `clip_fade_linear` window, rolling up as the number grows and
//! down as it shrinks at full opacity, with tabular digits and width gliding smoothly.

use rune::{Color, El, Spring, TextStyle};
use rune_kit::RollingText;

/// House spring for odometer rolls: Motion.dev `{ visualDuration: 0.30, bounce: 0.0 }`.
pub const SPRING: Spring = crate::roll::ROLL;

/// `text`, showing the number `value`, keyed `key` (unique in the window and stable between
/// builds), in `font` with tabular digits. It widens to the right.
pub fn odometer(key: impl Into<String>, text: impl Into<String>, value: f64, font: TextStyle, color: Color) -> El {
    build(RollingText::new(key, text), value, font, color)
}

/// [`odometer`] for a number set against its right edge, so it widens to the left: new digits
/// roll in where they rest instead of sliding in with it.
pub fn odometer_end(key: impl Into<String>, text: impl Into<String>, value: f64, font: TextStyle, color: Color) -> El {
    build(RollingText::new(key, text).trailing(), value, font, color)
}

/// Alias of [`odometer`]: the ported `RollingText` cascades new digits outward automatically
/// while changed digits land together.
pub fn odometer_staggered(key: impl Into<String>, text: impl Into<String>, value: f64, font: TextStyle, color: Color) -> El {
    odometer(key, text, value, font, color)
}

/// How far the first and the last digit of an odometer reach past its digits' advance: `RollingText` pads each digit's slot by 0.15 em on both sides (and pulls it back with a negative margin) so an italic's
/// overhang is not cut. rundr's patch: the odometer has that much padding and the same negative margin, so its box holds its digits' slots (no box is wider than its parent) and it lays out as the digits alone do.
/// Its own parent must hold it in turn: the room is the padding of a button, or of the row that holds it ([`overhang`]).
pub fn overhang(font: TextStyle) -> f32 {
    font.size * 0.15
}

fn build(label: RollingText, value: f64, font: TextStyle, color: Color) -> El {
    let side = overhang(font);
    label
        .value(value)
        .font(font.features("\"tnum\""))
        .color(color)
        .spring(SPRING)
        .build(crate::palette::kit(crate::palette::pal(true)))
        .px(side)
        .mx(-side)
}
