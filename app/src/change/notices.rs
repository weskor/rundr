//! The notices of a Change view: what is true of the view that the person may want to act on, as chips at the right of the sub-bar (never as bands
//! of their own, which cost the code 32 pt each and sat as stacked greys under the header).
//!
//! | notice | chip | style | popover |
//! |---|---|---|---|
//! | the branch has newer commits ([`rundr_feature_review::refresh`]) | `Newer commits` | caveat | the sentence and `Refresh` |
//! | the walkthrough was written for another range or other instructions ([`super::stale`]) | `Walkthrough out of date`, `Instructions changed` | caveat | the figures and `Regenerate walkthrough` |
//! | the disk moved on under a note or a selection ([`rundr_feature_review::uncommitted`]) | `Changed on disk` | caveat | the sentence and `Refresh` |
//! | the request merges into another branch than the view compares with ([`super::request`]) | `merges into develop` | neutral | the sentence |
//!
//! Each chip opens the one popover (`popover::anchored` pieces of the kit: `Popover`, with the modal that takes Escape and an outside press), which lists every
//! notice with its button, so the chips are summaries and the popover is where things are done. `space r` opens it. Two notices show as two chips; where the
//! sub-bar has no room for them whole ([`room`]) they are one chip, `2 notices`, and the popover lists them all the same. Nothing here refreshes or starts a run by
//! itself: `Refresh` is the ordinary `change.refresh` / `change.reload`, and `Regenerate walkthrough` is `change.generate`, which asks before it replaces a walkthrough;
//! no key starts it (the button is out of the keyboard's reach, as the strip's was, and the palette has the command).

use rundr_ui::{buttons::leaves_keys, tokens::border};
use rundr_ui::layout::{self, control, space};
use super::ChangeView;
use rundr_change::Mode;
use crate::state::Rundr;
use rundr_change::notices::popover;
use rune::{Cursor, El, Tx, col, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit};
use rune_theme_opencode::icons as ic;
use serde_json::Value;

/// The popover's key; its trigger (the group of chips) is `change-notices-trigger`.
pub const POPOVER: &str = "change-notices";
/// The one chip that stands for several (`2 notices`).
pub const COLLAPSED: &str = "change-notices-chip";
/// The group of chips, in the sub-bar.
pub const CHIPS: &str = "change-notices-chips";
/// The chips by notice, and the buttons of the popover.
pub const NEWER: &str = "change-newer";
pub const STALE: &str = "change-stale";
pub const DISK: &str = "change-worktree-stale";
pub const TARGET: &str = "change-target";
pub const REFRESH: &str = "change-refresh";
pub const RELOAD: &str = "change-reload";

const CHIP_H: f32 = control::SMALL;
const CHIP_PX: f32 = space::SM;
/// The warning glyph or the spinner at the start of a chip, and the gap after it.
const LEAD_W: f32 = layout::icon::SMALL;
const LEAD_GAP: f32 = space::XS;
/// The gap between chips.
const GAP: f32 = space::XS;
/// What a notice is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Newer,
    Walkthrough,
    Disk,
    Target,
}

/// The button of a notice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// `change.refresh`: take the repository's newer range.
    Refresh,
    /// `change.reload`: read the files on disk again now.
    Reload,
    /// `change.generate`: the Regenerate walkthrough dialog (it asks first).
    Regenerate,
}

impl Action {
    fn label(self) -> &'static str {
        match self {
            Action::Refresh | Action::Reload => "Refresh",
            Action::Regenerate => "Regenerate walkthrough",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Action::Refresh => REFRESH,
            Action::Reload => RELOAD,
            Action::Regenerate => rundr_feature_walkthrough::stale::REWRITE,
        }
    }

    fn command(self) -> &'static str {
        match self {
            Action::Refresh => "change.refresh",
            Action::Reload => "change.reload",
            Action::Regenerate => "change.generate",
        }
    }
}

/// One notice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub kind: Kind,
    /// The chip's key.
    pub key: &'static str,
    /// The chip's words (`Newer commits`).
    pub chip: String,
    /// The popover's heading for it.
    pub title: String,
    /// The popover's paragraphs.
    pub detail: Vec<String>,
    /// A caveat (the warning glyph) or neutral.
    pub caveat: bool,
    pub action: Option<Action>,
    /// The action is running (a refresh): the chip has a spinner and the popover says so instead of the button.
    pub busy: bool,
}

/// The notices of `v`, the view of `space`, in the order the chips stand: newer commits, the walkthrough, the disk, the request's target.
pub fn list(s: &Rundr, v: &ChangeView, space: &str) -> Vec<Notice> {
    let mut out = Vec::new();
    if !v.ready_to_read() {
        return out;
    }
    if let Some((detail, busy)) = rundr_feature_review::refresh::notice(v.all_ref()) {
        let chip = if busy { "Refreshing\u{2026}" } else { "Newer commits" };
        out.push(Notice { kind: Kind::Newer, key: NEWER, chip: chip.to_owned(), title: "Newer commits available".to_owned(), detail: vec![detail], caveat: true, action: (!busy).then_some(Action::Refresh), busy });
    }
    // The Walkthrough says it in the step list (a 32 pt row), not in a chip.
    if v.on_range()
        && v.mode != Mode::Walkthrough
        && let Some((chip, detail)) = rundr_feature_walkthrough::stale::notice(v, rundr_feature_walkthrough::instructions::changed(v, s))
    {
        let running = v.lesson.generation.running();
        out.push(Notice { kind: Kind::Walkthrough, key: STALE, chip: chip.to_owned(), title: chip.to_owned(), detail, caveat: true, action: (!running).then_some(Action::Regenerate), busy: false });
    }
    if let Some(detail) = rundr_feature_review::uncommitted::notice(v) {
        out.push(Notice { kind: Kind::Disk, key: DISK, chip: "Changed on disk".to_owned(), title: "Changed on disk".to_owned(), detail: vec![detail.to_owned()], caveat: true, action: Some(Action::Reload), busy: false });
    }
    // Review is where "vs origin/main" is said: the notice stands next to it.
    if v.mode == Mode::Review
        && v.on_range()
        && let Some((chip, detail)) = super::request::target_words(s, space, v.subject.change.as_ref().and_then(|c| c.against.as_deref()))
    {
        out.push(Notice { kind: Kind::Target, key: TARGET, chip: chip.clone(), title: capital(&chip), detail: vec![detail], caveat: false, action: None, busy: false });
    }
    out
}

fn capital(words: &str) -> String {
    let mut chars = words.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// How wide a chip with `words` is, with a glyph or a spinner at its start or not.
fn chip_w(k: &Kit, words: &str, lead: bool) -> f32 {
    let w = rune::text::measure(words, &[], k.ty.text_xsmall, None).0.ceil();
    2.0 * CHIP_PX + w + if lead { LEAD_W + LEAD_GAP } else { 0.0 }
}

/// The words of the one chip that stands for several.
pub fn collapsed_words(n: usize) -> String {
    format!("{n} notices")
}

/// How wide the notices are as chips of their own, side by side.
pub fn whole_w(k: &Kit, notices: &[Notice]) -> f32 {
    notices.iter().map(|n| chip_w(k, &n.chip, n.caveat || n.busy)).sum::<f32>() + GAP * notices.len().saturating_sub(1) as f32
}

/// Whether the notices are chips of their own (`false`: one `N notices` chip) in a sub-bar that leaves them `room` points. One notice is never
/// collapsed (a `1 notice` chip would say less than the notice does).
pub fn separate(k: &Kit, notices: &[Notice], room: f32) -> bool {
    if notices.len() <= 1 {
        return true;
    }
    let whole: f32 = notices.iter().map(|n| chip_w(k, &n.chip, n.caveat || n.busy)).sum::<f32>() + GAP * (notices.len() - 1) as f32;
    whole <= room
}

fn chip(k: &Kit, key: &str, words: &str, lead: Lead, caveat: bool) -> El {
    let c = &k.c;
    let mut drawn = row().h(CHIP_H).px(CHIP_PX).gap(LEAD_GAP).center_y();
    drawn = match lead {
        Lead::None => drawn,
        Lead::Warn => drawn.child(icon(&ic::CIRCLE_EXCLAMATION, LEAD_W).color(c.warning.icon).key("lead").a11y_hidden()),
        Lead::Busy => drawn.child(rundr_ui::widgets::spinner(k, LEAD_W).key("lead")),
    };
    let color = if caveat { c.text_base } else { c.text_muted };
    let drawn = if words.is_empty() { drawn } else { drawn.child(text(words.to_owned()).font(k.ty.text_xsmall).color(color).single_line().key(format!("{key}-text")).a11y_hidden()) };
    // 20 pt drawn, 24 pt to hit (`widgets::hit_box`).
    let r = rundr_ui::widgets::hit_box(drawn, None, CHIP_H, c.hover, c.pressed, k.radius.sm)
        .key(key.to_owned())
        .cursor(Cursor::Pointer)
        .role("button")
        .label(if words.is_empty() { "Notices".to_owned() } else { format!("{words}: details") })
        .on_press(|s: &mut Rundr| s.change_notices_open_act());
    leaves_keys(rundr_ui::widgets::help_keys(rundr_ui::widgets::tip(r, "Notices"), ["space", "r"]))
}

#[derive(Clone, Copy)]
enum Lead {
    None,
    Warn,
    Busy,
}

/// The chips (or the one chip that stands for them): one per notice where `room` has the room for them whole, else the one that says how many there are, else (a panel with
/// room for neither) the warning mark alone, whose tooltip and popover say what the notices are: a chip is never cut mid-word.
pub(super) fn chips(k: &Kit, notices: &[Notice], room: f32) -> El {
    let mut chips = row().key(CHIPS).gap(GAP).center_y();
    let warn = notices.iter().any(|n| n.caveat);
    let one = collapsed_words(notices.len());
    if separate(k, notices, room) && (notices.len() > 1 || chip_w(k, &notices[0].chip, warn || notices[0].busy) <= room) {
        for n in notices {
            let lead = if n.busy { Lead::Busy } else if n.caveat { Lead::Warn } else { Lead::None };
            chips = chips.child(chip(k, n.key, &n.chip, lead, n.caveat));
        }
    } else if notices.len() > 1 && chip_w(k, &one, warn) <= room {
        chips = chips.child(chip(k, COLLAPSED, &one, if warn { Lead::Warn } else { Lead::None }, true));
    } else {
        chips = chips.child(chip(k, COLLAPSED, "", Lead::Warn, true));
    }
    chips
}

/// The popover's body: each notice's heading, its paragraphs and its button, a hairline between notices.
pub(super) fn body(k: &Kit, notices: &[Notice]) -> El {
    let c = &k.c;
    let mut list = col().key("change-notices-list").w_full().gap(space::MD);
    for (i, n) in notices.iter().enumerate() {
        if i > 0 {
            list = list.child(border::rule_h(c.border_muted).key(format!("divider-{i}")));
        }
        let mut one = col().key(format!("notice-{}", n.key)).w_full().gap(space::SM);
        one = one.child(text(n.title.clone()).font(k.ty.small_medium).color(c.text_base).key("title").wrap());
        for (p, paragraph) in n.detail.iter().enumerate() {
            one = one.child(text(paragraph.clone()).font(k.ty.small).color(c.text_muted).key(format!("detail-{p}")).wrap());
        }
        if rundr_ui::loading::held(&format!("notice-busy-{}", n.key), n.busy) || n.busy {
            one = one.child(rundr_ui::motion::loading(row().key("busy").gap(space::SM).center_y().child(rundr_ui::widgets::spinner(k, LEAD_W)).child(text("Refreshing\u{2026}").font(k.ty.small).color(c.text_muted).single_line())));
        }
        if let Some(action) = n.action {
            let button = Button::new(action.label())
                .variant(ButtonVariant::Neutral)
                .control_size(ControlSize::Small)
                .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| {
                    // The popover goes first: Regenerate opens a dialog of its own over the view, and Refresh shows its progress in the chip.
                    s.change_notices_close();
                    s.run(action.command(), Value::Null, tx)
                })
                .build(k)
                .key(action.key());
            // Regenerate is a button and the palette's command, never a key: it stays out of the keyboard's reach as the strip's button did.
            let button = if action == Action::Regenerate { leaves_keys(button) } else { button };
            one = one.child(row().key("actions").child(button));
        }
        list = list.child(one);
    }
    list
}

impl Rundr {
    /// Takes `event` into the popover's machine; true when what is drawn changed.
    fn change_notices_event(&mut self, event: popover::Event) -> bool {
        !popover::step(&mut self.changes.notices, event).is_empty()
    }

    /// Closes the popover (a no-op where it is closed).
    pub fn change_notices_close(&mut self) {
        self.change_notices_event(popover::Event::Close);
    }

    /// `space r` and the chips: the popover opens where the front view has notices, and closes where it is open. Nothing starts: its buttons do.
    pub fn change_notices_open_act(&mut self) {
        if self.change_notices_showing() {
            self.change_notices_close();
        } else if let Some(id) = self.change_front().map(str::to_owned)
            && self.changes.get(&id).is_some_and(|v| !list(self, v, &id).is_empty())
        {
            self.change_notices_event(popover::Event::Open { space: id });
        }
    }

    /// What the poll tells the popover: which view is in front and whether it has notices. An open popover whose notices are gone closes there and then.
    pub fn change_notices_seen(&mut self) -> bool {
        if !self.changes.notices.is_open() {
            return false;
        }
        let front = self.change_front().map(str::to_owned);
        let any = front.as_ref().and_then(|id| self.changes.get(id).map(|v| !list(self, v, id).is_empty())).unwrap_or(false);
        self.change_notices_event(popover::Event::Seen { front, any })
    }

    /// Whether the notices popover is open over the front view (it is open for it and the view still has notices).
    pub fn change_notices_showing(&self) -> bool {
        self.change_front().is_some_and(|id| self.changes.notices.is_open_for(id) && self.changes.get(id).is_some_and(|v| !list(self, v, id).is_empty()))
    }
}
