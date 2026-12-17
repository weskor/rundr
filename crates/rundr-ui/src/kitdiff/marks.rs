//! What a line of the kit's diff carries that the kit has no place for, drawn over the row from `DiffView::decorate_row`: the seen bar, the wash of a line with a note, the bar of a selected line, the
//! cursor's bar, and where the gutter's plus sits. The kit's own `marked_line` is never used: it would replace the red or green of a changed line with one neutral fill, so a wash is laid over the row.

use opencode_code_view::LINE_H;
use opencode_ui::palette::Pal;
use rune::{El, el};
use rune_kit::Kit;
use rune_kit::diff::Side;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex};

/// What a row's line carries.
#[derive(Clone, Copy, Debug, Default)]
pub struct LineMarks {
    /// The line has a note, a thread or a remark.
    pub noted: bool,
    /// The person has seen the line (a dimmer bar).
    pub seen: bool,
    /// The line is in the selection the kit shows: its 2 pt accent bar (the kit lights the row itself).
    pub picked: bool,
    /// The line is in a run the host lights (the narration's): the accent bar and a wash over the row's own tint, which stays red or green under it.
    pub lit: bool,
    /// The cursor is on the line, and the half of a split row it is on (none: the whole row).
    pub cursor: Option<CursorAt>,
    /// A card hangs under the line: the row is taller than the line, so a mark is the line's own height.
    pub carded: bool,
}

/// Where on a row the cursor is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorAt {
    Row,
    Half(Side),
}

/// The width of the bar of a changed line (the kit's `BAR`).
const BAR: f32 = 3.0;
/// The bar of the cursor and of a selected line.
const ACCENT_BAR: f32 = 2.0;
/// How far the plus's 24 pt box starts before the gutter's end: the gutter's last 11 pt and the 13 of the code's padding after it, so no character of code is covered.
pub const PLUS_BACK: f32 = 11.0;

/// The left edge of the plus's box from the row's, for a gutter `gutter` wide.
pub fn plus_at(gutter: f32) -> f32 {
    gutter - PLUS_BACK
}

/// `row_el` with the marks of a line over it.
pub fn mark_line(p: &Pal, row_el: El, m: &LineMarks) -> El {
    let sized = |e: El| if m.carded { e.h(LINE_H) } else { e.h_full() };
    let mut out = row_el;
    // The wash of a line with a note: its own tint stays under it, lighter (patch 0021 of the vendored viewer).
    if m.noted {
        out = out.child(sized(el().key("noted").absolute(0.0, 0.0).w_full().fill(p.text.alpha(0.05)).inert().a11y_hidden()));
    }
    // A seen line's bar is the changed line's colour at 40 %.
    if m.seen {
        out = out.child(sized(el().key("seen").absolute(0.0, 0.0).w(BAR).fill(p.code_bg.alpha(0.6)).a11y_hidden()));
    }
    if m.lit {
        out = out.child(sized(el().key("lit").absolute(0.0, 0.0).w_full().fill(p.text.alpha(0.07)).inert().a11y_hidden()));
    }
    if m.picked || m.lit {
        out = out.child(sized(el().key("picked").absolute(0.0, 0.0).w(ACCENT_BAR).fill(p.accent).inert().a11y_hidden()));
    }
    if let Some(at) = m.cursor {
        let mark = el().key("cursor").inert().a11y_hidden().fill(p.hover).child(el().key("cursor-bar").absolute(0.0, 0.0).w(ACCENT_BAR).h_full().fill(p.accent));
        let mark = match at {
            CursorAt::Half(Side::New) => mark.pin(None, Some(0.0), Some(0.0), None).w_frac(0.5),
            CursorAt::Half(Side::Old) => mark.absolute(0.0, 0.0).w_frac(0.5),
            CursorAt::Row => mark.absolute(0.0, 0.0).w_full(),
        };
        out = out.child(sized(mark));
    }
    out
}

/// The kit with no focus colour: the kit draws a 1 pt outline round its cursor line in it, and rundr's cursor is a 2 pt accent bar ([`mark_line`]). One copy per kit, kept.
pub fn without_outline(k: &Kit) -> Arc<Kit> {
    static KITS: Mutex<Vec<(u64, Arc<Kit>)>> = Mutex::new(Vec::new());
    let mut h = DefaultHasher::new();
    format!("{:?}", k.c).hash(&mut h);
    k.dark.hash(&mut h);
    let id = h.finish();
    let mut kits = KITS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, k)) = kits.iter().find(|(a, _)| *a == id) {
        return k.clone();
    }
    let mut quiet = k.clone();
    quiet.c.border_focus = rune::Color::TRANSPARENT;
    let quiet = Arc::new(quiet);
    kits.push((id, quiet.clone()));
    quiet
}
