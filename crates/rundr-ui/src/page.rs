//! A page's frame (`docs/design-system.md`, "A page's frame"): the header every page of the window has, and the list beside its detail. Settings, Automations and the Board are pages in a card
//! ([`crate::card`]); **all three** build their header with [`Header`] and their body with [`split`], so a person moving from one to the next sees the same frame.
//!
//! The header is 48 pt (`H_BAR`) over a 0.5 pt rule: **back** (28 pt, "Back to app"), the **title**, an optional **count with its noun** ("11 tasks", never a bare number), then at the end
//! the **search** ([`Search`]: the page gives the value and where it is kept, the kit draws the field with its magnifier), at most one **status** ([`Status`]: a kind and its words, the kit draws the
//! mark; a status that is fine says nothing, so there is none to give), and the one **primary** button, 28 pt high ([`primary`]). Nothing else.
//!
//! The body is [`split`]: the list beside its detail (Automations), a wide list with an inspector of a given width at its end (the Board), or a nav column beside the section (Settings).

use crate::tokens::{self, On, border, space, ty};
use opencode_ui::widgets::LABEL;
use crate::agent_mark::{AgentState, MarkSize, agent_mark};
use rune::{El, TextEdit, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, TextInput};
use rune_theme_opencode::icons as ic;

/// The list's width beside a detail.
pub const LIST_W: f32 = 360.0;
/// The list's width beside a detail under [`NARROW_UNDER`] of window.
pub const LIST_W_NARROW: f32 = 300.0;
/// Under this window width the list is [`LIST_W_NARROW`].
pub const NARROW_UNDER: f32 = 1100.0;
/// The widest a detail's reading column is.
pub const DETAIL_W: f32 = 728.0;
/// Under this window width a page shows its list or its detail, not both.
pub const TWO_COLUMNS: f32 = 720.0;

/// The back button of a page's header: 28 pt, the muted arrow, the tooltip "Back to app" and its key as a cap (Escape). The caller gives it the press (`.on_press(…)`).
pub fn back(k: &Kit, key: &'static str) -> El {
    crate::widgets::help_keys(back_to(k, key, "Back to app"), ["Escape"])
}

/// A 28 pt back button that says where it goes (`"Back to the list"`), with no key: the one-column detail of [`split`] has one. The caller gives it the press.
pub fn back_to(k: &Kit, key: &'static str, label: &str) -> El {
    let c = tokens::colors(k.dark);
    row()
        .key(key)
        .role("button")
        .focusable(true)
        .preserve_focus_on_press(false)
        .label(label.to_owned())
        .help(label.to_owned())
        .size(space::H_CONTROL, space::H_CONTROL)
        .center()
        .radius(tokens::radius::CONTROL)
        .hover(c.hover)
        .press(c.pressed)
        .child(rune::icon(&ic::ARROW_LEFT, space::ICON).color(c.icon_muted))
}

/// The page's one primary button: the neutral contrast fill, 28 pt high ("New automation", "Start the engine"). The caller gives it the press, builds it with the kit and keys it.
pub fn primary(label: &str) -> Button {
    Button::new(label.to_owned()).variant(ButtonVariant::Contrast).control_size(ControlSize::Large)
}

/// The page's search: the field's value and where it is kept (`|s: &mut Rundr| &mut s.autos_mut().query`); the kit draws the field, 28 pt high and 200 wide, with its magnifier and "Search" as its words.
pub struct Search<H> {
    key: &'static str,
    label: &'static str,
    value: TextEdit,
    edit: fn(&mut H) -> &mut TextEdit,
}

impl<H: 'static> Search<H> {
    /// `key`: the field's (`autos-search`); `label`: what it searches, for the screen reader ("Search automations").
    pub fn new(key: &'static str, label: &'static str, value: &TextEdit, edit: fn(&mut H) -> &mut TextEdit) -> Search<H> {
        Search { key, label, value: value.clone(), edit }
    }

    fn build(self, k: &Kit) -> El {
        TextInput::new(&self.value).placeholder("Search").label(self.label).leading_icon(&ic::MAGNIFYING_GLASS).spellcheck(false).width(Some(200.0)).height(space::H_CONTROL).on_edit(self.edit).build(k).key(self.key)
    }
}

/// What a status is: a page whose status is fine says nothing, so there is no kind for fine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusKind {
    /// Starting, connecting, syncing.
    Working,
    /// Off, and meant to be.
    Idle,
    /// The person has to do something.
    NeedsYou,
    /// It failed.
    Failed,
}

impl StatusKind {
    fn state(self) -> AgentState {
        match self {
            StatusKind::Working => AgentState::Working,
            StatusKind::Idle => AgentState::Idle,
            StatusKind::NeedsYou => AgentState::NeedsYou,
            StatusKind::Failed => AgentState::Failed,
        }
    }
}

/// A status in the header: a kind (the kit draws its mark, `agent_mark`) and the words that say it ("Engine stopped"; the mark alone is a colour).
pub struct Status {
    pub kind: StatusKind,
    pub words: String,
    /// What the status means, in a tooltip.
    pub help: Option<String>,
}

impl Status {
    pub fn new(kind: StatusKind, words: &str) -> Status {
        Status { kind, words: words.to_owned(), help: None }
    }

    /// What the status means, in a tooltip.
    pub fn help(mut self, help: &str) -> Status {
        self.help = Some(help.to_owned());
        self
    }
}

/// A page's header: `Header::new("automations", "Automations").back(page::back(k, "autos-back").on_press(…)).count(3, "automation", "automations").search(Search::new(…)).status(Status::new(…)).primary(button).build(k)`.
pub struct Header<H> {
    key: String,
    title: El,
    back: Option<El>,
    count: Option<(usize, String, String)>,
    on: On,
    search: Option<Search<H>>,
    status: Option<Status>,
    primary: Option<El>,
}

impl<H: 'static> Header<H> {
    /// `key`: the page's (`automations`): the bar is `<key>-header`, its rule `<key>-rule`, its title `<key>-title`.
    pub fn new(key: &str, title: &str) -> Header<H> {
        Header { key: key.to_owned(), title: text(title.to_owned()).key(format!("{key}-title")).font(LABEL), back: None, count: None, on: On::Card, search: None, status: None, primary: None }
    }

    /// The back button ([`back`], with the press added).
    pub fn back(mut self, button: El) -> Header<H> {
        self.back = Some(button);
        self
    }

    /// How many there are, with its noun: "1 task", "11 tasks". None is not said ("0 tasks" says nothing a page does not), except while the search has a value: then 0 is the answer to it.
    pub fn count(mut self, n: usize, singular: &str, plural: &str) -> Header<H> {
        self.count = Some((n, singular.to_owned(), plural.to_owned()));
        self
    }

    /// What the header sits on, which its dim words (the count, the status) are chosen for: the plain card by default, [`On::LAYER1`] inside a dialog or a settings group.
    pub fn on(mut self, on: On) -> Header<H> {
        self.on = on;
        self
    }

    /// The search ([`Search`]).
    pub fn search(mut self, search: Search<H>) -> Header<H> {
        self.search = Some(search);
        self
    }

    /// The one status that is not fine ([`Status`]); a page whose status is fine does not call this.
    pub fn status(mut self, status: Status) -> Header<H> {
        self.status = Some(status);
        self
    }

    /// The primary button ([`primary`], built, with the press added): last, at the end.
    pub fn primary(mut self, button: El) -> Header<H> {
        self.primary = Some(button);
        self
    }

    /// The header and its rule, one column.
    pub fn build(self, k: &Kit) -> El {
        let c = tokens::colors(k.dark);
        let dim = c.dim(self.on);
        let searched = self.search.as_ref().is_some_and(|s| !s.value.text.is_empty());
        let mut title = row().key(format!("{}-titles", self.key)).gap(space::S4).center_y().min_w(0.0).shrink().child(self.title.color(c.text).single_line());
        if let Some((n, singular, plural)) = self.count.filter(|(n, ..)| *n > 0 || searched) {
            title = title.child(text(format!("{n} {}", if n == 1 { singular } else { plural })).key(format!("{}-count", self.key)).font(ty::UI_SMALL_TNUM).color(dim).single_line());
        }
        let mut bar = row().key(format!("{}-header", self.key)).w_full().h(space::H_BAR).px(space::S5).gap(space::S4).center_y().window_drag().children(self.back).child(title).child(el().grow(1.0));
        if let Some(search) = self.search {
            bar = bar.child(search.build(k));
        }
        if let Some(status) = self.status {
            let mark = agent_mark(k, &format!("{}-status", self.key), status.kind.state(), MarkSize::Glyph);
            let mut one = row().key(format!("{}-status", self.key)).gap(space::S3).center_y().child(mark).child(text(status.words).font(ty::UI_SMALL).color(dim).single_line());
            if let Some(help) = status.help {
                one = one.help(help);
            }
            bar = bar.child(one);
        }
        bar = bar.children(self.primary);
        col().w_full().child(bar).child(border::rule_h(c.border).key(format!("{}-rule", self.key)))
    }
}

/// Where the list stands in [`split`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side {
    /// The list first, [`LIST_W`] wide ([`LIST_W_NARROW`] under [`NARROW_UNDER`] of window), the detail taking the rest in a column of at most [`DETAIL_W`] (Automations).
    ListFirst,
    /// A wide list that takes the rest, then an inspector this wide at the end, the rule down its start (the Board).
    InspectorEnd(f32),
    /// A nav column this wide first, then the section in a column of at most [`DETAIL_W`] (Settings).
    NavFirst(f32),
}

/// The width [`split`] assumes before its first layout: wide enough for two columns.
const FIRST_W: f32 = NARROW_UNDER;

/// The body of a page: the list and the detail with the rule between them. **It measures its own width** (the row keyed `key`, as the last frame laid it out: `memo::layout_size`, so a resize builds
/// it again) and never takes one from the caller, so the breakpoints flip at the same place on every page: under [`TWO_COLUMNS`] it is one column, the detail when `detail_open` and the list when not;
/// [`LIST_W_NARROW`] replaces [`LIST_W`] under [`NARROW_UNDER`]. **In one column the detail has the way back to the list**: a [`back_to`] strip above it that presses as `to_list` does (the caller builds it
/// with its press: `page::back_to(k, "autos-to-list", "Back to the list").on_press(…)`); in two columns `to_list` is not drawn.
/// The detail is the caller's `detail` content: split puts it in the scroller (`<key>-detail-scroll`) of a column at most [`DETAIL_W`] (the inspector, as wide as given, for [`Side::InspectorEnd`]), so a caller
/// builds no scroller of its own. The list is `list` in a column with 12 pt padding.
pub fn split(k: &Kit, key: &str, side: Side, detail_open: bool, list: El, detail: El, to_list: El) -> El {
    use crate::scrolls::{Cue, area};
    let (c, p) = (tokens::colors(k.dark), crate::theme::pal(k.dark));
    let own_w = rune::memo::layout_size(key).map_or(FIRST_W, |[w, _]| w);
    let two = own_w >= TWO_COLUMNS;
    let scroll = |cap: f32| {
        let column = col().key(format!("{key}-detail")).w_full().max_w(cap).px(space::S7).pt(space::S7).pb(space::S8 + space::S7).child(detail);
        area(p, &format!("{key}-detail-scroll"), Cue::Body, col().grow(1.0).shrink().min_w(0.0).h_full().min_h(0.0).items_center().scroll_margin(space::S6), column)
    };
    // One column with the detail open: the way back to the list over it.
    let alone = |scrolled: El| col().key(format!("{key}-detail-alone")).w_full().grow(1.0).min_h(0.0).child(row().w_full().h(space::H_BAR).px(space::S5).center_y().child(to_list)).child(scrolled);
    let list_pane = |w: Option<f32>| {
        let pane = col().key(format!("{key}-list")).h_full().min_h(0.0).px(space::S5).pt(space::S5);
        match w {
            Some(w) => pane.w(w),
            None => pane.grow(1.0).min_w(0.0),
        }
        .child(list)
    };
    let whole = || row().key(key.to_owned()).w_full().grow(1.0).min_h(0.0);
    match side {
        Side::ListFirst | Side::NavFirst(_) => {
            let w = match side {
                Side::NavFirst(w) => w,
                _ if own_w < NARROW_UNDER => LIST_W_NARROW,
                _ => LIST_W,
            };
            match (two, detail_open) {
                (true, _) => whole().child(border::line_end(list_pane(Some(w)), c.border)).child(scroll(DETAIL_W)),
                (false, true) => whole().child(alone(scroll(DETAIL_W))),
                (false, false) => whole().child(list_pane(None)),
            }
        }
        Side::InspectorEnd(w) => match (two, detail_open) {
            (true, _) => whole().child(list_pane(None)).child(border::line_start(col().key(format!("{key}-inspector")).w(w).h_full().min_h(0.0).child(scroll(w)), c.border)),
            (false, true) => whole().child(alone(scroll(w))),
            (false, false) => whole().child(list_pane(None)),
        },
    }
}

/// What a [`banner`] is about; the mark says it, the words stay in the text ink.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// Something waits for the person: the Needs-you mark.
    Waits,
    /// Something stopped or did not happen: the Failed mark.
    Failed,
    /// Something to know: the muted info mark.
    Note,
}

/// A page's banner, the one piece for what a page has to say above its list (the engine is not running, a command failed, a file did not read): the tone's mark ([`Tone`]), a title in the text ink, a sentence under it
/// in the muted ink, and at the end the buttons that mend it. `layer1`, a hairline, `CARD_INNER` corners ([`banner_row`] gives it the page's padding); Automations and the Board draw theirs with this and with nothing of their own.
pub fn banner(k: &Kit, key: &'static str, tone: Tone, title: &str, body: &str, actions: Vec<El>) -> El {
    use opencode_ui::widgets::{BODY, BODY_MED};
    let (c, p) = (tokens::colors(k.dark), crate::theme::pal(k.dark));
    let mark = match tone {
        Tone::Waits => agent_mark(k, &format!("{key}-mark"), AgentState::NeedsYou, MarkSize::Glyph),
        Tone::Failed => agent_mark(k, &format!("{key}-mark"), AgentState::Failed, MarkSize::Glyph),
        Tone::Note => el().key(format!("{key}-mark")).size(MarkSize::Glyph.boxed(), MarkSize::Glyph.boxed()).center().a11y_hidden().child(rune::icon(&ic::INFO, space::ICON_ROW).color(c.icon_muted)),
    };
    let mut words = col().grow(1.0).shrink().min_w(0.0).gap(space::S2).child(row().w_full().gap(space::S4).center_y().child(mark).child(text(title.to_owned()).font(BODY_MED).color(c.text).grow(1.0).shrink().min_w(0.0).wrap()));
    if !body.is_empty() {
        words = words.child(text(body.to_owned()).font(BODY).color(c.dim(On::LAYER1)).wrap().selectable(true));
    }
    row().key(key).role("alert").w_full().px(space::S6).py(space::S5).gap(space::S6).items_start().radius(tokens::radius::CARD_INNER).fill(p.layer1).box_shadow(tokens::elevation::ring_in(p.border_muted)).child(words).children((!actions.is_empty()).then(|| row().gap(space::S4).center_y().flex_wrap().children(actions)))
}

/// A page's [`banner`] in its place above the list: the page's padding around it.
pub fn banner_row(banner: El) -> El {
    row().w_full().px(space::S6).py(space::S5).child(banner)
}
