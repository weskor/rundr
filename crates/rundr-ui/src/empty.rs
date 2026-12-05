//! What the window says when there is nothing to show (`SPEC.md` 2.9; OpenCode's `home.rs` and `features/panels/src/menus.rs`): a composed card, not a message in the middle of
//! a blank. The [`card`] is the raised card of every surface; its content sits high, in a column of at most `W_EMPTY` that starts `TOP_EMPTY` under the card's top: a faint
//! mark, a title, one sentence, and a launcher row for each thing worth doing first ([`launcher`]: 41 pt, `layer1`, a 0.5 pt edge, `layer2` under the pointer). The empty pane
//! of a terminal that is still attaching is the mark and a short faint line ([`note`]).

use crate::tokens::{self, border::Borders as _, radius, space, ty};
use crate::{card as frame, theme};
use rune::{El, Icon, col, el, icon, row, text};
use rune_kit::Kit;
use opencode_ui::palette::Pal;
use opencode_ui::style::UI_MED;
use rune_theme_opencode::icons as ic;

/// The mark: `glyph` at 56 pt, at 10 % of the text ink. The window's empty card says "terminal"; a page says its own thing (the sidebar footer's icon for it).
fn mark(k: &Kit, glyph: &'static Icon) -> El {
    let c = tokens::colors(k.dark);
    icon(glyph, space::MARK).key("empty-mark").color(c.text).opacity(0.10).a11y_hidden()
}

/// The empty column: `glyph` as its mark, `title`, `body`, and `launchers` (built by [`launcher`], or a [`crate::command::command_block`] where the way forward is a command) in a column that sits high.
/// A page (the Board, Automations) puts it in its own body; [`card`] raises it into the window's empty card.
pub fn column(k: &Kit, glyph: &'static Icon, title: &str, body: &str, launchers: Vec<El>) -> El {
    let c = tokens::colors(k.dark);
    let words = col().key("empty").w_full().max_w(space::W_EMPTY).items_center().gap(space::S3).child(text(title.to_owned()).key("empty-title").font(ty::TITLE).color(c.text)).child(
        text(body.to_owned()).key("empty-body").font(ty::BODY).color(c.muted).wrap().max_w(space::W_EMPTY * 0.8),
    );
    // The first launcher is the one most people want: it rests on `layer2`, as the others do under the pointer.
    let launchers = launchers.into_iter().enumerate().map(|(n, l)| if n == 0 { l.fill(c.layer2) } else { l });
    let list = col().key("launchers").w_full().gap(space::S2).mt(space::S6).children(launchers);
    col().w_full().max_w(space::W_EMPTY).items_center().px(space::S6).pt(space::TOP_EMPTY).gap(space::S6).child(mark(k, glyph)).child(words).child(list)
}

/// The empty card: [`column`] in the raised card of every surface.
pub fn card(k: &Kit, title: &str, body: &str, launchers: Vec<El>) -> El {
    frame::raised(theme::pal(k.dark)).key("empty-card").w_full().h_full().child(frame::clipped(col().items_center()).child(column(k, &ic::TERMINAL, title, body, launchers)))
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
        .child(text(title.to_owned()).key("title").font(ty::UI).color(c.text).truncate_fade().w(space::W_LAUNCHER_TITLE).shrink().min_w(0.0))
        .child(text(detail.to_owned()).key("detail").font(ty::UI).color(c.muted).truncate_fade().grow(1.0).min_w(0.0));
    if !keys.is_empty() {
        r = r.child(el().key("keys").child(crate::widgets::key_caps(crate::theme::pal(k.dark), keys, crate::widgets::KeySize::Md, crate::widgets::KeyTone::Row)));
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
        .child(mark(k, &ic::TERMINAL))
        .children((!words.is_empty()).then(|| text(words.to_owned()).key("empty-pane-words").font(ty::MD).color(c.faint).wrap().max_w(space::W_NOTE)))
}

/// The empty pane of a terminal that is being started: the mark, then the one busy ring, sitting high as [`note`] does. The ring mounts invisible and fades in after the loading delay, so a start that is
/// done in a quarter of a second shows none. What a start has to say after two seconds is `problem::Waiting` and `problem::Failed`.
pub fn starting(k: &Kit) -> El {
    col().key("empty-pane").w_full().grow(1.0).min_h(0.0).items_center().justify_center().gap(space::S5).pb(space::PB_NOTE).child(mark(k, &ic::TERMINAL)).child(crate::motion::loading(crate::widgets::spinner(k, space::ICON)).key("starting-busy"))
}

/// A state with nothing to read: a title and a line under it, and what can be done about it (`action`: the page's primary, or a ghost button, never the `layer2` plate, which is the
/// disabled primary's look). OpenCode's empties: 13/530, then 13/440 in the muted ink, at most 282 wide. It sits where `problem::Failed` and `Waiting` sit (`problem::placed`), so a pane
/// that has nothing to show has one place for it.
pub fn state(p: &Pal, key: &'static str, title: &str, detail: &str, busy: bool, action: Option<El>) -> El {
    let mut card = col()
        .key(format!("{key}-card"))
        .w_full()
        .max_w(STATE_W)
        .gap(4.0)
        .child(text(title.to_owned()).font(UI_MED).color(p.text).key("state-title"))
        .child(text(detail.to_owned()).font(ty::BODY).color(p.muted).wrap().key("state-detail"));
    if busy {
        card = card.child(el().h(8.0)).child(opencode_ui::style::activity_ring(p));
    }
    if let Some(action) = action {
        card = card.child(el().h(12.0)).child(row().gap(8.0).child(action));
    }
    crate::problem::placed(crate::theme::kit(p.dark), key, None, vec![card])
}

/// The width of a state's text: OpenCode's empty states hold theirs to 282.
const STATE_W: f32 = 282.0;
