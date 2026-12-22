//! What the Overview's sections are made of: a card of rows under a title (some of them virtual lists), the row's shell with the cursor, and the small marks.

use crate::OverviewHost;
use rundr_ui::tokens::ty;
use opencode_ui::palette::Pal;
use opencode_ui::style::{UI, UI_MED};
use rundr_ui::buttons::member;
use rundr_ui::tokens::border::Borders as _;
use rundr_ui::tokens::space::H_LIST;
use rune::{Color, El, GrowthSpec, col, el, icon, row, text};
use rune_theme_opencode::icons as ic;
use std::borrow::Cow;
use std::rc::Rc;

/// A row of a card of the page: at least this high (a thread's, which has two lines; the rest are [`H_LIST`]).
pub const ROW_MIN: f32 = 48.0;
/// What a compact row of a list measures with the 0.5 pt rule over it, and a roomy one.
pub const COMPACT_ESTIMATE: f32 = H_LIST + 0.5;
pub const ROOMY_ESTIMATE: f32 = ROW_MIN + 0.5;
pub const MONO: rune::TextStyle = ty::MONO;

pub fn muted(p: &Pal, key: &'static str, words: impl Into<String>) -> El {
    text(words.into()).font(ty::BODY).color(p.muted).key(key).wrap()
}

pub fn dot(p: &Pal) -> El {
    text("\u{b7}").font(UI).color(p.muted).single_line().a11y_hidden()
}

/// What a card is made of, top to bottom: a row, or a list whose rows are built by index when they are in and near the view.
pub enum Part<H> {
    Row(El),
    /// Rows that press and are one roving group (one Tab stop, ↑ and ↓ between them), as "Needs you" is.
    Group(Vec<El>),
    List(List<H>),
}

/// Row `i` of a list, and whether a rule goes over it.
pub type Build<H> = Rc<dyn Fn(&H, usize, bool) -> El>;

/// `count` rows that are built (and laid out) only while they are in and near the view (`virtual_rows`, as the palette's and the Automations' lists are): 400 threads cost what a
/// screenful does. A row is asked for by its place and reads what it shows from the window's state, which holds the same data the view was made from.
pub struct List<H> {
    pub count: usize,
    /// Where an unmeasured row is taken to end: what a row of this list measures.
    pub estimate: f32,
    /// The key of row `i`, and a stamp of all of them: a list whose keys are its places has the count for one (the keys are not asked for again while it holds), one whose keys are
    /// its contents' (the commits') has a hash of them.
    pub key: Rc<dyn Fn(usize) -> String>,
    pub keys: u64,
    /// Row `i`, and whether a rule goes over it.
    pub build: Build<H>,
}

/// A rule over a row of a card: the row's own top border (0.5 pt, taking its room as a CSS border does), not an element of its own.
pub fn ruled(p: &Pal, r: El) -> El {
    r.rule_top(p.border).border_layout()
}

/// A row of a list, with its rule over it where one goes.
pub fn with_rule(p: &Pal, r: El, rule: bool) -> El {
    if rule { ruled(p, r) } else { r }
}

/// What a row of a list is when its data is no longer in the window's state: nothing (the view and the layout of one frame read the same state, so no handler lands between them).
pub fn gone(key: String) -> El {
    el().key(key)
}

/// A section: its title (13/530) with what it counts after it (13/440; the colour gives it a tone: the danger ink for "1 failing"), then the card of its parts.
/// A rule is drawn over every row of the card but the first.
#[allow(clippy::too_many_arguments)]
pub fn section<H: OverviewHost>(p: &'static Pal, key: &'static str, head_key: &'static str, title: &str, note: Option<(String, Color)>, mark: Option<El>, parts: Vec<Part<H>>) -> El {
    let mut head = row().key(head_key).w_full().h(28.0).gap(8.0).center_y().child(text(title.to_owned()).font(UI_MED).color(p.text).single_line());
    if let Some((note, tone)) = note {
        head = head.child(text(note).font(UI).color(tone).single_line().key("note").shrink().min_w(0.0));
    }
    head = head.children(mark);
    let mut card = col().key(format!("{key}-card")).w_full().radius(rundr_ui::tokens::radius::CONTROL).fill(p.layer1).clip_rounded(rundr_ui::tokens::radius::CONTROL).box_shadow(rundr_ui::tokens::elevation::ring_in(p.border_muted));
    let mut over = false;
    for part in parts {
        match part {
            Part::Row(r) => {
                card = card.child(if over { ruled(p, r) } else { r });
                over = true;
            }
            Part::Group(rows) if !rows.is_empty() => {
                let mut group = col().key(format!("{key}-group")).w_full();
                for (i, r) in rows.into_iter().enumerate() {
                    group = group.child(if over || i > 0 { ruled(p, r) } else { r });
                }
                card = card.child(rundr_ui::roving::list(group, title));
                over = true;
            }
            Part::Group(_) => {}
            Part::List(list) if list.count > 0 => {
                let (rule_first, estimate, count, keys) = (over, list.estimate, list.count, list.keys);
                let (key_of, build) = (list.key, list.build);
                // The rows of a list are one roving group: one Tab stop, ↑ and ↓ between them.
                card = card.child(rundr_ui::roving::list(
                    col()
                        .key(format!("{key}-rows"))
                        .w_full()
                        .growth(GrowthSpec::default())
                        .virtual_rows(count, estimate, move |_: &H, i| Cow::Owned(key_of(i)), move |s: &H, i| build(s, i, rule_first || i > 0))
                        .virtual_rows_version(keys),
                    title,
                ));
                over = true;
            }
            Part::List(_) => {}
        }
    }
    col().key(key).w_full().gap(8.0).child(head).child(card)
}

/// A row of a card: `min_h` at least, `px` in from each side, the cursor (the `pressed` wash and a 3 pt bar of the focus ink, the key `cursor` inside it) when it is the
/// one the keys are on. The wash is a child, inside the row's padding box, and not the row's fill: a row's rule is its own top border (`ruled`), and a fill would run under it.
pub fn shell(p: &Pal, key: String, cursor: bool, min_h: f32, px: f32) -> El {
    let r = row().key(key).w_full().min_h(min_h).px(px).py(if min_h > H_LIST { 8.0 } else { 4.0 }).gap(8.0).center_y();
    if cursor {
        r.child(el().key("wash").absolute(0.0, 0.0).w_full().h_full().fill(p.pressed).inert())
            .child(el().key("cursor").absolute(0.0, 6.0).w(3.0).h_full().radius(rundr_ui::tokens::radius::round(3.0)).fill(p.accent).inert())
    } else {
        r
    }
}

/// A row that presses: the pointer's hover overlay and the pointing cursor. The keyboard reaches it (a member of its list's roving group, or a Tab stop of its own: "Show all"), and a press leaves the keys where they were.
pub fn pressable(p: &Pal, r: El, help: &str) -> El {
    member(rundr_ui::widgets::tip_row(r.role("button").hover(p.hover), help), p)
}

/// A title in 13/530 over what it says in 13/440 muted (a row's two lines).
pub fn words(p: &Pal, title: String, title_font: rune::TextStyle, description: Option<String>) -> El {
    col()
        .key("words")
        .grow(1.0)
        .min_w(0.0)
        .child(text(title).font(title_font).color(p.text).truncate_fade().key("title"))
        .children(description.map(|d| text(d).font(UI).color(p.muted).truncate().key("description")))
}

pub fn plain(p: &Pal, key: &'static str, words: impl Into<String>) -> El {
    row().key(key).w_full().px(16.0).py(12.0).child(muted(p, "words", words).grow(1.0).min_w(0.0))
}

/// A row that opens and closes the rest of its card: a muted line of words (`1 failing · 5 passing`, `4 resolved`) with what pressing does, and a chevron.
pub fn disclosure(p: &Pal, key: &'static str, lead: Option<El>, pieces: El, what: &str, open: bool) -> El {
    let glyph = if open { &ic::CHEVRON_DOWN } else { &ic::CHEVRON_RIGHT };
    shell(p, key.to_owned(), false, H_LIST, 12.0)
        .label(what.to_owned())
        .expanded(open)
        .children(lead)
        .child(pieces)
        .child(text(what.to_owned()).font(UI).color(p.muted).single_line().key("what"))
        .child(icon(glyph, 16.0).color(p.icon_muted).key("chevron").a11y_hidden())
}
