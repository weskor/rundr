//! The scroller every scrolling surface of the window is built with, after `opencode-ui`'s (`scroller.rs`, `scrollbar.css`, `scroll-view.css`; the
//! measuring of the gutter is adapted from `anomalyco/opencode-rune@be828df crates/opencode-ui/src/scroller.rs`, MIT, see `THIRD_PARTY_NOTICES.md`):
//!
//! - **The gutter.** While the content is taller than the viewport it keeps [`GUTTER`] (8 pt) of its width for the bar, and gives it back when it fits, so
//!   a box that does not scroll has no empty strip. The first layout learns whether it overflows and the view runs once more if that changed.
//! - **The pill.** A 4 pt `border_muted` pill 2 pt in from the edge, `border_strong` under the pointer or while dragged; it shows while the pointer is
//!   over the box or the box scrolls, holds after the last scroll (800 ms, rune-kit's `ScrollView` hold) and fades. Nothing about it polls: it is rune's
//!   live-value bar, so an idle window draws no frame for it (`app/tests/motion.rs`).
//! - **The cue.** Where content is cut under an edge the edge fades (`El::scroll_fade`, only while something is hidden under it) as OpenCode's lists and
//!   dialogs do: [`Cue::List`] 8 pt (`popover::List`), [`Cue::Body`] 16 pt (a dock's or dialog's scrolling box), [`Cue::Side`] a 16 pt feather (the sidebar's lists).
//!
//! [`area`] builds a scroll container from a sized viewport and its content; [`overlay`] puts the same pill on a viewport that something else built
//! (`popover::List`, `popup` menus), where the list's own padding is the room it leaves, as OpenCode's menus do.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use opencode_ui::palette::Pal;
use rune::{El, ScrollFade, ScrollSpec, Tx, col, el, row};
use rune_kit::{ScrollBar, ScrollBarStyle};

/// What the bar takes from the content's width while it overflows (`--scrollbar-size`).
pub const GUTTER: f32 = 8.0;

/// How a scrolling box says that it is cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    /// A list in a popover or the palette: `ScrollFade::strength(8)`.
    List,
    /// A dialog's body, a page, a dock: `ScrollFade::strength(16)`.
    Body,
    /// The sidebar's lists: `ScrollFade::feather(16)`.
    Side,
}

impl Cue {
    fn fade(self) -> ScrollFade {
        match self {
            Cue::List => ScrollFade::strength(8.0),
            Cue::Body => ScrollFade::strength(16.0),
            Cue::Side => ScrollFade::feather(16.0),
        }
    }
}

thread_local! {
    /// Each [`area`]'s last laid-out viewport and content heights, by key.
    static FITS: RefCell<HashMap<Rc<str>, [f32; 2]>> = RefCell::default();
}

fn overflowing([view, content]: [f32; 2]) -> bool {
    view > 0.0 && content - view > 0.5
}

/// The gutter [`area`] `key` keeps now: [`GUTTER`] while its content overflowed at its last layout.
pub fn gutter(key: &str) -> f32 {
    if FITS.with_borrow(|f| f.get(key).is_some_and(|fit| overflowing(*fit))) { GUTTER } else { 0.0 }
}

/// The bar: `ScrollView`'s overlay pill (shown over the box or while it scrolls, held, fading) in `scrollbar.css`'s sizes (an 8 pt strip, the pill 4 wide, 2 in
/// from the edge, the track 4 in from the ends), on the pixels of the window's scale. It is `opencode_ui::scroller::pill` (rundr's patch 0013), which the
/// vendored menus and viewers draw too.
pub fn pill(p: &Pal) -> ScrollBarStyle {
    opencode_ui::scroller::pill(p)
}

/// Notes height `slot` (0 the viewport's, 1 the content's) of container `key`; a layout that does not change whether it overflows is live only. It reads none
/// of the window's state, so it is a state-free layout handler (`El::on_layout_any`) and this crate knows nothing of the window's state type.
fn measure(key: Rc<str>, slot: usize) -> impl Fn([f32; 4], &mut Tx) + 'static {
    move |r, tx| {
        let flipped = FITS.with_borrow_mut(|f| {
            let fit = f.entry(key.clone()).or_insert([0.0; 2]);
            let was = overflowing(*fit);
            fit[slot] = r[3];
            was != overflowing(*fit)
        });
        if !flipped {
            tx.live_only();
        }
    }
}

/// The room a control brought into view by the keyboard keeps between its edge and the viewport's (`El::scroll_margin`): a focus ring is 2 pt and a control is whole, never flush with the edge
/// that cuts it.
const REVEAL_MARGIN: f32 = 8.0;

/// A vertical scroll container keyed `key`: `viewport` (sized and styled, its handlers set; its key, scroll and fade are set here) scrolling `content`, with the
/// gutter while it overflows, the pill and the cue. `content` is laid out in the viewport's full width less the gutter; its own padding and gap are its own.
pub fn area(p: &Pal, key: &str, cue: Cue, viewport: El, content: El) -> El {
    let key: Rc<str> = Rc::from(key);
    viewport
        .key(key.to_string())
        .scroll(ScrollSpec { stick_bottom: false })
        .scroll_fade(cue.fade())
        .scroll_margin(REVEAL_MARGIN)
        .on_layout_any(measure(key.clone(), 0))
        .child(row().w_full().child(col().key(format!("{key}-rows")).grow(1.0).min_w(0.0).on_layout_any(measure(key.clone(), 1)).child(content)).children((gutter(&key) > 0.0).then(|| el().key(format!("{key}-gutter")).w(GUTTER).a11y_hidden())))
        .scroll_bar_styled(pill(p))
}

/// The pill and the cue on a viewport that already scrolls (a `popover::List`, a menu's list): over its end edge, in the room its padding leaves.
pub fn overlay(p: &Pal, cue: Cue, viewport: El) -> El {
    viewport.scroll_fade(cue.fade()).scroll_bar_styled(pill(p))
}

/// The pill on both axes of a viewport that scrolls sideways too (a table, a diff's long lines).
pub fn bars_xy(p: &Pal, viewport: El) -> El {
    let bar = pill(p);
    viewport.scroll_bars_xy_styled(bar, bar.horizontal())
}

/// The pill alone, on a viewport that fades or lays itself out (a virtual list, a table scrolling both ways).
pub fn bar(p: &Pal, viewport: El) -> El {
    viewport.scroll_bar_styled(pill(p))
}
