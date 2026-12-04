//! The card: what holds content in the window. Every surface under the titlebar (a pane, the Changes view, the Files pane, the Settings and Automations pages, the empty
//! window) is a `raised` card of `base` on the `deep` ground, `radius::CARD` round, `INSET` from every edge of its area and `SEAM` from the next card: seams are space, not
//! lines (`docs/design-system.md`, "Cards on a ground"). A header inside a card has the card's own fill and a 0.5 pt rule under it, never a band of another grey.
//!
//! A card is two elements, as OpenCode's is (`features/panels/src/view/mod.rs`, `card_frame`): [`raised`] is the card (fill, radius, shadows, the key and the size the
//! caller gives it) and holds one child, [`clipped`], which holds the content and cuts it to the corners. They are two because a clip cuts the element's own shadow
//! with everything else (`El::clip_rounded`: "this element and its descendants"), so a card that clipped itself would have none. A card that flies (a pane, the peek: `matched_crop`)
//! holds its content unclipped: a clip inside a flight takes the flight's landed rectangle and hides the header and the first lines while it flies.

use crate::tokens::{elevation::Elevated as _, radius, space};
use opencode_ui::palette::Pal;
use rune::{El, col};

/// The area a card lies in, under the titlebar: the `deep` ground, `INSET` from the sidebar, the right edge and the bottom (the top is the titlebar's own 44 pt, whose
/// controls sit 8 pt in). It grows to fill the column it is in.
pub fn area(key: &str, p: &Pal) -> El {
    area_beside(key, p, space::INSET)
}

/// [`area`] with `right` points on its right instead of `INSET`: the terminals' area while the side region is beside them (the divider between the two cards is the gap, so nothing is left on the
/// terminals' side of it).
pub fn area_beside(key: &str, p: &Pal, right: f32) -> El {
    col().key(key.to_owned()).grow(1.0).w_full().min_w(0.0).min_h(0.0).pl(space::INSET).pr(right).pb(space::INSET).fill(p.bg_deep)
}

/// A card: `base`, `radius::CARD`, lit by `raised` (a ring, a lit top edge and two soft drops in dark; the same ring and drops at a few percent in light). Its size and key
/// are the caller's; its one child is [`clipped`].
pub fn raised(p: &Pal) -> El {
    col().radius(radius::CARD).fill(p.bg_base).raised(p)
}

/// The content of a card: `e` (a column, or a row where the card lays its children out across) filling the card and cut to its corners.
pub fn clipped(e: El) -> El {
    e.w_full().grow(1.0).min_h(0.0).clip_rounded(radius::CARD)
}
