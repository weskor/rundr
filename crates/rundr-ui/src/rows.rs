//! The one row of every list in the sidebar (`SPEC.md` 2.4; OpenCode's `sidebar/sections/row.rs`): 28 pt, `radius::CONTROL`, a 16 pt lead, the name in one text run that fades
//! at the cut (never an ellipsis), and one trailing mark in a 20 pt slot: a 7x7 dot, the ring spinner, or one count. What else a row knows is revealed on hover and focus in
//! that slot's place ([`Row::action`]) or lives in its tooltip and its menu.
//!
//! The selected row wears one `pressed` wash. When the row belongs to a list that glides ([`Row::glide`]) the wash is the one element of that list, `matched` between the rows
//! on [`motion::GLIDE`]: it slides from the row that had it to the row that has it. A list that changes (a row comes, goes or moves) gives the wash a new id, so it lands at
//! once with its row instead of gliding past the others.
//!
//! The section heads ([`Head`]) are the same row's neighbours: 28 pt, 16 in from the edge, `SECTION` type, one action revealed on hover.

use crate::theme;
use crate::tokens::{self, Colors, border::Borders as _, motion, radius, space, ty};
use opencode_ui::focus::FocusExt as _;
use rune::{Color, El, Span, el, icon, rich, row, text};
use rune_kit::Kit;
use rune_theme_opencode::icons as ic;

/// What a row says at its end, in one 20 pt slot.
#[derive(Clone, Default)]
pub enum Mark {
    #[default]
    None,
    /// A 7x7 dot in a status colour.
    Dot(Color),
    /// A 7x7 ring (idle).
    Ring(Color),
    /// The ring spinner: working.
    Busy,
    /// One short count or age (`↑3`, `12m`), in the faint ink, tabular.
    Count(String),
    /// A 14 pt glyph in an ink: what has no dot of its own (an automation's message waiting on an agent's input line).
    Glyph(&'static rune::Icon, Color),
}

/// A row of a list. `key` is the row's own key, and `name` what it is called.
pub struct Row {
    key: String,
    name: String,
    detail: Option<String>,
    lead: Option<El>,
    depth: u8,
    selected: bool,
    quiet: bool,
    small: bool,
    mark: Mark,
    mark_key: Option<String>,
    action: Option<El>,
    chevron: Option<(El, bool)>,
    glide: Option<(String, u64)>,
}

impl Row {
    pub fn new(key: impl Into<String>, name: impl Into<String>) -> Row {
        Row { key: key.into(), name: name.into(), detail: None, lead: None, depth: 0, selected: false, quiet: false, small: false, mark: Mark::None, mark_key: None, action: None, chevron: None, glide: None }
    }

    /// The faint words after the name, in the same run: what a program is called, what an agent is doing.
    pub fn detail(mut self, words: impl Into<String>) -> Row {
        self.detail = Some(words.into());
        self
    }

    /// The 16 pt lead (an avatar, a program's icon, a branch).
    pub fn lead(mut self, lead: El) -> Row {
        self.lead = Some(lead);
        self
    }

    /// How many `INDENT`s in the row's lead starts: a worktree under its checkout.
    pub fn depth(mut self, depth: u8) -> Row {
        self.depth = depth;
        self
    }

    /// The shown row: its name in `text` at weight 530, and the wash.
    pub fn selected(mut self, on: bool) -> Row {
        self.selected = on;
        self
    }

    /// The name in `muted` (a space that is not the shown one, an idle agent) instead of `text`.
    pub fn quiet(mut self, on: bool) -> Row {
        self.quiet = on;
        self
    }

    /// A 24 pt row (an activity line in a card) instead of 28.
    pub fn small(mut self) -> Row {
        self.small = true;
        self
    }

    pub fn mark(mut self, mark: Mark) -> Row {
        self.mark = mark;
        self
    }

    /// The key of the mark's own element (a time a test or a reader looks for).
    pub fn mark_key(mut self, key: impl Into<String>) -> Row {
        self.mark_key = Some(key.into());
        self
    }

    /// What replaces the mark while the pointer or the keyboard is on the row, fading in on [`motion::HOVER_FADE`]: a small pressable of its own (20 pt).
    pub fn action(mut self, e: El) -> Row {
        self.action = Some(e);
        self
    }

    /// A disclosure control before the mark: hidden until the row is hovered or focused, unless `open` (an open row says so).
    pub fn chevron(mut self, e: El, open: bool) -> Row {
        self.chevron = Some((e, open));
        self
    }

    /// The row's list glides its wash: `list` names the list, `epoch` says which set of rows it is (a hash of their keys: a changed set lands the wash at once).
    pub fn glide(mut self, list: &str, epoch: u64) -> Row {
        self.glide = Some((list.to_owned(), epoch));
        self
    }

    pub fn build(self, k: &Kit) -> El {
        let p = theme::pal(k.dark);
        let c = tokens::colors(k.dark);
        let h = if self.small { space::H_SMALL } else { space::H_CONTROL };
        let font = if self.selected { ty::UI_MED } else { ty::UI };
        let ink = if self.quiet && !self.selected { c.muted } else { c.text };
        let name = fade(&self.name, self.detail.as_deref(), font, ink, c.faint);
        let mut r = row()
            .key(self.key)
            .w_full()
            .h(h)
            .pl(space::S4 + f32::from(self.depth) * space::INDENT)
            .pr(space::S2)
            .gap(space::S4)
            .center_y()
            .radius(radius::CONTROL)
            .role("button")
            .focusable(true)
            .focus_inset(p)
            .focus_selected(self.selected);
        r = if self.selected { r } else { r.hover(c.hover) };
        if self.selected {
            r = r.child(wash(&c, self.glide));
        }
        if let Some(lead) = self.lead {
            r = r.child(el().key("lead").size(space::ICON, space::ICON).center().a11y_hidden().child(lead));
        }
        r = r.child(name);
        let grouped = self.action.is_some() || self.chevron.as_ref().is_some_and(|(_, open)| !open);
        if let Some((chevron, open)) = self.chevron {
            r = r.child(if open { chevron } else { motion::reveal(chevron) });
        }
        r = r.child(slot(k, self.mark, self.mark_key, self.action));
        if grouped { r.hover_group_focus() } else { r }
    }
}

/// A rail's cell (the collapsed sidebar): 28x28, the lead centred, a 7x7 dot at its top end, the same wash as a row's (on the list's glide when it has one).
pub fn cell(k: &Kit, key: impl Into<String>, lead: El, dot: Option<Color>, selected: bool, glide: Option<(&str, u64)>) -> El {
    let c = tokens::colors(k.dark);
    let mut r = el().key(key.into()).size(space::H_CONTROL, space::H_CONTROL).center().radius(radius::CONTROL).role("button").focusable(true).focus_inset(theme::pal(k.dark)).focus_selected(selected);
    r = if selected { r.child(wash(&c, glide.map(|(list, epoch)| (list.to_owned(), epoch)))) } else { r.hover(c.hover) };
    r = r.child(el().key("lead").size(space::ICON, space::ICON).center().a11y_hidden().child(lead));
    match dot {
        Some(color) => r.child(el().key("dot").pin(None, Some(space::S2), Some(space::S2), None).size(7.0, 7.0).radius(radius::round(7.0)).fill(color).a11y_hidden()),
        None => r,
    }
}

/// Which set of rows a list is showing, from what names them (their keys, what is folded): a list whose set changed gives its wash a new id ([`Row::glide`]).
pub fn epoch<'a>(parts: impl IntoIterator<Item = &'a str>) -> u64 {
    use std::hash::{Hash as _, Hasher as _};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for p in parts {
        p.hash(&mut h);
    }
    h.finish()
}

/// The name as one text run that fades out at the row's end: `name` in `ink`, then `detail` after a space in the faint ink at the regular weight.
fn fade(name: &str, detail: Option<&str>, font: rune::TextStyle, ink: Color, faint: Color) -> El {
    let run = match detail.filter(|d| !d.is_empty()) {
        Some(d) => {
            let whole = format!("{name} {d}");
            rich(whole, vec![Span::new(name.len() + 1, name.len() + 1 + d.len()).color(faint).weight(ty::UI.weight)])
        }
        None => text(name.to_owned()),
    };
    run.key("name").font(font).color(ink).truncate_fade().grow(1.0).min_w(0.0)
}

/// The selected row's wash, under the row's content.
fn wash(c: &Colors, glide: Option<(String, u64)>) -> El {
    let w = el().key("wash").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radius(radius::CONTROL).fill(c.pressed).a11y_hidden();
    match glide {
        Some((list, epoch)) => w.matched(format!("{list}-wash:{epoch}")).motion(motion::GLIDE),
        None => w,
    }
}

/// A mark as an element: the dot, the ring, the spinner or the count; nothing for [`Mark::None`].
pub fn mark_el(k: &Kit, mark: Mark) -> Option<El> {
    let c = tokens::colors(k.dark);
    match mark {
        Mark::None => None,
        Mark::Dot(color) => Some(el().key("dot").size(7.0, 7.0).radius(radius::round(7.0)).fill(color)),
        Mark::Ring(color) => Some(el().key("ring").size(7.0, 7.0).radius(radius::round(7.0)).ring(color)),
        Mark::Busy => Some(crate::widgets::spinner(k, 14.0)),
        Mark::Count(words) => Some(text(words).key("count").font(ty::COUNT).color(c.faint).single_line()),
        Mark::Glyph(glyph, ink) => Some(icon(glyph, space::ICON_ROW).key("glyph").color(ink)),
    }
}

/// The trailing slot: 20 pt (wider for a count), the mark at rest and, where there is one, the action in its place on hover.
fn slot(k: &Kit, mark: Mark, mark_key: Option<String>, action: Option<El>) -> El {
    let shown = mark_el(k, mark).map(|e| match mark_key {
        Some(key) => e.key(key),
        None => e,
    });
    let mut slot = row().key("mark").min_w(space::H_SLOT).h(space::H_SLOT).center().a11y_hidden();
    if let Some(mark) = shown {
        slot = slot.child(if action.is_some() { motion::conceal(mark) } else { mark });
    }
    if let Some(action) = action {
        slot = slot.child(el().key("action").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).center().child(motion::reveal(action)));
    }
    slot
}

/// A section's head (`Spaces`, `Agents`, a machine, a status group): 28 pt, 16 in, the label in `SECTION`, a count, a disclosure chevron or a status dot, and one action
/// revealed on hover.
pub struct Head {
    key: String,
    label: String,
    count: Option<usize>,
    folded: Option<bool>,
    faint: bool,
    dot: Option<Color>,
    action: Option<El>,
    pressable: bool,
    inset: f32,
}

impl Head {
    pub fn new(key: impl Into<String>, label: impl Into<String>) -> Head {
        Head { key: key.into(), label: label.into(), count: None, folded: None, faint: false, dot: None, action: None, pressable: false, inset: space::S6 }
    }

    pub fn count(mut self, n: usize) -> Head {
        self.count = Some(n);
        self
    }

    /// A disclosure chevron after the label: turned while `folded`.
    pub fn folded(mut self, folded: bool) -> Head {
        self.folded = Some(folded);
        self
    }

    /// A machine's head: its label in the faint ink.
    pub fn faint(mut self) -> Head {
        self.faint = true;
        self
    }

    /// A 7x7 dot at the end (a machine that is asleep or not connected): its words are the head's tooltip.
    pub fn dot(mut self, color: Color) -> Head {
        self.dot = Some(color);
        self
    }

    /// The one action, 20 pt, shown on hover and focus.
    pub fn action(mut self, e: El) -> Head {
        self.action = Some(e);
        self
    }

    /// How far in the label starts: the section heads outside a list are `S6` in; the heads inside a list (already `INSET` in) take `S4`.
    pub fn inset(mut self, points: f32) -> Head {
        self.inset = points;
        self
    }

    /// The head folds or opens what is under it when pressed: a wash under the pointer and a focus ring.
    pub fn pressable(mut self) -> Head {
        self.pressable = true;
        self
    }

    pub fn build(self, k: &Kit) -> El {
        let c = tokens::colors(k.dark);
        let ink = if self.faint { c.faint } else { c.muted };
        let mut r = row().key(self.key).w_full().h(space::H_CONTROL).pl(self.inset).pr(space::S2).gap(space::S3).center_y().radius(radius::CONTROL).hover_group_focus();
        if self.pressable {
            r = r.role("button").focusable(true).hover(c.hover).focus_inset(theme::pal(k.dark));
        }
        // The label and the count are one run: the count in the small figures' type.
        let label = match self.count {
            Some(n) => {
                let words = format!("{} {n}", self.label);
                let from = self.label.len() + 1;
                let to = words.len();
                rich(words, vec![Span::new(from, to).color(c.faint).weight(ty::COUNT.weight).size(ty::COUNT.size)])
            }
            None => text(self.label),
        };
        r = r.child(label.font(ty::SECTION).color(ink).truncate_fade().shrink().min_w(0.0));
        if let Some(folded) = self.folded {
            let turn: &'static rune::Icon = if folded { &ic::CHEVRON_RIGHT } else { &ic::CHEVRON_DOWN };
            let chevron = icon(turn, space::ICON_ROW).key("chevron").color(c.icon_faint).a11y_hidden();
            // Open, it is revealed by the pointer or the keyboard; folded, it stays: it says what is hidden.
            r = r.child(if folded { chevron } else { motion::reveal(chevron) });
        }
        r = r.child(el().grow(1.0));
        if let Some(color) = self.dot {
            r = r.child(el().key("dot").size(7.0, 7.0).radius(radius::round(7.0)).fill(color).a11y_hidden());
        }
        if let Some(action) = self.action {
            r = r.child(el().size(space::H_SLOT, space::H_SLOT).center().child(motion::reveal(action)));
        }
        r
    }
}
