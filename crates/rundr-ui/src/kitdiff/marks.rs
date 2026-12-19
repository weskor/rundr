//! What a line of the kit's diff carries that the kit has no place for, drawn over the row from `DiffView::decorate_row`: the seen bar, the wash of a line with a note, the bar of a selected line, the
//! cursor's bar, and where the gutter's plus sits. The kit's own `marked_line` is never used: it would replace the red or green of a changed line with one neutral fill, so a wash is laid over the row.

use opencode_code_view::LINE_H;
use opencode_ui::palette::Pal;
use rune::{Color, El, el};
use rune_kit::Kit;
use rune_kit::diff::{LineKind, Side};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex};

/// The part of a row a mark is drawn on: the whole row (a unified row, a row of a split file with one column), or one half of a split row. A split row's halves are two lines, each with its own marks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Row,
    Half(Side),
}

/// What a line carries, on the [`Part`] of its row it is drawn on.
#[derive(Clone, Copy, Debug)]
pub struct LineMarks {
    /// What the line is: a changed line keeps its red or green under every wash.
    pub kind: LineKind,
    /// The line has a note, a thread or a remark.
    pub noted: bool,
    /// The person has seen the line (a dimmer bar).
    pub seen: bool,
    /// The line is in the selection the kit holds: its wash and its 2 pt accent bar (the kit's own `selected` fill is clear, see `diff_look`).
    pub picked: bool,
    /// The line is in a run the host lights (the narration's): the accent bar and a wash over the row's own tint.
    pub lit: bool,
    /// The cursor is on the line.
    pub cursor: bool,
    /// Where a card hangs under the line the row is taller than the line, so a mark is the line's own height ([`drawn_h`]): `Some(h)`. `None`: the row is the line.
    pub under_card: Option<f32>,
    /// The code scrolls sideways under a gutter that holds to the viewport's left edge (the kit's unified layout with wrapping off): the bars of a mark hold to it too.
    pub held: bool,
}

/// The width of the bar of a changed line (the kit's `BAR`).
const BAR: f32 = 3.0;
/// The bar of the cursor and of a selected line.
const ACCENT_BAR: f32 = 2.0;
/// How much of the text ink is laid over a row: a line with a note, a line in the narration's run, a line in the selection (the vendored viewer's 4, 7 and 8 %).
pub(super) const LIFT_NOTED: f32 = 0.04;
const LIFT_LIT: f32 = 0.07;
const LIFT_PICKED: f32 = 0.08;
/// How far the plus's 24 pt box starts before the gutter's end: the gutter's last 11 pt and the 13 of the code's padding after it, so no character of code is covered.
pub const PLUS_BACK: f32 = 11.0;

/// The left edge of the plus's box from the row's, for a gutter `gutter` wide.
pub fn plus_at(gutter: f32) -> f32 {
    gutter - PLUS_BACK
}

/// How tall the kit draws a line of code: as many lines of the code font as `text` takes in a text column `col_w` wide, shaped as the runtime lays the same text out (`rune::text::measure`); one line when the
/// code does not wrap.
pub fn drawn_h(text: &str, wrap: bool, col_w: f32) -> f32 {
    if !wrap {
        return LINE_H;
    }
    rune::text::measure(text, &[], crate::tokens::ty::CODE_ROW, Some(col_w.max(0.0))).1.max(LINE_H)
}

/// The width of the text column of a line drawn in a row `row_w` wide whose gutter is `gutter`: the code's box pads 12 before the text and 24 after it (the kit's `CODE_PAD`).
pub fn code_col(row_w: f32, gutter: f32) -> f32 {
    row_w - gutter - 36.0
}

/// The left edge of the plus's box of `part` of a row `width` wide: a split row's new half starts at half of it (and the 1 pt divider).
pub fn plus_at_part(gutter: f32, width: f32, part: Part) -> f32 {
    match part {
        Part::Half(Side::New) => (width / 2.0).floor() + 1.0 + plus_at(gutter),
        _ => plus_at(gutter),
    }
}

/// A row's own red or green as a translucent colour, for a layer over a row that the kit drew flat: the hue of the changed line's bar at the share that lays the row's tint over the code's ground.
/// `None` for an unchanged line (its row is the ground).
fn tint_of(p: &Pal, kind: LineKind) -> Option<Color> {
    let (row, hue) = match kind {
        LineKind::Added => (p.diff.add_row, p.diff.add_bar),
        LineKind::Removed => (p.diff.del_row, p.diff.del_bar),
        LineKind::Context => return None,
    };
    // A layer's alpha is laid in the space the window blends in (sRGB by default), so the share is found there.
    let enc = |c: Color| if rune::theme::blends_srgb() { [rune::theme::srgb_encode(c.r), rune::theme::srgb_encode(c.g), rune::theme::srgb_encode(c.b)] } else { [c.r, c.g, c.b] };
    let (g, d, h) = (enc(p.code_bg), enc(row), enc(hue));
    let (mut num, mut den) = (0.0, 0.0);
    for i in 0..3 {
        num += (d[i] - g[i]) * (h[i] - g[i]);
        den += (h[i] - g[i]) * (h[i] - g[i]);
    }
    Some(hue.alpha(if den > 0.0 { (num / den).clamp(0.0, 1.0) } else { 0.0 }))
}

/// A layer over `part` of a row: laid by the row's edge, as high as the line (`under_card`: the line's own height where a card hangs under it, else the row's), taking no press.
fn layer(part: Part, under_card: Option<f32>, key: &str, e: El) -> El {
    let e = e.inert().a11y_hidden();
    let e = match under_card {
        Some(h) => e.h(h),
        None => e.h_full(),
    };
    match part {
        Part::Row => e.absolute(0.0, 0.0).w_full().key(key),
        Part::Half(Side::Old) => e.absolute(0.0, 0.0).w_frac(0.5).key(format!("{key}-old")),
        Part::Half(Side::New) => e.pin(None, Some(0.0), Some(0.0), None).w_frac(0.5).key(format!("{key}-new")),
    }
}

/// A bar `w` wide at `x` from the edge of `part`; where the code scrolls sideways under a gutter that holds to the viewport's left edge (`held`), the bar holds to it as well.
fn bar(part: Part, m: &LineMarks, key: &str, x: f32, w: f32, fill: Color) -> El {
    let bar = layer(part, m.under_card, key, el().child(el().absolute(x, 0.0).w(w).h_full().fill(fill).a11y_hidden()));
    if m.held && part == Part::Row { bar.w(x + w).sticky_left(0.0) } else { bar }
}

/// `e`, a mark that is laid at `x` from the row's left edge (the gutter's plus), held to the viewport's left edge as the gutter is, in a box `wide` wide from there to its own right edge.
pub fn hold(e: El, wide: f32) -> El {
    el().absolute(0.0, 0.0).w(wide).h(LINE_H).sticky_left(0.0).child(e)
}

/// A wash of the text ink at `lift` over `part`, over the row's own tint, which a changed line keeps: when the kit drew the row flat (a selected line), the tint is laid first.
fn wash(p: &Pal, part: Part, m: &LineMarks, key: &str, lift: f32, retint: bool) -> El {
    let tint = if retint { tint_of(p, m.kind) } else { None };
    let lifted = el().absolute(0.0, 0.0).w_full().h_full().fill(p.text.alpha(lift)).inert().a11y_hidden();
    match tint {
        Some(t) => layer(part, m.under_card, key, el().fill(t).child(lifted)),
        None => layer(part, m.under_card, key, el().fill(p.text.alpha(lift))),
    }
}

/// `row_el` with the marks of a line over `part` of it. The kit's own `marked_line` is never used, and its `selected` fill is clear: either would replace the red or green of a changed line with one neutral
/// fill, so what a line carries is laid over the row, which keeps its tint.
pub fn mark_line(p: &Pal, row_el: El, part: Part, m: &LineMarks) -> El {
    let mut out = row_el;
    // The wash of a line with a note, of a lit one and of a selected one: the row's own tint under it, lighter or darker. A selected row is flat from the kit, so its tint is laid again.
    if m.picked {
        out = out.child(wash(p, part, m, "picked-wash", LIFT_PICKED, true));
    } else if m.lit {
        out = out.child(wash(p, part, m, "lit", LIFT_LIT, false));
    } else if m.noted {
        out = out.child(wash(p, part, m, "noted", LIFT_NOTED, false));
    }
    // A seen line's bar is the changed line's colour at 40 %.
    if m.seen {
        out = out.child(bar(part, m, "seen", 0.0, BAR, p.code_bg.alpha(0.6)));
    }
    // The accent bar of a selected or lit line stands beside the diff's bar, not over it.
    if m.picked || m.lit {
        out = out.child(bar(part, m, "picked", BAR, ACCENT_BAR, p.accent));
    }
    if m.cursor {
        out = out.child(bar(part, m, "cursor", 0.0, ACCENT_BAR, p.accent));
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
