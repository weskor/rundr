//! The card a tab shows while the pointer rests on it (`SPEC.md` 2.3; OpenCode's `tab_preview.rs` `view`): `floating`, `layer1`, `radius::CARD_INNER`, hung `GAP_PREVIEW` under
//! its tab and no wider than `W_PREVIEW`. It names the space (`UI`, `muted`), the tab's whole title (`UI_MED`, `text`), and one line for each of the tab's panes: a status
//! mark, the pane's title, and in the faint ink what the program there is doing. It takes no input and no focus, and comes and goes without a transition.

use crate::rows::{Mark, mark_el};
use crate::tokens::{self, Ground, Surface, elevation::Elevated as _, radius, space, ty};
use rune::{Align, El, Side, Span, Spring, Transition, col, el, rich, row, text};
use rune_kit::Kit;

/// About one character of the UI face, in points.
const EM: f32 = 7.0;

/// One pane of the tab.
pub struct Line {
    pub mark: Mark,
    pub title: String,
    /// What the program there is doing: its state and time, its last activity line.
    pub says: String,
}

/// What the card shows.
pub struct Preview {
    /// The key of the tab's element the card hangs under (`t-<id>`).
    pub anchor: String,
    pub project: String,
    pub title: String,
    pub lines: Vec<Line>,
}

pub fn card(k: &Kit, p: Preview) -> El {
    let pal = crate::theme::pal(k.dark);
    let c = tokens::colors(k.dark);
    // As wide as its longest line (a character is about `EM` points of the UI face) up to `W_PREVIEW`: the texts fade at their cuts, so they do not size the card themselves.
    let widest = p.lines.iter().map(|l| l.title.chars().count() + 1 + l.says.chars().count()).chain([p.project.chars().count(), p.title.chars().count()]).max().unwrap_or(0);
    // The card is `layer1`: its dim words are chosen for it, here, not by the caller.
    let dim = c.muted_on(Surface::Layer1, Ground::Base);
    let width = (widest as f32 * EM + 2.0 * space::S5 + space::ICON + space::S4).clamp(space::W_PREVIEW * 0.6, space::W_PREVIEW);
    let mut card = col()
        .key("tab-preview")
        .a11y_hidden()
        .inert()
        .anchored(p.anchor, Side::Bottom, Align::Start, space::GAP_PREVIEW)
        .anchored_round()
        .w(width)
        .padding(space::S5)
        .gap(space::S2)
        .radius(radius::CARD_INNER)
        .fill(c.layer1)
        .floating(pal)
        .transition(Transition::none())
        .motion(Spring::NONE);
    if !p.project.is_empty() {
        card = card.child(text(p.project).key("project").font(ty::UI).color(dim).truncate_fade());
    }
    if !p.title.is_empty() {
        card = card.child(text(p.title).key("title").font(ty::UI_MED).color(c.text).wrap());
    }
    for (i, line) in p.lines.into_iter().enumerate() {
        let said = if line.says.is_empty() {
            text(line.title.clone())
        } else {
            rich(format!("{} {}", line.title, line.says), vec![Span::new(line.title.len() + 1, line.title.len() + 1 + line.says.len()).color(dim)])
        };
        let mark = el().size(space::ICON, space::ICON).center().a11y_hidden().children(mark_el(k, &format!("pane-{i}"), line.mark, c.muted_on(Surface::Layer1, Ground::Base)));
        card = card.child(row().key(format!("pane-{i}")).w_full().gap(space::S4).center_y().child(mark).child(said.font(ty::UI_TNUM).color(c.text).truncate_fade().grow(1.0).min_w(0.0)));
    }
    card
}
