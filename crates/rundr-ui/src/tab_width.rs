//! How wide the tabs of the title bar are: as wide as the longest title among them needs and no wider. The kit gives every tab one width (an equal share between the bounds it is given), so what is
//! found here is the upper bound: the width of the longest title, set as the kit's tab sets it, with what the kit's tab puts around it.

use rune_kit::Kit;

/// What a tab holds besides its title, in the kit's tab (`rune-kit` `shell/tab_strip/tab.rs`): 6 of padding, the 16 pt icon, a gap of 6, the title, the 16 pt the selected tab's title fades out over at its end (a
/// title that ends where its box ends has its last letter faded), the 20 pt end slot (the selected tab's title box stops 24 short of the tab's end, 6 of padding past it) and 2 of room for rounding.
const AROUND: f32 = 6.0 + 16.0 + 6.0 + 16.0 + 24.0 + 6.0 + 2.0;

/// The width a tab needs to show `title` whole, in points, measured as the title is laid out.
pub fn needs(k: &Kit, title: &str) -> f32 {
    AROUND + rune::text::measure(title, &[], crate::tokens::ty::tab_title(k), None).0.ceil()
}

/// The step the strip's width moves in: a title that gains or loses a letter or a digit does not re-width every tab.
const STEP: f32 = 8.0;

/// The widest tab the strip should give: what the longest of `titles` needs, rounded up to the next [`STEP`], between `min` and `max`.
pub fn widest(k: &Kit, titles: impl IntoIterator<Item = impl AsRef<str>>, min: f32, max: f32) -> f32 {
    let needed = titles.into_iter().map(|t| needs(k, t.as_ref())).fold(0.0, f32::max);
    ((needed / STEP).ceil() * STEP).max(min).min(max)
}
