//! The floating layer over the main area: the card with the pane's own terminal in it, or the capsule.

use crate::state::Rundr;
use rundr_feature_float::view as card;
use rundr_feature_float::{Face, State};
use rundr_ui::tokens::space;
use rune::{Cx, El, col};
use rune_kit::Kit;

/// The main area `main` with its space's floating pane over it. Nothing floats, or a page covers the terminals: `main` as it was.
pub fn wrap(s: &Rundr, cx: &mut Cx<Rundr>, k: &Kit, main: El) -> El {
    let (Some(pane), false) = (s.float_pane(), s.page_front()) else { return main };
    let (title, icon) = crate::views::main_area::pane_face(s, pane);
    let address = s.model.address_of(pane).unwrap_or_default();
    let icon = match icon {
        Some((icon, tint)) => crate::views::program_icon(s, k, &icon, tint, space::ICON, k.c.text_base),
        None => rune::el().size(space::ICON, space::ICON),
    };
    let word = s.model.status(&address).map(|w| if matches!(w, "working" | "blocked") { w } else { "idle" });
    let face = Face { title, icon, word };
    let size = s.ui.float.size();
    let layer = match s.float_state() {
        State::Floating { rect, keys, .. } => {
            let body = col().key("float-body").w_full().grow(1.0).min_h(0.0).child(s.terminal_element(&s.pane_key(pane), cx, Some(pane)).unwrap_or_else(|| rundr_ui::empty::note(k, "Attaching\u{2026}")));
            Some(card::card_at::<Rundr>(k, *rect, pane, face, body, matches!(keys, rundr_feature_float::Keys::Held), s.ui.float.grip.active().is_some()))
        }
        State::Minimised { .. } => Some(card::capsule_at::<Rundr>(k, size, face)),
        State::Docked { .. } => None,
    };
    card::host::<Rundr>(main, layer)
}
