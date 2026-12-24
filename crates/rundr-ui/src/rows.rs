//! The one row of every list in the sidebar (`SPEC.md` 2.4; OpenCode's `sidebar/sections/row.rs`): 28 pt, `radius::CONTROL`, a 16 pt lead, the name in one text run that fades
//! at the cut (never an ellipsis), and one trailing mark in a 20 pt slot: a 7x7 dot, the ring spinner, or one count. What else a row knows is revealed on hover and focus in
//! that slot's place ([`Row::action`]) or lives in its tooltip and its menu.
//!
//! The selected row wears one `pressed` wash. It is on the selected row in the frame the selection moves to it, whoever moved it: a key, a press, the core's answer.
//!
//! The section heads ([`Head`]) are the same row's neighbours: 28 pt, 16 in from the edge, `SECTION` type, one action revealed on hover.

use crate::agent_mark::{AgentState, MarkSize, agent_mark};
use crate::line_sign::Sign;
use crate::motion::Reason;
use crate::theme;
use crate::tokens::{self, Colors, Ground, On, Surface, motion, radius, space, ty};
use opencode_ui::focus::FocusExt as _;
use rune::{Color, El, Span, Tx, col, el, icon, rich, row, text};
use rune_kit::Kit;
use rune_theme_opencode::icons as ic;

/// What a row says at its end, in one 20 pt slot.
#[derive(Clone, Default)]
pub enum Mark {
    #[default]
    None,
    /// An agent's state: [`agent_mark`], the one drawing of a state (the busy ring, the idle ring, the check, the triangle, the cross), 14 pt in the slot.
    State(AgentState),
    /// One short count or age (`↑3`, `12m`), in the faint ink, tabular.
    Count(String),
    /// A 14 pt glyph in an ink: what has no dot of its own (an automation's message waiting on an agent's input line).
    Glyph(&'static rune::Icon, Color),
    /// A time (`when::short`: one unit, "42 s", "3 min") in a column of its own: `UI_SMALL_TNUM`, `faint`, right-aligned, so the times of a card's rows stand under each other.
    Time(String),
}

/// How wide the column of a [`Mark::Time`] is: "59 min" in `UI_SMALL_TNUM`.
const TIME_W: f32 = 40.0;

/// How tall a row with a second line ([`Row::under`]) is: the 28 pt row, the line under it, and room after the line, so that the line stands nearer to its own name than to the next row's. A list that sums its rows' heights counts this for such a row.
pub const H_UNDER: f32 = space::H_CONTROL + space::H_SMALL;

/// How a request stands, as the colour of the dot before its words (the Overview's: `danger` for what fails, `success` for what is settled well, the waiting ink otherwise).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// Failing checks, conflicts, changes requested.
    Blocked,
    /// Approved, or a good event.
    Done,
    /// In review, running, draft: still waiting.
    Open,
}

impl Standing {
    /// The standing a request's status word says (`forge::status`: `blocked`, `done`, anything else is waiting).
    pub fn of(status: &str) -> Standing {
        match status {
            "blocked" => Standing::Blocked,
            "done" => Standing::Done,
            _ => Standing::Open,
        }
    }

    pub(crate) fn ink(self, c: &Colors) -> Color {
        match self {
            Standing::Blocked => c.danger,
            Standing::Done => c.success,
            Standing::Open => c.icon_muted,
        }
    }
}

/// A row's second line: a sign ([`Sign`]) and its words, one pressable line. `press` runs on the line (a press of the row's other part selects the row).
struct Under {
    words: String,
    tail: Option<String>,
    side: Option<El>,
    sign: Sign,
    label: String,
    tip: String,
    press: Box<dyn FnOnce(El) -> El>,
}

/// A row of a list. `key` is the row's own key, and `name` what it is called.
pub struct Row {
    key: String,
    name: String,
    detail: Option<String>,
    lead: Option<El>,
    depth: u8,
    selected: bool,
    behind: bool,
    quiet: bool,
    small: bool,
    mark: Mark,
    mark_key: Option<String>,
    action: Option<El>,
    two_lines: bool,
    chevron: Option<(El, bool)>,
    after: Option<El>,
    lead_action: Option<El>,
    ground: Ground,
    under: Option<Under>,
}

impl Row {
    pub fn new(key: impl Into<String>, name: impl Into<String>) -> Row {
        Row { key: key.into(), name: name.into(), detail: None, lead: None, depth: 0, selected: false, behind: false, quiet: false, small: false, mark: Mark::None, mark_key: None, action: None, two_lines: false, chevron: None, after: None, lead_action: None, ground: Ground::Deep, under: None }
    }

    /// A second line under the name (its sign under the lead, its words under the name), `H_UNDER` high in all: a sign and words (a request's, `!561 checks failing`; what an automation just did), in one line that ends in an ellipsis where it is too long.
    /// It is a button of its own named `label`, with a tooltip of its own (`tip`: the words in full, since the line may be cut, and what a press does), and `press` is what it does; a press of
    /// the rest of the row, and a drag that starts on the line, are the row's.
    pub fn under<S: 'static>(mut self, words: impl Into<String>, sign: Sign, label: impl Into<String>, tip: impl Into<String>, press: impl Fn(&mut S, &mut Tx) + 'static) -> Row {
        self.under = Some(Under { words: words.into(), tail: None, side: None, sign, label: label.into(), tip: tip.into(), press: Box::new(move |e| e.on_press(press)) });
        self
    }

    /// Words at the end of the second line that are never cut (when a run was, that it failed): the words before them give way.
    pub fn under_tail(mut self, words: impl Into<String>) -> Row {
        if let Some(under) = &mut self.under {
            under.tail = Some(words.into());
        }
        self
    }

    /// A small pressable of its own (20 pt) at the end of the second line, under the row's mark.
    pub fn under_side(mut self, e: El) -> Row {
        if let Some(under) = &mut self.under {
            under.side = Some(e);
        }
        self
    }

    /// What stands right after the name, always there, and takes its room from it: how many rows are folded away under this one.
    pub fn after(mut self, e: El) -> Row {
        self.after = Some(e);
        self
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

    /// What takes the lead's place while the pointer or the keyboard is on the row: a small pressable of its own (20 pt), such as the fold of what hangs under the row. It takes no width of the name.
    pub fn lead_action(mut self, e: El) -> Row {
        self.lead_action = Some(e);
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

    /// The shown row while a page (Automations, Settings) stands in front of the terminals: the person is on the page, so the page's row has the `pressed` wash and this one only `hover`'s.
    pub fn behind(mut self, on: bool) -> Row {
        self.behind = on;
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

    /// The name takes a second line where one is too short for it (a row that waits for the person says what it is about), and ends in an ellipsis after that.
    pub fn two_lines(mut self) -> Row {
        self.two_lines = true;
        self
    }

    /// What the list sits on, which the dim words are chosen for: the sidebar's `deep` (the default), a card's `base`, or the activity card's `layer1`.
    pub fn ground(mut self, ground: Ground) -> Row {
        self.ground = ground;
        self
    }

    /// A disclosure control before the mark: hidden until the row is hovered or focused, unless `open` (an open row says so).
    pub fn chevron(mut self, e: El, open: bool) -> Row {
        self.chevron = Some((e, open));
        self
    }

    pub fn build(self, k: &Kit) -> El {
        let p = theme::pal(k.dark);
        let c = tokens::colors(k.dark);
        let h = if self.small { space::H_SMALL } else { space::H_CONTROL };
        let font = if self.selected { ty::UI_MED } else { ty::UI };
        // What the row's dim words sit on is the row's to know: a selected row wears `pressed`, a quiet one is under `hover` when the pointer is on it, both over the list's ground.
        let quiet_ink = c.muted_on(Surface::Hover, self.ground);
        // On a card's own `layer1` (the activity card) nothing is `faint`: the dim ink is the one that reads there.
        let dim = if self.selected { c.muted_on(Surface::Pressed, self.ground) } else if self.ground == Ground::Layer1 { c.dim(On::LAYER1) } else { c.faint };
        let ink = if self.quiet && !self.selected { quiet_ink } else { c.text };
        let name = fade(&self.name, self.detail.as_deref(), font, ink, dim);
        let name = if self.two_lines { name.max_lines(2) } else { name };
        let start = space::S4 + f32::from(self.depth) * space::INDENT;
        let r = if self.two_lines { row().min_h(h).py(space::S2) } else { row().h(h) };
        let mut r = r.w_full().pl(start).pr(space::S2).gap(space::S4).center_y();
        // A row with a second line is a column of the two lines under one wash, one focus ring and one hover; the first line is the row it was.
        if self.under.is_none() && self.selected {
            r = r.child(wash(c, self.behind));
        }
        let leads = self.lead_action.is_some();
        if let Some(lead) = self.lead {
            let lead = el().key("lead").size(space::ICON, space::ICON).center().a11y_hidden().child(lead);
            r = r.child(match self.lead_action {
                None => lead,
                // The 24 pt hit box is wider than the lead: its box gives the row the lead's 16 back.
                Some(action) => row().size(space::HIT, space::HIT).mx((space::ICON - space::HIT) / 2.0).center().child(motion::conceal(lead)).child(row().key("lead-action").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).center().child(motion::reveal(action))),
            });
        }
        r = match self.after {
            None => r.child(name.grow(1.0)),
            Some(after) => r.child(row().h(h).grow(1.0).min_w(0.0).gap(space::S2).center_y().child(name.shrink()).child(after)),
        };
        let grouped = leads || self.action.is_some() || self.chevron.as_ref().is_some_and(|(_, open)| !open);
        if let Some((chevron, open)) = self.chevron {
            r = r.child(if open { chevron } else { motion::reveal(chevron) });
        }
        let turns = matches!(self.mark, Mark::State(AgentState::Working));
        r = r.child(slot(k, &self.key, self.mark, dim, self.mark_key, self.action));
        let mut shell = match self.under {
            None => r,
            Some(mut under) => {
                // Level with the line's words. Its 24 pt box meets the first line's action's in 4 pt, where a press is this one's.
                let side = under.side.take().map(|e| row().key("under-side").size(space::HIT, space::HIT).pin(None, Some(space::H_SLOT + space::S1), Some(space::S1), None).child(e.mx(0.0).my(0.0)));
                // The words are the ink that reads on the shown row's `pressed` wash, which is a step over `hover`.
                let line = under_line(k, &self.key, under, start, c.muted_on(Surface::Pressed, self.ground), side.is_some(), turns);
                col().w_full().h(H_UNDER).claims_drag_axis(false).children(self.selected.then(|| wash(c, self.behind))).child(r).child(line).children(side)
            }
        };
        shell = shell.key(self.key).radius(radius::CONTROL).role("button").focusable(true).focus_inset(p).focus_selected(self.selected);
        shell = if self.selected { shell } else { shell.hover(c.hover) };
        if grouped { shell.hover_group_focus() } else { shell }
    }
}

/// The second line of a row, in the row's own two columns: the sign centred under the lead (which starts `start` in) and the words under the name. The line's box is 24 pt tall, 2 pt of it over the row's first line,
/// so the line is a target a pointer lands on; what it says stands at the top of it, 20 pt under the name and 32 over the next row's. The row's wash is the only box: under the pointer the line's words go from `dim`
/// to the `text` ink (a wash of its own was a button in a button).
fn under_line(k: &Kit, key: &str, under: Under, start: f32, dim: Color, beside: bool, still: bool) -> El {
    let c = tokens::colors(k.dark);
    let said = |words: String| text(words).font(ty::UI_SMALL).color(dim).group_color(c.text).single_line().a11y_hidden();
    let words = said(under.words).key("words").truncate().shrink().min_w(0.0);
    let sign = el().key("sign").size(space::ICON, space::ICON).child(swapping(under.sign.draw(k, still)));
    let line = row().h(space::HIT).pb(space::S4).pr(space::S2).grow(1.0).min_w(0.0).gap(space::S4).center_y().radius(radius::SMALL).hover_group().child(sign);
    let line = line.child(row().grow(1.0).min_w(0.0).child(words).children(under.tail.map(|t| said(format!("\u{a0}\u{b7} {t}")).key("tail"))));
    let line = line.key(format!("{key}-request")).role("button").focusable(true).press_on_return().preserve_focus_on_press(true).label(under.label);
    let line = crate::widgets::tip_row((under.press)(line), &under.tip);
    // Room for what stands beside the line (`Row::under_side`).
    let line = if beside { line.mr(space::H_SLOT) } else { line };
    row().key("under").w_full().h(space::H_SMALL).mt(-space::S1).pl(start).pr(space::S2).child(line)
}

/// A state that changes by itself fades into the next one (`Reason::Status`).
fn swapping(e: El) -> El {
    crate::motion::animated(e.transition(crate::motion::transition(motion::mark_swap())), Reason::Status)
}

/// A rail's cell (the collapsed sidebar): 28x28, the lead centred, a 7x7 dot at its top end, the same wash as a row's.
pub fn cell(k: &Kit, key: impl Into<String>, lead: El, state: Option<AgentState>, selected: bool, behind: bool) -> El {
    let c = tokens::colors(k.dark);
    let key = key.into();
    let mut r = el().key(key.clone()).size(space::H_CONTROL, space::H_CONTROL).center().radius(radius::CONTROL).role("button").focusable(true).press_on_return().focus_inset(theme::pal(k.dark)).focus_selected(selected);
    r = if selected { r.child(wash(c, behind)) } else { r.hover(c.hover) };
    r = r.child(el().key("lead").size(space::ICON, space::ICON).center().a11y_hidden().child(lead));
    match state {
        Some(state) => r.child(agent_mark(k, &key, state, MarkSize::Dot).pin(None, Some(space::S2), Some(space::S2), None).a11y_hidden()),
        None => r,
    }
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
    run.key("name").font(font).color(ink).truncate_fade().min_w(0.0)
}

/// `row` as a member of a list whose rows slide to their places when `why` happens (a fold, an agent's state): the box round it moves and fades, what the row itself shows lands at once.
pub fn moving(key: impl std::fmt::Display, row: El, why: Reason) -> El {
    crate::motion::animated(col().key(format!("move-{key}")).w_full().transition(crate::motion::transition(motion::row_fold())).motion(motion::DISCLOSURE).child(crate::motion::instant(row)), why)
}

/// The selected row's wash, under the row's content; `behind` a page it is the lighter one.
fn wash(c: &Colors, behind: bool) -> El {
    el().key("wash").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radius(radius::CONTROL).fill(if behind { c.hover } else { c.pressed }).a11y_hidden()
}

/// A mark as an element: an agent's state, a count or a glyph; nothing for [`Mark::None`]. `key` is where it stands (a state's key is `<key>-<state>`).
pub fn mark_el(k: &Kit, key: &str, mark: Mark, dim: Color) -> Option<El> {
    match mark {
        Mark::None => None,
        Mark::State(state) => Some(agent_mark(k, key, state, MarkSize::Glyph)),
        Mark::Count(words) => Some(text(words).key("count").font(ty::COUNT).color(dim).single_line()),
        Mark::Glyph(glyph, ink) => Some(icon(glyph, space::ICON_ROW).key("glyph").color(ink)),
        Mark::Time(words) => Some(text(words).key("count").font(ty::UI_SMALL_TNUM).color(dim).single_line().w(TIME_W).align(rune::Align::End)),
    }
}

/// The trailing slot: 20 pt (wider for a count), the mark at rest and, where there is one, the action in its place on hover. The action's 24 pt hit box ([`crate::widgets::hit_box`]) is 2 pt wider on each side than the 20 pt it takes in
/// the row, so a slot with an action is 24 wide with a margin of those 2 pt (the row has the padding for it): the row lays out as before and no box is wider than its parent.
fn slot(k: &Kit, key: &str, mark: Mark, dim: Color, mark_key: Option<String>, action: Option<El>) -> El {
    let swaps = matches!(mark, Mark::State(_));
    let shown = mark_el(k, &format!("{key}-mark"), mark, dim).map(|e| match mark_key {
        Some(key) => e.key(key),
        None => e,
    });
    // A state fades into the next one; a count, a glyph or a time is there at once.
    let shown = if swaps { shown.map(swapping) } else { shown };
    let mut slot = row().key("mark").h(space::H_SLOT).center_y().a11y_hidden();
    slot = if action.is_some() {
        slot.min_w(space::HIT).mx((space::H_SLOT - space::HIT) / 2.0).center()
    } else {
        slot.min_w(space::H_SLOT).center()
    };
    if let Some(mark) = shown {
        slot = slot.child(if action.is_some() { motion::conceal(mark) } else { mark });
    }
    if let Some(action) = action {
        slot = slot.child(row().center().key("action").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).child(motion::reveal(action)));
    }
    slot
}

/// What an empty section says under its head, so a head with nothing under it does not look like a load that failed: one `faint` line ("No agents running"), where a head's label starts.
pub fn empty_line(k: &Kit, key: impl rune::IntoMemoKey, words: &str) -> El {
    row().key(key).w_full().h(space::H_CONTROL).pl(space::S6).center_y().child(text(words.to_owned()).font(ty::UI_SMALL).color(tokens::colors(k.dark).faint).single_line())
}

/// A section's head (`Spaces`, `Agents`; a machine's and a status group's are [`Head::sub`]): 28 pt, 16 in, the label in `SECTION`, a count, a disclosure chevron or a status dot, and one action
/// revealed on hover.
pub struct Head {
    key: String,
    label: String,
    count: Option<usize>,
    note: Option<String>,
    folded: Option<bool>,
    sub: bool,
    state: Option<AgentState>,
    action: Option<El>,
    pressable: bool,
    inset: f32,
    lead: Option<&'static rune::Icon>,
}

impl Head {
    pub fn new(key: impl Into<String>, label: impl Into<String>) -> Head {
        Head { key: key.into(), label: label.into(), count: None, note: None, folded: None, sub: false, state: None, action: None, pressable: false, inset: space::S6, lead: None }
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

    /// A caption of the list under it, not a section: a machine's head, a status group's. `UI_SMALL` in `faint`, 24 pt tall (4 less above it), so it reads a step below "Spaces" and "Agents".
    pub fn sub(mut self) -> Head {
        self.sub = true;
        self
    }

    /// Words after the label in the same run, `muted` (a machine that is not connected says so here); they take the count's place.
    pub fn note(mut self, words: impl Into<String>) -> Head {
        self.note = Some(words.into());
        self
    }

    /// An agent's state at the end, 7 pt (the most urgent member of a folded group): its words are the head's tooltip.
    pub fn state(mut self, state: AgentState) -> Head {
        self.state = Some(state);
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

    /// A glyph in the column of the rows' leads, with the label over their names: a head that is a thing of its own (a folder), not a caption.
    pub fn lead(mut self, glyph: &'static rune::Icon) -> Head {
        self.lead = Some(glyph);
        self
    }

    /// The head folds or opens what is under it when pressed: a wash under the pointer and a focus ring.
    pub fn pressable(mut self) -> Head {
        self.pressable = true;
        self
    }

    pub fn build(self, k: &Kit) -> El {
        let c = tokens::colors(k.dark);
        let (ink, font, h) = if self.sub { (c.faint, ty::UI_SMALL, space::H_SMALL) } else { (c.muted, ty::SECTION, space::H_CONTROL) };
        let key = self.key.clone();
        let mut r = row().key(self.key).w_full().h(h).pl(self.inset).pr(space::S2).gap(space::S3).center_y().radius(radius::CONTROL).hover_group_focus();
        if self.pressable {
            r = r.role("button").focusable(true).hover(c.hover).focus_inset(theme::pal(k.dark));
        }
        if let Some(glyph) = self.lead {
            // The rows' gap after their lead is `S4`, the head's own is `S3`.
            r = r.child(el().key("lead").size(space::ICON, space::ICON).mr(space::S4 - space::S3).center().a11y_hidden().child(icon(glyph, space::ICON_ROW).color(c.icon_muted)));
        }
        // The label and the count are one run: the count in the small figures' type.
        let label = match (&self.note, self.count) {
            (Some(note), _) => {
                let words = format!("{} \u{b7} {note}", self.label);
                let from = self.label.len() + 1;
                rich(words.clone(), vec![Span::new(from, words.len()).color(c.muted).weight(ty::UI_SMALL.weight)])
            }
            // A count is `muted`, never `faint` (design system, "Colour").
            (None, Some(n)) => {
                let words = format!("{} {n}", self.label);
                let from = self.label.len() + 1;
                let to = words.len();
                rich(words, vec![Span::new(from, to).color(c.muted).weight(ty::COUNT.weight).size(ty::COUNT.size)])
            }
            (None, None) => text(self.label),
        };
        r = r.child(label.font(font).color(ink).truncate_fade().shrink().min_w(0.0));
        if let Some(folded) = self.folded {
            let turn: &'static rune::Icon = if folded { &ic::CHEVRON_RIGHT } else { &ic::CHEVRON_DOWN };
            let chevron = icon(turn, space::ICON_ROW).key("chevron").color(c.icon_faint).a11y_hidden();
            // Open, it is revealed by the pointer or the keyboard; folded, it stays: it says what is hidden.
            r = r.child(if folded { chevron } else { motion::reveal(chevron) });
        }
        r = r.child(el().grow(1.0));
        if let Some(state) = self.state {
            // In the rows' own slot, so it stands under their marks.
            r = r.child(row().size(space::H_SLOT, space::H_SLOT).center().child(agent_mark(k, &key, state, MarkSize::Dot).a11y_hidden()));
        }
        if let Some(action) = self.action {
            r = r.child(crate::widgets::slot_cell(motion::reveal(action)));
        }
        r
    }
}

#[cfg(test)]
mod tests {
    use super::Standing;

    #[test]
    fn a_requests_status_word_is_the_colour_of_its_dot_and_an_unknown_word_waits() {
        for (word, standing) in [("blocked", Standing::Blocked), ("done", Standing::Done), ("idle", Standing::Open), ("", Standing::Open), ("Blocked", Standing::Open)] {
            assert_eq!(Standing::of(word), standing, "{word:?}");
        }
    }
}
