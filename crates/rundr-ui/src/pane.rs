//! A pane card's chrome: the 24 pt header and the seam between two cards (`docs/design-system.md`, "Pane chrome and seams"). The pieces that draw; what a press does, what the
//! program's icon is and which pane has the keyboard are the window's.
//!
//! - The header has the card's own fill and a 0.5 pt `border` rule under it (OpenCode's `pane.rs`: `rune::rule(0.5, p.border)`). Its title is `UI_MED` in `text` on the focused pane and `UI` in `faint` on the others, and
//!   fades out at the cut. Everything it reveals (zoom, split, menu, the dictation mic) fades in on `HOVER_FADE` while the pointer or the keyboard is in
//!   the header; the close button is the one control that is always there.
//! - The seam is `SEAM` of the deep ground between two cards. At rest nothing is drawn in it (OpenCode removed its resize pill, `77eb24f`): the strip is the hit area and the resize
//!   cursor, and while it is dragged a 1 pt `focus` line runs along it.

use crate::agent_mark::{AgentState, MarkSize, agent_mark};
use crate::tokens::{border::{self, Borders as _}, motion, radius, space, ty};
use opencode_ui::palette::Pal;
use rune::{Color, Cursor, El, col, el, row, text};
use rune_kit::Kit;

/// A pane header's height: the 24 pt step (`space::H_SMALL`).
pub const HEADER: f32 = space::H_SMALL;
// What the pointer reveals in a header (zoom, split, the menu: `main_area::header`) reserves nothing at rest. It lies over the end of the title, on the card's fill, and before whatever the header has after
// the title (a mark, the chip, the mic, the close), so it never covers a control and a press always reaches the one it is on.
/// The least width the title keeps in a header that also has a chip: under it the chip gives way (a title shorter than this is cut with its fade, as it is without a chip).
pub const TITLE_MIN: f32 = 64.0;

/// The width a chip may take in a header `width` wide whose end (the mic if there is one, and the close: the row keyed `actions-<pane>`) is `actions` wide, both as of the last layout (the first frame draws the chip whole; the view runs again when they change): what is left once the padding, the lead, the title's [`TITLE_MIN`], the end and the gaps between those and the chip are taken (negative: no room at all).
pub fn chip_room(width: f32, actions: f32) -> f32 {
    width - 2.0 * space::S4 - space::ICON - TITLE_MIN - actions - 3.0 * space::S3
}

/// Which header has its revealed group built: the one the pointer is over, and the one the keyboard is in. Rune gives a hidden `group_opacity(0)` member the presses of its group's rect (it ties hits to the
/// group's rect, not to what is drawn), so a press aimed at a header's title would land on a button nobody could see; the group is built only for a header that is lit, and a header at rest has none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lit {
    pointer: Option<String>,
    keys: Option<String>,
}

impl Lit {
    /// Whether the header of pane `id` builds its revealed group.
    pub fn shows(&self, id: &str) -> bool {
        self.pointer.as_deref() == Some(id) || self.keys.as_deref() == Some(id)
    }

    /// The pointer entered (`inside`) or left the header of pane `id`. A leave of a header the pointer is no longer in is not news (a pointer moved to another header first).
    pub fn pointer(&mut self, id: &str, inside: bool) {
        if inside {
            self.pointer = Some(id.to_owned());
        } else if self.pointer.as_deref() == Some(id) {
            self.pointer = None;
        }
    }

    /// The keyboard entered or left the header of pane `id` (the focus is on, or inside, it).
    pub fn keys(&mut self, id: &str, inside: bool) {
        if inside {
            self.keys = Some(id.to_owned());
        } else if self.keys.as_deref() == Some(id) {
            self.keys = None;
        }
    }
}

/// What a header has at its end: the dictation's `mic` if there is one, `revealed` (zoom, split, the menu: they fade in with the hover, over the title) if the header has them, and `always` (the close button; the
/// floating card's three), which is always there. `fill` is the card's own.
pub struct Actions {
    pub mic: Option<El>,
    pub revealed: Option<El>,
    pub always: El,
    pub fill: Color,
}

/// The header: `lead` (the program's mark, 16 pt), the title, `marks` (the strip of a message an automation holds for this agent, [`held`], if there is one, and the chip of the ports its terminal listens on), and `actions` at the end. `id` is the pane's.
pub fn header(k: &Kit, id: &str, lead: El, title: &str, focused: bool, marks: Vec<El>, actions: Actions) -> El {
    let Actions { mic, revealed, always, fill } = actions;
    let actions = row().key(format!("actions-{id}")).gap(0.0).center_y().children(mic).child(always);
    let c = &k.c;
    // An unfocused title is `faint` on dark and `muted` on light, where `faint` is under 4.5:1 on the card.
    let (font, ink) = if focused { (ty::UI_MED, c.text_base) } else if k.dark { (ty::UI, c.text_faint) } else { (ty::UI, c.text_muted) };
    motion::fade_group(row().key(format!("header-{id}")))
        .w_full()
        .h(HEADER)
        .px(space::S4)
        .gap(space::S3)
        .center_y()
        .rule_bottom(c.border_base)
        // Named by its title, whatever the title's element sits in (a pane's window may name it otherwise).
        .label(title.to_owned())
        .child(lead)
        .child(title_slot(id, text(title.to_owned()).key(format!("title-{id}")).font(font).color(ink).truncate_fade().grow(1.0).shrink().min_w(0.0), revealed, fill))
        .children(marks)
        .child(actions)
}

/// The width of the revealed group: three 24 pt buttons.
const REVEALED: f32 = 3.0 * space::HIT;
/// The title the group leaves beside it: a person aims a press at the header's title, and the group lies over the title's end, so a slot too narrow to keep this much of the title does not have the group.
const TITLE_BESIDE: f32 = 72.0;

/// The title's room, which takes what is left of the row: the title, and over its end the `revealed` buttons (right-aligned, on `fill`) where the room, as of the last layout, is as wide as they are and
/// [`TITLE_BESIDE`] more: in a narrower slot the group would lie over most of the title, and a press aimed at the header (to focus it, to drag it) would land on a button, so it is not built (the pane's menu
/// is the right-click, and every command has its key). Built, it takes no input until it is shown: rune gives a hover group's `group_opacity(0)` member no hit while it is hidden.
fn title_slot(id: &str, title: El, revealed: Option<El>, fill: Color) -> El {
    let key = format!("title-slot-{id}");
    let fits = rune::memo::layout_size(&key).is_none_or(|[w, _]| w >= REVEALED + TITLE_BESIDE);
    let revealed = revealed.filter(|_| fits).map(|r| motion::reveal(r.fill(fill).pin(None, Some(0.0), Some(0.0), Some(0.0))));
    row().key(key).center_y().grow(1.0).shrink().min_w(0.0).child(title).children(revealed)
}

/// The strip of a message an automation holds for the agent (Hold for me: nothing was sent): the needs-you mark and its words, always shown, then `actions` (Send, Edit, Discard: [`held_action`]).
pub fn held(k: &Kit, id: &str, words: &str, actions: Vec<El>) -> El {
    let c = &k.c;
    let dot = agent_mark(k, &format!("header-dot-{id}"), AgentState::NeedsYou, MarkSize::Dot).a11y_hidden();
    let words = text(words.to_owned()).key(format!("header-auto-{id}")).font(ty::UI).color(c.text_muted).single_line().truncate_fade().shrink().min_w(0.0);
    row().key(format!("header-mark-{id}")).gap(space::S3).center_y().shrink().min_w(0.0).child(dot).child(words).children(actions)
}

/// The strip of the person's own queue for the agent ("queued for Claude Code, waiting for it to finish"): the count of what is queued in a small badge (a ring is Idle's, in the sidebar), the words, and
/// `actions` ([`queue_show`]). Nothing here needs a decision. `count`: none while a queued message is being sent or edited.
pub fn queued(k: &Kit, id: &str, count: Option<usize>, words: &str, actions: Vec<El>) -> El {
    let c = &k.c;
    let badge = count.map(|n| row().key(format!("header-queue-count-{id}")).h(space::ICON).min_w(space::ICON).px(space::S2).center().radius(radius::MARK).edge(crate::tokens::colors(k.dark).border).a11y_hidden().child(text(n.to_string()).font(ty::COUNT).color(c.text_muted).single_line()));
    let words = text(words.to_owned()).key(format!("header-queue-{id}")).font(ty::UI).color(c.text_muted).single_line().truncate_fade().shrink().min_w(0.0);
    row().key(format!("header-queue-mark-{id}")).gap(space::S3).center_y().shrink().min_w(0.0).children(badge).child(words).children(actions)
}

/// The queue strip's "Show" ([`strip_button`]); the caller gives it its press.
pub fn queue_show(k: &Kit, id: &str) -> El {
    strip_button(k, format!("held-show-queue-{id}"), "Show")
}

/// The brief mark of a send that reached this agent while its pane was in view ("Sent from the Changes view"): the done check and its words, which go by themselves.
pub fn sent(k: &Kit, id: &str, words: &str) -> El {
    let c = &k.c;
    let dot = agent_mark(k, &format!("header-sent-dot-{id}"), AgentState::Done, MarkSize::Dot).a11y_hidden();
    let words = text(words.to_owned()).key(format!("header-sent-{id}")).font(ty::UI).color(c.text_muted).single_line().truncate_fade().shrink().min_w(0.0);
    row().key(format!("header-sent-mark-{id}")).gap(space::S3).center_y().shrink().min_w(0.0).child(dot).child(words)
}

/// One of a strip's actions (Send, Edit, Discard, Cancel), keyed `held-<what>-<id>`: [`strip_button`]; the caller gives it its press.
pub fn held_action(k: &Kit, id: &str, label: &'static str) -> El {
    strip_button(k, format!("held-{}-{id}", label.to_lowercase()), label)
}

/// The one button form of every header strip: a ghost with its `border` edge at rest and a `hover` wash, 20 pt high in the 24 pt header (24 to hit: `widgets::hit_box`).
fn strip_button(k: &Kit, key: String, label: &'static str) -> El {
    let c = &k.c;
    let words = text(label.to_owned()).font(ty::UI_MED).color(c.text_base).single_line();
    let drawn = row().px(space::S4).h(space::ICON + space::S2).center().radius(radius::CONTROL).edge(crate::tokens::colors(k.dark).border).child(words);
    crate::widgets::hit_box(drawn, None, space::ICON + space::S2, c.hover, c.pressed, radius::CONTROL).key(key).role("button").focusable(true).preserve_focus_on_press(false).label(label)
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
/// resize cursor over it and, while it is dragged, a line along it; the drag is the caller's.
pub fn seam(p: &Pal, key: String, horizontal: bool, dragging: bool, resizable: bool) -> El {
    let hit = if horizontal { row().w(space::SEAM).h_full() } else { col().w_full().h(space::SEAM) }.key(key).center();
    if !resizable {
        return hit;
    }
    // While it is dragged the seam takes OpenCode's split-pane colour (`border_focus`, `split_pane.rs`), as a 1 pt rule down (or along) its middle.
    let ink = if dragging { opencode_ui::focus::color(p) } else { Color::TRANSPARENT };
    let line = if horizontal { border::line_v(ink) } else { border::line_h(ink) };
    hit.cursor(if horizontal { Cursor::ResizeColumn } else { Cursor::ResizeRow }).child(line)
}

/// OpenCode's `ResizeHandle` over the inner edge of a sidebar column (the review tree, the Files tree: `ui.panelSidebar`): `SEAM` wide, centred on the column's 1 pt edge at `edge` (the
/// column's width), pinned over the content beside it, with the resize cursor and nothing drawn. The drag is the caller's.
pub fn edge_handle(key: &str, edge: f32) -> El {
    el().key(key.to_owned()).pin(Some(edge - space::SEAM / 2.0), Some(0.0), None, Some(0.0)).w(space::SEAM).cursor(Cursor::ResizeColumn)
}
