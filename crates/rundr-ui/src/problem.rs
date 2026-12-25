//! A thing that could not happen ([`Failed`]), a thing that is still happening ([`Waiting`]) and a thing with nothing to show ([`Empty`]): the one composition for a pane, a page or a card that has nothing to show yet
//! (`docs/design-system.md`, "A thing that failed, a thing that waits"). Use it for a terminal that will not start, a boot that fails, a walkthrough with no agent to write it,
//! git that is busy, a change that cannot be read; never lay out a failure by hand, and never centre one in its card. It sits where the empty card ([`crate::empty::card`]) sits: a column
//! at most `W_EMPTY` wide, under the top of what holds it by the smaller of `TOP_EMPTY` (96 pt) and a fifth of its height, and it scrolls when it still does not fit (a terminal pane 200 pt wide).
//!
//! A failure says, top to bottom: a **mark** (`agent_mark` Failed, the 24 pt ringed badge); a **title** in sentence case that says what happened in a person's words ("Couldn't start the terminal");
//! **one sentence** that says what to do ("Try again, or close the pane."); an optional **command** whose running is the fix ([`Failed::command`], a `command_block`); **the buttons**, the one filled
//! button that does the fix ([`Failed::fix`]) and at most one quiet one that always says what it closes ([`Failed::quiet`]); then the **detail**, the raw error in `muted` mono with a copy button (behind
//! "Details" when it is more than a short line). The buttons wrap, and in a column under 240 pt they stack at the full width. A caller cannot pass two filled buttons: `fix` builds the filled one
//! and `quiet` the ghost. The filled button is never "Try again" when trying again cannot help: it names the thing that can ("Choose agent…").
//!
//! A wait says: the working mark (it fades in after `LOADING_DELAY`, so a wait that is over in a quarter of a second shows none), **a line** that says what is happening ("Still starting…"), what
//! happens to what the person does **meanwhile** ("What you type now is kept until it is ready."), and at most one quiet button ("Cancel").

use crate::agent_mark::{AgentState, MarkSize, agent_mark};
use crate::tokens::{self, On, space, ty};
use rune::{Align, El, ScrollSpec, Tx, col, el, row, text};
use rune_kit::Kit;

/// Under this width (the column holding the composition) the buttons stack, each the full width.
const STACK_UNDER: f32 = 240.0;

/// One of the composition's two buttons: its key, its words and its press.
struct Action<H> {
    key: &'static str,
    label: String,
    press: Press<H>,
}

/// What a button's press does.
type Press<H> = Box<dyn Fn(&mut H, &mut Tx)>;

impl<H: 'static> Action<H> {
    fn new(key: &'static str, label: &str, press: impl Fn(&mut H, &mut Tx) + 'static) -> Action<H> {
        Action { key, label: label.to_owned(), press: Box::new(press) }
    }

    /// The filled button.
    fn filled(self, k: &Kit) -> El {
        crate::buttons::text_button(crate::theme::pal(k.dark), self.key, &self.label, true).on_press(self.press)
    }

    /// The quiet button.
    fn ghost(self, k: &Kit) -> El {
        crate::buttons::ghost_button(crate::theme::pal(k.dark), self.key, &self.label).on_press(self.press)
    }
}

/// The place of both compositions: a scrolling column that starts `min(TOP_EMPTY, a fifth of its height)` under the top and holds `children` centred, at most `W_EMPTY` wide. Its own size, as the last frame
/// laid it out, is what the inset and the stacking read (`memo::layout_size`: reactive, so a resize builds it again).
pub fn placed(k: &Kit, key: &str, top: Option<f32>, children: Vec<El>) -> El {
    let [_, h] = rune::memo::layout_size(key).unwrap_or([space::W_EMPTY, space::TOP_EMPTY * 5.0]);
    let top = top.unwrap_or_else(|| space::TOP_EMPTY.min(h * 0.2));
    let column = col().w_full().max_w(space::W_EMPTY).items_center().px(space::S6).gap(space::S6).children(children);
    let viewport = col().key(key.to_owned()).w_full().grow(1.0).min_h(0.0).items_center().justify_start().scroll(ScrollSpec { stick_bottom: false }).child(el().h(top)).child(column).child(el().h(space::S6));
    crate::scrolls::overlay(crate::theme::pal(k.dark), crate::scrolls::Cue::Body, viewport)
}

/// [`placed`] without the viewport: the same column, `top` under what holds it and `S6` over its bottom edge, as tall as its children.
fn hugged(top: f32, children: Vec<El>) -> El {
    col().w_full().max_w(space::W_EMPTY).items_center().px(space::S6).pt(top).pb(space::S6).gap(space::S6).children(children)
}

/// Whether the column `key` is narrower than [`STACK_UNDER`] (less its side padding): the buttons stack.
fn narrow(key: &str) -> bool {
    rune::memo::layout_size(key).is_some_and(|[w, _]| w < STACK_UNDER)
}

/// The title and the sentence under it: centred, the sentence held to four fifths of the column as the empty card's is.
pub(crate) fn words(k: &Kit, title: &str, sentence: &str, on: On) -> El {
    let c = tokens::colors(k.dark);
    col()
        .key("problem-words")
        .w_full()
        .items_center()
        .gap(space::S3)
        .child(text(title.to_owned()).key("problem-title").font(ty::TITLE).color(c.text).wrap().align(Align::Center))
        .child(text(sentence.to_owned()).key("problem-sentence").font(ty::BODY).color(c.dim(on)).wrap().align(Align::Center).max_w(space::W_EMPTY * 0.8))
}

/// The buttons: the filled one that does the fix, then the quiet one; wrapped, or stacked at the full width when the column is `narrow`.
fn buttons(stack: bool, fix: Option<El>, quiet: Option<El>) -> Option<El> {
    if fix.is_none() && quiet.is_none() {
        return None;
    }
    let all = fix.into_iter().chain(quiet);
    Some(if stack { col().key("problem-actions").w_full().gap(space::S3).children(all.map(|b| b.w_full())) } else { row().key("problem-actions").gap(space::S4).center().flex_wrap().children(all) })
}

/// The detail's body: one run of `muted` mono the person can select, wrapped anywhere (a path or an id has no spaces to wrap at), with a copy button at its end.
fn raw<H: 'static>(k: &Kit, key: &str, detail: &str, on: On) -> El {
    let c = tokens::colors(k.dark);
    let body = text(detail.to_owned()).key("problem-detail").font(ty::CODE).color(c.dim(on)).wrap_anywhere().selectable(true).grow(1.0).shrink().min_w(0.0);
    row().key(format!("{key}-detail")).w_full().max_w(space::W_EMPTY * 0.8).gap(space::S3).items_start().child(body).child(crate::command::copy_button::<H>(k, &format!("{key}-detail"), detail))
}

enum Detail {
    /// A short line, shown.
    Shown(String),
    /// A long one, behind a "Details" button the caller makes press.
    Folded { text: String, open: bool, toggle: Box<dyn FnOnce(El) -> El> },
}

/// A failure: `Failed::new("key", "Couldn't start the terminal", "Try again, or close the pane.").fix("retry", "Try again", |s: &mut Rundr, tx| …).quiet("close", "Close pane", …).build(k)`.
pub struct Failed<H> {
    key: String,
    title: String,
    sentence: String,
    command: Option<String>,
    detail: Option<Detail>,
    fix: Option<Action<H>>,
    quiet: Option<Action<H>>,
    on: On,
    top: Option<f32>,
    hug: bool,
}

impl<H: 'static> Failed<H> {
    /// `title`: what happened, in sentence case ("Couldn't start the terminal"). `sentence`: what to do, with a full stop.
    pub fn new(key: &str, title: &str, sentence: &str) -> Failed<H> {
        Failed { key: key.to_owned(), title: title.to_owned(), sentence: sentence.to_owned(), command: None, detail: None, fix: None, quiet: None, on: On::Card, top: None, hug: false }
    }

    /// What the composition sits on, which its sentence, its detail and its command block are drawn for: the plain card by default, [`On::LAYER1`] inside a dialog or a settings group.
    pub fn on(mut self, on: On) -> Failed<H> {
        self.on = on;
        self
    }

    /// In a dialog or a card that is as tall as its content: the column is as tall as what it says, `top` under the top and the dialog's own bottom padding under it, with no scrolling
    /// viewport (which takes what room there is and so has none to give in a card that hugs).
    pub fn hugging(mut self, top: f32) -> Failed<H> {
        (self.top, self.hug) = (Some(top), true);
        self
    }

    /// The command that is the fix (`hc server status`), as a `command_block` with its copy button, under the sentence and over the buttons.
    pub fn command(mut self, command: &str) -> Failed<H> {
        self.command = Some(command.to_owned());
        self
    }

    /// The raw error, when it is one short line (at most about 80 characters): shown, in `muted` mono, with a copy button.
    pub fn detail(mut self, raw: &str) -> Failed<H> {
        self.detail = Some(Detail::Shown(raw.to_owned()));
        self
    }

    /// The raw error, when it is long or has lines: behind a "Details" button. `open` is the caller's state; `toggle` gives the button its press (`|b| b.on_press(…)`).
    pub fn details_behind(mut self, raw: &str, open: bool, toggle: impl FnOnce(El) -> El + 'static) -> Failed<H> {
        self.detail = Some(Detail::Folded { text: raw.to_owned(), open, toggle: Box::new(toggle) });
        self
    }

    /// The one filled button, which does the fix, keyed `key`. Its label names what it does ("Try again", "Choose agent…").
    pub fn fix(mut self, key: &'static str, label: &str, press: impl Fn(&mut H, &mut Tx) + 'static) -> Failed<H> {
        self.fix = Some(Action::new(key, label, press));
        self
    }

    /// The one quiet button, keyed `key`: the way out, and it **always says what it closes** ("Close pane", "Quit"): never a second fix ("Try again" is the filled button's).
    pub fn quiet(mut self, key: &'static str, label: &str, press: impl Fn(&mut H, &mut Tx) + 'static) -> Failed<H> {
        self.quiet = Some(Action::new(key, label, press));
        self
    }

    /// The composition, filling the card, pane or page it is the child of.
    pub fn build(self, k: &Kit) -> El {
        let mut children = vec![agent_mark(k, "problem-mark", AgentState::Failed, MarkSize::Badge), words(k, &self.title, &self.sentence, self.on)];
        if let Some(command) = &self.command {
            children.push(crate::command::command_block::<H>(k, &format!("{}-command", self.key), command, self.on));
        }
        children.extend(buttons(narrow(&self.key), self.fix.map(|a| a.filled(k)), self.quiet.map(|a| a.ghost(k))));
        let on = self.on;
        match self.detail {
            Some(Detail::Shown(text)) => children.push(raw::<H>(k, &self.key, &text, on)),
            Some(Detail::Folded { text, open, toggle }) => {
                children.push(toggle(details_button(k, open, on)));
                if open {
                    children.push(raw::<H>(k, &self.key, &text, on));
                }
            }
            None => {}
        }
        if self.hug { hugged(self.top.unwrap_or_default(), children) } else { placed(k, &self.key, self.top, children) }
    }
}

/// Nothing to show, and nothing wrong: the same column as a failure with no mark (`Empty::new("key", "Nothing ahead of main", "Commit some work and it shows here.").fix("compare", "Compare against…", |s: &mut Rundr, tx| …).build(k)`).
/// The one button is the filled one: where there is a button at all it is the only way forward.
pub struct Empty<H> {
    key: String,
    title: String,
    sentence: String,
    fix: Option<Action<H>>,
}

impl<H: 'static> Empty<H> {
    pub fn new(key: &str, title: &str, sentence: &str) -> Empty<H> {
        Empty { key: key.to_owned(), title: title.to_owned(), sentence: sentence.to_owned(), fix: None }
    }

    /// The one button, filled: what to do next.
    pub fn fix(mut self, key: &'static str, label: &str, press: impl Fn(&mut H, &mut Tx) + 'static) -> Empty<H> {
        self.fix = Some(Action::new(key, label, press));
        self
    }

    pub fn build(self, k: &Kit) -> El {
        let mut children = vec![words(k, &self.title, &self.sentence, On::Card)];
        children.extend(buttons(narrow(&self.key), self.fix.map(|a| a.filled(k)), None));
        placed(k, &self.key, None, children)
    }
}

/// A wait: `Waiting::new("key", "Still starting…").meanwhile("What you type now is kept until it is ready.").quiet("cancel", "Cancel", |s: &mut Rundr, tx| …).build(k)`.
pub struct Waiting<H> {
    key: String,
    line: String,
    meanwhile: Option<String>,
    quiet: Option<Action<H>>,
    on: On,
    top: Option<f32>,
    hug: bool,
}

impl<H: 'static> Waiting<H> {
    /// `line`: what is happening, in progress form with the one ellipsis character.
    pub fn new(key: &str, line: &str) -> Waiting<H> {
        Waiting { key: key.to_owned(), line: line.to_owned(), meanwhile: None, quiet: None, on: On::Card, top: None, hug: false }
    }

    /// What the composition sits on ([`Failed::on`]).
    pub fn on(mut self, on: On) -> Waiting<H> {
        self.on = on;
        self
    }

    /// In a card that is as tall as its content ([`Failed::hugging`]).
    pub fn hugging(mut self, top: f32) -> Waiting<H> {
        (self.top, self.hug) = (Some(top), true);
        self
    }

    /// What happens to what the person does while it waits.
    pub fn meanwhile(mut self, sentence: &str) -> Waiting<H> {
        self.meanwhile = Some(sentence.to_owned());
        self
    }

    /// The one quiet button, keyed `key`: "Cancel".
    pub fn quiet(mut self, key: &'static str, label: &str, press: impl Fn(&mut H, &mut Tx) + 'static) -> Waiting<H> {
        self.quiet = Some(Action::new(key, label, press));
        self
    }

    /// The composition, filling the card, pane or page it is the child of.
    pub fn build(self, k: &Kit) -> El {
        let c = tokens::colors(k.dark);
        let mut said = col().key("problem-words").w_full().items_center().gap(space::S3).child(text(self.line).key("problem-title").font(ty::TITLE).color(c.text).wrap().align(Align::Center));
        if let Some(meanwhile) = self.meanwhile {
            said = said.child(text(meanwhile).key("problem-sentence").font(ty::BODY).color(c.dim(self.on)).wrap().align(Align::Center).max_w(space::W_EMPTY * 0.8));
        }
        let ring = crate::motion::loading(agent_mark(k, "problem-busy", AgentState::Working, MarkSize::Badge)).key("problem-busy");
        let mut children = vec![ring, said];
        children.extend(buttons(narrow(&self.key), None, self.quiet.map(|a| a.ghost(k))));
        if self.hug { hugged(self.top.unwrap_or_default(), children) } else { placed(k, &self.key, self.top, children) }
    }
}

/// The "Details" toggle: a 24 pt ghost text action with its chevron turned by `open`. The caller adds the press.
fn details_button(k: &Kit, open: bool, on: On) -> El {
    use rune_theme_opencode::icons as ic;
    let c = tokens::colors(k.dark);
    let chevron: &'static rune::Icon = if open { &ic::CHEVRON_DOWN } else { &ic::CHEVRON_RIGHT };
    crate::buttons::leaves_keys(
        row()
            .key("problem-details-toggle")
            .h(space::H_SMALL)
            .px(space::S3)
            .gap(space::S1)
            .radius(tokens::radius::SMALL)
            .center_y()
            .hover(c.hover)
            .role("button")
            .expanded(open)
            .label("Details")
            .child(text("Details").font(ty::UI_MED).color(c.dim(on)).single_line())
            .child(rune::icon(chevron, space::ICON).color(c.icon_muted).a11y_hidden()),
    )
}
