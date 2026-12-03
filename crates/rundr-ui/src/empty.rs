//! What the window says when there is nothing to show (`SPEC.md` 2.9; OpenCode's `home.rs` and `features/panels/src/menus.rs`): a composed card, not a message in the middle of
//! a blank. The [`card`] is the raised card of every surface; its content sits high, in a column of at most `W_EMPTY` that starts `TOP_EMPTY` under the card's top: a faint
//! mark, a title, one sentence, and a launcher row for each thing worth doing first ([`launcher`]: 41 pt, `layer1`, a 0.5 pt edge, `layer2` under the pointer). The empty pane
//! of a terminal that is still attaching is the mark and a short faint line ([`note`]).

use crate::tokens::{self, border::Borders as _, radius, space, ty};
use crate::{card as frame, theme};
use rune::{El, Icon, col, el, icon, row, text};
use rune_kit::{Keybind, Kit};
use rune_theme_opencode::icons as ic;

/// The mark: the terminal glyph at 56 pt, at 10 % of the text ink.
fn mark(k: &Kit) -> El {
    let c = tokens::colors(k.dark);
    icon(&ic::TERMINAL, space::MARK).key("empty-mark").color(c.text).opacity(0.10).a11y_hidden()
}

/// The empty card: `title`, `body`, and `launchers` (built by [`launcher`]) in a column that sits high.
pub fn card(k: &Kit, title: &str, body: &str, launchers: Vec<El>) -> El {
    let c = tokens::colors(k.dark);
    let words = col().key("empty").w_full().max_w(space::W_EMPTY).items_center().gap(space::S3).child(text(title.to_owned()).key("empty-title").font(ty::TITLE).color(c.text)).child(
        text(body.to_owned()).key("empty-body").font(ty::BODY).color(c.muted).wrap().max_w(space::W_EMPTY * 0.8),
    );
    let list = col().key("launchers").w_full().gap(space::S2).mt(space::S6).children(launchers);
    let column = col().w_full().max_w(space::W_EMPTY).items_center().px(space::S6).pt(space::TOP_EMPTY).gap(space::S6).child(mark(k)).child(words).child(list);
    frame::raised(theme::pal(k.dark)).key("empty-card").w_full().h_full().child(frame::clipped(col().items_center()).child(column))
}

/// One launcher: an icon, what it does, a line on what that is, and its keys. The caller gives it the press of the command it runs.
pub fn launcher(k: &Kit, key: &str, glyph: &'static Icon, title: &str, detail: &str, keys: &[String]) -> El {
    let c = tokens::colors(k.dark);
    let mut r = row()
        .key(key.to_owned())
        .w_full()
        .h(space::H_LAUNCHER)
        .px(space::PX_LAUNCHER)
        .gap(space::S6)
        .center_y()
        .radius(radius::CARD_INNER)
        .fill(c.layer1)
        .edge(c.border)
        .hover(c.layer2)
        .role("button")
        .label(title.to_owned())
        .child(icon(glyph, space::ICON).color(c.icon_muted).a11y_hidden())
        .child(text(title.to_owned()).key("title").font(ty::UI).color(c.text).single_line())
        .child(text(detail.to_owned()).key("detail").font(ty::UI).color(c.muted).truncate_fade().grow(1.0).min_w(0.0));
    if !keys.is_empty() {
        r = r.child(el().key("keys").child(Keybind::new(keys).build(k)));
    }
    r
}

/// The empty pane: the mark, then one faint line, sitting high.
pub fn note(k: &Kit, words: &str) -> El {
    let c = tokens::colors(k.dark);
    col()
        .key("empty-pane")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .items_center()
        .justify_center()
        .gap(space::S5)
        .pb(space::PB_NOTE)
        .child(mark(k))
        .child(text(words.to_owned()).key("empty-pane-words").font(ty::MD).color(c.faint).wrap().max_w(space::W_NOTE))
}
