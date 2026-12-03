//! A pane card's chrome: the 24 pt header and the seam between two cards (`docs/design-system.md`, "Pane chrome and seams"). The pieces that draw; what a press does, what the
//! program's icon is and which pane has the keyboard are the window's.
//!
//! - The header has the card's own fill and a 0.5 pt `border_muted` rule under it. Its title is `UI_MED` in `text` on the focused pane and `UI` in `faint` on the others, and
//!   fades out at the cut. Everything it reveals (zoom, split, menu, the words of an automation's mark, the dictation mic) fades in on `HOVER_FADE` while the pointer or the keyboard is in
//!   the header; the close button is the one control that is always there.
//! - The seam is `SEAM` of the deep ground between two cards. At rest nothing is drawn in it; after resting on it 0.2 s, OpenCode's resize pill (4 by 40, r2, `icon_muted`) fades in
//!   (`PILL_IN`, out on `PILL_OUT`), and while it is dragged the pill is `icon` and a 2 pt `focus` line runs along it.

use crate::tokens::{border::Borders as _, elevation::Elevated as _, motion, radius, space, ty};
use opencode_ui::palette::Pal;
use rune::{Color, Cursor, El, col, el, row, text};
use rune_kit::Kit;

/// A pane header's height: the 24 pt step (`space::H_SMALL`).
pub const HEADER: f32 = space::H_SMALL;
/// The size of the 7 by 7 status dot of a mark (OpenCode's `sections/row.rs`).
const DOT: f32 = 7.0;

/// The header: `lead` (the program's mark, 16 pt), the title, the automation mark if `waiting` has words, and `actions` at the end. `id` is the pane's.
pub fn header(k: &Kit, id: &str, lead: El, title: &str, focused: bool, waiting: Option<&str>, actions: El) -> El {
    let c = &k.c;
    let (font, ink) = if focused { (ty::UI_MED, c.text_base) } else { (ty::UI, c.text_faint) };
    // A message an automation typed waits on the terminal's input line until it is submitted or cleared (`autopage::mark`): a warning dot always, its words on hover.
    let mark = waiting.map(|words| {
        let dot = el().key(format!("header-dot-{id}")).size(DOT, DOT).radius(radius::round(DOT)).fill(c.warning.fg).a11y_hidden();
        let words = motion::reveal(text(words.to_owned()).key(format!("header-auto-{id}")).font(ty::UI).color(c.text_muted).single_line());
        row().key(format!("header-mark-{id}")).gap(space::S3).center_y().child(dot).child(words)
    });
    motion::fade_group(row().key(format!("header-{id}")))
        .w_full()
        .h(HEADER)
        .px(space::S4)
        .gap(space::S3)
        .center_y()
        .rule_bottom(c.border_muted)
        .child(lead)
        .child(text(title.to_owned()).key(format!("title-{id}")).font(font).color(ink).truncate_fade().grow(1.0).shrink().min_w(0.0))
        .children(mark)
        .child(actions)
}

/// The header's lead: `program` (16 pt, the program's icon or an empty slot), which gives its place to the grip while the pointer is in the header or the pane is dragged, if the pane `movable`.
pub fn lead(k: &Kit, id: &str, program: El, movable: bool, dragging: bool) -> El {
    if !movable {
        return program;
    }
    let program = if dragging { program.opacity(0.0) } else { motion::conceal(program) };
    el().key(format!("lead-{id}")).size(space::ICON, space::ICON).child(program).child(grip(k, id, dragging))
}

/// The grip: two rows of three dots in the icon's slot, shown while the pointer is over the header (a fade on `HOVER_FADE`) and while the pane is dragged. It takes no input: the header drags.
fn grip(k: &Kit, pane: &str, dragging: bool) -> El {
    let c = &k.c;
    let dot = || el().size(space::S1, space::S1).radius(radius::round(space::S1)).fill(if dragging { c.text_base } else { c.text_muted });
    let line = || row().gap(space::S1).child(dot()).child(dot()).child(dot());
    let dots = col().key(format!("grip-{pane}")).gap(space::S1).child(line()).child(line());
    let dots = if dragging { dots } else { dots.group_opacity(0.0, 1.0) };
    row().absolute(0.0, 0.0).w_full().h_full().center().inert().a11y_hidden().child(dots)
}

/// The seam between two sibling cards: the hit area of the resize, `SEAM` wide (`horizontal`: the cards are side by side) or tall, keyed `key`. When `resizable` the pointer is a
/// resize cursor over it and the pill shows; the drag is the caller's.
pub fn seam(p: &Pal, key: String, horizontal: bool, dragging: bool, resizable: bool) -> El {
    let hit = if horizontal { row().w(space::SEAM).h_full() } else { col().w_full().h(space::SEAM) }.key(key).center();
    if !resizable {
        return hit;
    }
    let line = el().fill(if dragging { opencode_ui::focus::color(p) } else { Color::TRANSPARENT }).a11y_hidden();
    let line = if horizontal { line.w(space::S1).h_full() } else { line.h(space::S1).w_full() };
    hit.cursor(if horizontal { Cursor::ResizeColumn } else { Cursor::ResizeRow }).hover_group_pointer().hover_motion(motion::PILL_IN, motion::PILL_OUT).child(line).child(pill(p, horizontal, dragging))
}

/// OpenCode's `resize_pill`: 4 by 40 across the seam's length, `icon_muted` after the pointer has rested on the seam, `icon` while it drags.
fn pill(p: &Pal, horizontal: bool, dragging: bool) -> El {
    let (w, h) = if horizontal { (4.0, 40.0) } else { (40.0, 4.0) };
    let bar = el().key("seam-pill").size(w, h).radius(radius::MARK).fill(if dragging { p.icon } else { p.icon_muted }).raised(p).group_opacity(if dragging { 1.0 } else { 0.0 }, 1.0);
    row().absolute(0.0, 0.0).w_full().h_full().center().inert().a11y_hidden().child(bar)
}
