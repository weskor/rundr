//! A pane card's chrome: the 24 pt header and the seam between two cards (`docs/design-system.md`, "Pane chrome and seams"). The pieces that draw; what a press does, what the
//! program's icon is and which pane has the keyboard are the window's.
//!
//! - The header has the card's own fill and a 0.5 pt `border` rule under it (OpenCode's `pane.rs`: `rune::rule(0.5, p.border)`). Its title is `UI_MED` in `text` on the focused pane and `UI` in `faint` on the others, and
//!   fades out at the cut. Everything it reveals (zoom, split, menu, the dictation mic) fades in on `HOVER_FADE` while the pointer or the keyboard is in
//!   the header; the close button is the one control that is always there.
//! - The seam is `SEAM` of the deep ground between two cards. At rest nothing is drawn in it; after resting on it 0.2 s, OpenCode's resize pill (4 by 40, r2, `icon_muted`) fades in
//!   (`PILL_IN`, out on `PILL_OUT`), and while it is dragged the pill is `icon` and a 1 pt `focus` line runs along it.

use crate::tokens::{border::{self, Borders as _}, motion, radius, space, ty};
use opencode_ui::palette::Pal;
use rune::{Color, Cursor, El, col, el, row, text};
use rune_kit::Kit;

/// A pane header's height: the 24 pt step (`space::H_SMALL`).
pub const HEADER: f32 = space::H_SMALL;
/// The least width the title keeps in a header that also has a chip: under it the chip gives way (a title shorter than this is cut with its fade, as it is without a chip).
pub const TITLE_MIN: f32 = 64.0;

/// The width a chip may take in a header `width` wide whose actions (the row keyed `actions-<pane>`) are `actions` wide, both as of the last layout (the first frame draws the chip whole; the view runs again when they change): what is left once the padding, the lead, the title's [`TITLE_MIN`], the actions and the gaps between those and the chip are taken (negative: no room at all).
pub fn chip_room(width: f32, actions: f32) -> f32 {
    width - 2.0 * space::S4 - space::ICON - TITLE_MIN - actions - 3.0 * space::S3
}

/// The size of the 7 by 7 status dot of a mark (OpenCode's `sections/row.rs`).
const DOT: f32 = 7.0;

/// The header: `lead` (the program's mark, 16 pt), the title, `marks` (the strip of a message an automation holds for this agent, [`held`], if there is one, and the chip of the ports its terminal listens on), and `actions` at the end. `id` is the pane's.
pub fn header(k: &Kit, id: &str, lead: El, title: &str, focused: bool, marks: Vec<El>, actions: El) -> El {
    let c = &k.c;
    let (font, ink) = if focused { (ty::UI_MED, c.text_base) } else { (ty::UI, c.text_faint) };
    motion::fade_group(row().key(format!("header-{id}")))
        .w_full()
        .h(HEADER)
        .px(space::S4)
        .gap(space::S3)
        .center_y()
        .rule_bottom(c.border_base)
        .child(lead)
        .child(text(title.to_owned()).key(format!("title-{id}")).font(font).color(ink).truncate_fade().grow(1.0).shrink().min_w(0.0))
        .children(marks)
        .child(actions)
}

/// The strip of a message an automation holds for the agent (Hold for me: nothing was sent): a warning dot and its words, always shown, then `actions` (Send, Edit, Discard: [`held_action`]).
pub fn held(k: &Kit, id: &str, words: &str, actions: Vec<El>) -> El {
    let c = &k.c;
    let dot = el().key(format!("header-dot-{id}")).size(DOT, DOT).radius(radius::round(DOT)).fill(c.warning.fg).a11y_hidden();
    let words = text(words.to_owned()).key(format!("header-auto-{id}")).font(ty::UI).color(c.text_muted).single_line().truncate_fade().shrink().min_w(0.0);
    row().key(format!("header-mark-{id}")).gap(space::S3).center_y().shrink().min_w(0.0).child(dot).child(words).children(actions)
}

/// The strip of the person's own queue for the agent ("2 queued for Claude Code", and why it waits): a quiet hollow dot, the words, and `actions` ([`held_action`]: Show). Nothing here needs a decision.
pub fn queued(k: &Kit, id: &str, words: &str, actions: Vec<El>) -> El {
    let c = &k.c;
    let dot = el().key(format!("header-queue-dot-{id}")).size(DOT, DOT).radius(radius::round(DOT)).ring(c.text_faint).a11y_hidden();
    let words = text(words.to_owned()).key(format!("header-queue-{id}")).font(ty::UI).color(c.text_muted).single_line().truncate_fade().shrink().min_w(0.0);
    row().key(format!("header-queue-mark-{id}")).gap(space::S3).center_y().shrink().min_w(0.0).child(dot).child(words).children(actions)
}

/// The brief mark of a send that reached this agent while its pane was in view ("Sent from the Changes view"): a success dot and its words, which go by themselves.
pub fn sent(k: &Kit, id: &str, words: &str) -> El {
    let c = &k.c;
    let dot = el().key(format!("header-sent-dot-{id}")).size(DOT, DOT).radius(radius::round(DOT)).fill(c.success.fg).a11y_hidden();
    let words = text(words.to_owned()).key(format!("header-sent-{id}")).font(ty::UI).color(c.text_muted).single_line().truncate_fade().shrink().min_w(0.0);
    row().key(format!("header-sent-mark-{id}")).gap(space::S3).center_y().shrink().min_w(0.0).child(dot).child(words)
}

/// One of the strip's actions, a small text button keyed `held-<what>-<id>`; the caller gives it its press.
pub fn held_action(k: &Kit, id: &str, label: &'static str) -> El {
    let c = &k.c;
    row().key(format!("held-{}-{id}", label.to_lowercase())).role("button").focusable(true).preserve_focus_on_press(false).label(label).px(space::S3).h(space::ICON).radius(radius::CONTROL).center().hover(c.hover).child(text(label.to_owned()).font(ty::UI_MED).color(c.text_base).single_line())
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
    // While it is dragged the seam takes OpenCode's split-pane colour (`border_focus`, `split_pane.rs`), as a 1 pt rule down (or along) its middle.
    let ink = if dragging { opencode_ui::focus::color(p) } else { Color::TRANSPARENT };
    let line = if horizontal { border::line_v(ink) } else { border::line_h(ink) };
    pilled(hit.cursor(if horizontal { Cursor::ResizeColumn } else { Cursor::ResizeRow }).child(line), p, horizontal, dragging)
}

/// OpenCode's `ResizeHandle` over the inner edge of a sidebar column (the review tree, the Files tree: `ui.panelSidebar`): `SEAM` wide, centred on the column's 1 pt edge at `edge` (the
/// column's width), pinned over the content beside it, a resize cursor and the pill after the pointer has rested on it. The drag is the caller's.
pub fn edge_handle(p: &Pal, key: &str, edge: f32, dragging: bool) -> El {
    pilled(el().key(key.to_owned()).pin(Some(edge - space::SEAM / 2.0), Some(0.0), None, Some(0.0)).w(space::SEAM).cursor(Cursor::ResizeColumn), p, true, dragging)
}

/// `hit` with the pill that shows after the pointer has rested on it (`PILL_IN`, out on `PILL_OUT`).
fn pilled(hit: El, p: &Pal, horizontal: bool, dragging: bool) -> El {
    hit.hover_group_pointer().hover_motion(crate::motion::curve(motion::PILL_IN), crate::motion::curve(motion::PILL_OUT)).child(pill(p, horizontal, dragging))
}

/// OpenCode's `resize_pill`: 4 by 40 across the seam's length, `icon_muted` after the pointer has rested on the seam, `icon` while it drags. A plain fill: OpenCode draws no shadow on it.
fn pill(p: &Pal, horizontal: bool, dragging: bool) -> El {
    let (w, h) = if horizontal { (4.0, 40.0) } else { (40.0, 4.0) };
    let bar = el().key("seam-pill").size(w, h).radius(radius::MARK).fill(if dragging { p.icon } else { p.icon_muted }).group_opacity(if dragging { 1.0 } else { 0.0 }, 1.0);
    row().absolute(0.0, 0.0).w_full().h_full().center().inert().a11y_hidden().child(bar)
}
