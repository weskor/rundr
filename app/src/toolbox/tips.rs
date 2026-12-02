//! Tips: a card now and then that says one thing rundr can do, paced as OpenCode's are (`features/tips`, `packages/app/src/tips/queue.ts`; MIT, `THIRD_PARTY_NOTICES.md`).
//!
//! The pacing is a machine of its own ([`step`] over [`Phase`], [`Event`] and [`Effect`]) that knows nothing of the window: it is told the facts at a tick ([`Facts`]) and
//! says what to do ([`Effect`]). At most one card a day (wall clock, from the day the last one was shown or closed); the first after an hour of use (the time the window was
//! shown, counted from the clock, not the time since the first launch); only while the window is shown and the person has not touched it for a few seconds; never while a
//! dialog, a menu or the palette is open (a card on screen goes away when one opens, and comes back when it is closed: it is not handled until it is closed or
//! its button is pressed); each tip once. "Don't show tips" on the card turns the setting off. What was shown and what was handled is `tips.json` in rundr's folder.
//!
//! The clock is injected ([`Clock`]): a test moves time and nothing sleeps. The tick is cheap and runs at most every [`CHECK_MS`]; nothing is drawn unless a card comes or goes.

use super::clock::{Clock, System};
use crate::change::next::host::ToastAct;
use crate::settings;
use crate::state::Rundr;
use opencode_ui::toast::{self, Entry, ToastButton};
use rune::Tx;
use rune_theme_opencode::icons as ic;
use serde::{Deserialize, Serialize};

/// At most one card in this long (a day).
pub const INTERVAL_MS: i64 = 24 * 60 * 60 * 1000;
/// The first card comes after this much use (an hour with the window shown).
pub const FIRST_AFTER_MS: u64 = 60 * 60 * 1000;
/// A card waits for this long without input.
pub const IDLE_MS: u64 = 4_000;
/// How often the tick looks at all.
pub const CHECK_MS: u64 = 2_000;
/// The time of use is written to disk each time this much has gathered (and at quit, and with a card).
const SAVE_EVERY_MS: u64 = 5 * 60 * 1000;
/// A gap between two ticks longer than this was a sleep or a stall, not use.
const MAX_STEP_MS: u64 = 2 * CHECK_MS;

/// The tips, in the order they are given: the order is their priority.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tip {
    Keys,
    SpaceMenu,
    Requests,
    NextChanges,
    Files,
    SearchFiles,
    TermFind,
    AskAgent,
    Themes,
}

pub const TIPS: [Tip; 9] = [Tip::Keys, Tip::SpaceMenu, Tip::Requests, Tip::NextChanges, Tip::Files, Tip::SearchFiles, Tip::TermFind, Tip::AskAgent, Tip::Themes];

/// What the window says that decides whether a tip is of any use now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Env {
    /// The classic Changes view is the chosen one (the Next view's tip is for those who have not tried it).
    pub classic_changes: bool,
}

impl Tip {
    pub fn id(self) -> &'static str {
        match self {
            Tip::Keys => "keys",
            Tip::SpaceMenu => "space-menu",
            Tip::Requests => "requests",
            Tip::NextChanges => "next-changes",
            Tip::Files => "files",
            Tip::SearchFiles => "search-files",
            Tip::TermFind => "terminal-find",
            Tip::AskAgent => "ask-agent",
            Tip::Themes => "themes",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Tip::Keys => "Press ? for keys",
            Tip::SpaceMenu => "Right-click a space",
            Tip::Requests => "Watch requests in Settings",
            Tip::NextChanges => "Try the Next Changes view",
            Tip::Files => "Browse a space's files",
            Tip::SearchFiles => "Search in files",
            Tip::TermFind => "Find in a terminal",
            Tip::AskAgent => "Send notes to the agent",
            Tip::Themes => "47 colour themes",
        }
    }

    /// The words under the title. `key` is a command's key as the window's keymap has it now (nothing where it has none): a tip names the key that is bound, not the one shipped.
    pub fn body(self, key: &dyn Fn(&str) -> Option<String>) -> String {
        let with = |action: &str, then: &str, none: &str| key(action).map_or_else(|| none.to_owned(), |k| format!("{k} {then}"));
        match self {
            Tip::Keys => "Every key rundr answers to, in one list, in the Changes view too. In the Changes view the key is ?; anywhere else it is the Show the keys command in the palette.".to_owned(),
            Tip::SpaceMenu => "Its menu opens the folder in your editor or the Files pane, makes a worktree, renames or closes the space.".to_owned(),
            Tip::Requests => "rundr looks for the pull or merge request of each space's branch and shows it under the space. Turn that off, or have the agent told about it, in Settings.".to_owned(),
            Tip::NextChanges => "OpenCode's review layout, with the walkthrough, a file tree and notes on lines. Switch to it in Settings, under Changes.".to_owned(),
            Tip::Files => "The Files pane shows a space's folder as a tree, with previews of Markdown, pictures and tables, and lets you ask the agent about a line.".to_owned(),
            Tip::SearchFiles => with("files.search", "searches every file of the space: results by file, with the line, case, whole-word and regular-expression switches.", "Searches every file of the space: the palette has Search in files."),
            Tip::TermFind => with("terminal.find", "searches a terminal's screen and everything that scrolled off it.", "The palette has Find in terminal: it searches the screen and everything that scrolled off it."),
            Tip::AskAgent => "In the Changes view, a asks the agent about the lines you are on, and c writes a note on them. The text is typed into its terminal; nothing is sent until you press Enter.".to_owned(),
            Tip::Themes => "OpenCode's themes, each with a light and a dark half. The terminal follows the one you choose.".to_owned(),
        }
    }

    /// The card's one button: its label and the action it runs (a command), if the tip has one.
    pub fn action(self) -> Option<(&'static str, &'static str)> {
        match self {
            Tip::Keys => Some(("Show the keys", "app.help")),
            Tip::SpaceMenu => None,
            Tip::Requests => Some(("Open Settings", "app.settings:requests")),
            Tip::NextChanges => Some(("Open Settings", "app.settings:changes")),
            Tip::Files => Some(("Open files", "files.open")),
            Tip::SearchFiles => Some(("Search", "files.search")),
            Tip::TermFind => None,
            Tip::AskAgent => None,
            Tip::Themes => Some(("Choose a theme", "app.color_theme")),
        }
    }

    fn applies(self, env: &Env) -> bool {
        match self {
            Tip::NextChanges => env.classic_changes,
            _ => true,
        }
    }
}

/// What was shown and what was handled (`tips.json`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct History {
    /// The tip shown last while it is not handled: it is the one shown again, whatever the day.
    pub current: String,
    /// When it was first shown (wall milliseconds).
    pub shown_at: i64,
    /// The ones closed or acted on.
    pub dismissed: Vec<String>,
    pub dismissed_at: i64,
    /// Milliseconds of use (the window shown) so far.
    pub used_ms: u64,
}

impl History {
    fn last(&self) -> i64 {
        self.shown_at.max(self.dismissed_at)
    }

    fn handled(&self, tip: Tip, now: i64) -> History {
        let mut dismissed = self.dismissed.clone();
        if !dismissed.iter().any(|d| d == tip.id()) {
            dismissed.push(tip.id().to_owned());
        }
        History { current: String::new(), dismissed, dismissed_at: now, ..self.clone() }
    }
}

/// The tip to show now, if one is due: the one shown last while it is not handled and still of use, else the first of use once its time has come (an hour of use for the
/// first card, a day since the last one's showing or closing for the others).
pub fn select(history: &History, now: i64, env: &Env) -> Option<Tip> {
    let eligible = |tip: &Tip| !history.dismissed.iter().any(|d| d == tip.id()) && tip.applies(env);
    if let Some(current) = TIPS.iter().find(|t| t.id() == history.current && eligible(t)) {
        return Some(*current);
    }
    let last = history.last();
    if last != 0 && now < last + INTERVAL_MS {
        return None;
    }
    if last == 0 && history.used_ms < FIRST_AFTER_MS {
        return None;
    }
    TIPS.iter().copied().find(eligible)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Idle,
    /// The card `toast` of the stack shows `tip`.
    Showing { tip: Tip, toast: u64 },
}

/// What a tick reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facts {
    pub now: i64,
    /// The "Show tips" setting.
    pub enabled: bool,
    /// The window is shown (visible and active).
    pub shown: bool,
    /// Nothing was typed or pressed for [`IDLE_MS`].
    pub idle: bool,
    /// A dialog, a menu or the palette is open.
    pub dialog: bool,
    pub env: Env,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Tick(Facts),
    /// The card of [`Effect::Show`] is up.
    Opened { tip: Tip, toast: u64 },
    /// A card left the stack, by its cross or its button, or because the machine hid it.
    Closed { toast: u64, now: i64 },
    /// A scene or a test shows `tip` at once, outside the pacing.
    Forced(Tip),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Show the card; `history` is what to write first, when the tip starts its day.
    Show { tip: Tip, history: Option<History> },
    Hide(u64),
    Write(History),
}

/// One step of the pacing: the phase and history change, what to do about it is returned.
pub fn step(phase: &mut Phase, history: &mut History, event: Event) -> Vec<Effect> {
    match event {
        Event::Opened { tip, toast } => {
            *phase = Phase::Showing { tip, toast };
            Vec::new()
        }
        Event::Closed { toast, now } => match *phase {
            Phase::Showing { tip, toast: shown } if shown == toast => {
                *phase = Phase::Idle;
                *history = history.handled(tip, now);
                vec![Effect::Write(history.clone())]
            }
            _ => Vec::new(),
        },
        Event::Forced(tip) => vec![Effect::Show { tip, history: None }],
        Event::Tick(f) => match *phase {
            Phase::Showing { toast, .. } => {
                // Not handled: it goes away while it would be in the way, or while tips are off, and the same one comes back.
                if !f.enabled || !f.shown || f.dialog {
                    *phase = Phase::Idle;
                    vec![Effect::Hide(toast)]
                } else {
                    Vec::new()
                }
            }
            Phase::Idle => {
                if !(f.enabled && f.shown && f.idle && !f.dialog) {
                    return Vec::new();
                }
                let Some(tip) = select(history, f.now, &f.env) else { return Vec::new() };
                let started = (history.current != tip.id()).then(|| History { current: tip.id().to_owned(), shown_at: f.now, ..history.clone() });
                if let Some(h) = &started {
                    *history = h.clone();
                }
                vec![Effect::Show { tip, history: started }]
            }
        },
    }
}

pub struct Tips {
    clock: Box<dyn Clock>,
    /// Read from `tips.json` at the first tick.
    history: Option<History>,
    phase: Phase,
    /// The window is shown (`on_visibility`).
    shown: bool,
    last_mono: Option<u64>,
    next_check: u64,
    unsaved_ms: u64,
}

impl Default for Tips {
    fn default() -> Self {
        Tips::with_clock(Box::new(System::default()))
    }
}

impl Tips {
    pub fn with_clock(clock: Box<dyn Clock>) -> Tips {
        Tips { clock, history: None, phase: Phase::Idle, shown: true, last_mono: None, next_check: 0, unsaved_ms: 0 }
    }

    pub fn set_shown(&mut self, shown: bool) {
        self.shown = shown;
        // A time of hiding is not use.
        self.last_mono = None;
    }

    fn history_mut(&mut self) -> &mut History {
        self.history.get_or_insert_with(|| settings::load_json("tips.json").unwrap_or_default())
    }
}

fn save(h: &History) {
    if let Ok(text) = serde_json::to_string_pretty(h) {
        settings::write_atomic(&settings::file("tips.json"), &text);
    }
}

/// The poll's turn: cheap, and does anything only every [`CHECK_MS`].
pub fn poll(s: &mut Rundr, tx: &mut Tx) -> bool {
    let mono = s.toolbox.tips.clock.mono_ms();
    if mono < s.toolbox.tips.next_check {
        return false;
    }
    s.toolbox.tips.next_check = mono + CHECK_MS;
    tick(s, tx)
}

/// A dialog, a menu, the palette or a panel of the Changes view is open: a card is not shown over it.
fn dialog_open(s: &Rundr) -> bool {
    use opencode_ui::popup::PopupHost;
    s.over_modal() || s.next_menu_open() || s.change_picker.is_open() || s.send.is_some()
}

fn idle() -> bool {
    rune::last_input().is_none_or(|at| at.elapsed().as_millis() as u64 >= IDLE_MS)
}

/// One look at the facts: the time of use counted, a card shown or taken away. True when the stack changed.
pub fn tick(s: &mut Rundr, _tx: &mut Tx) -> bool {
    let (mono, wall) = (s.toolbox.tips.clock.mono_ms(), s.toolbox.tips.clock.wall_ms());
    // The stack tells of a timeout only (`ToastHost::on_closed`), not of a cross, a button or a replacement: a card that is no longer in it was closed.
    if let Phase::Showing { toast, .. } = s.toolbox.tips.phase
        && !s.oc.toast.stack.entries().iter().any(|e| e.id == toast)
    {
        apply(s, Event::Closed { toast, now: wall });
    }
    let shown = s.toolbox.tips.shown && s.window_active;
    let step_ms = s.toolbox.tips.last_mono.replace(mono).map_or(0, |before| mono.saturating_sub(before).min(MAX_STEP_MS));
    if shown && step_ms > 0 {
        s.toolbox.tips.history_mut().used_ms += step_ms;
        s.toolbox.tips.unsaved_ms += step_ms;
    }
    let facts = Facts { now: wall, enabled: s.settings.tips, shown, idle: idle(), dialog: dialog_open(s), env: Env { classic_changes: s.settings.changes_ui == crate::settings::ChangesUi::Classic } };
    let changed = apply(s, Event::Tick(facts));
    if s.toolbox.tips.unsaved_ms >= SAVE_EVERY_MS {
        flush(s);
    }
    changed
}

/// Writes what the time of use has gathered since the last write.
pub fn flush(s: &mut Rundr) {
    if s.toolbox.tips.unsaved_ms > 0
        && let Some(h) = &s.toolbox.tips.history
    {
        save(h);
        s.toolbox.tips.unsaved_ms = 0;
    }
}

/// A card of the stack left it (any way): the machine hears of it.
pub fn closed(s: &mut Rundr, toast: u64) {
    let now = s.toolbox.tips.clock.wall_ms();
    apply(s, Event::Closed { toast, now });
}

/// Shows `tip` now, outside the pacing (a scene, a palette-less test).
pub fn force(s: &mut Rundr, tip: Tip) -> bool {
    apply(s, Event::Forced(tip))
}

/// Steps the machine and carries out what it asks; true when a card came or went.
fn apply(s: &mut Rundr, event: Event) -> bool {
    let t = &mut s.toolbox.tips;
    let mut phase = t.phase;
    // The history is read only when something needs it: a tick, and a card closing.
    let mut history = t.history_mut().clone();
    let effects = step(&mut phase, &mut history, event);
    s.toolbox.tips.phase = phase;
    s.toolbox.tips.history = Some(history);
    let mut changed = false;
    for effect in effects {
        match effect {
            Effect::Show { tip, history } => {
                if let Some(h) = history {
                    save(&h);
                    s.toolbox.tips.unsaved_ms = 0;
                }
                let toast = show(s, tip);
                // The id is the stack's front.
                let mut phase = s.toolbox.tips.phase;
                let mut h = s.toolbox.tips.history.clone().unwrap_or_default();
                step(&mut phase, &mut h, Event::Opened { tip, toast });
                s.toolbox.tips.phase = phase;
                changed = true;
            }
            Effect::Hide(toast) => {
                toast::dismiss_id(s, toast);
                changed = true;
            }
            Effect::Write(h) => {
                save(&h);
                s.toolbox.tips.unsaved_ms = 0;
                changed = true;
            }
        }
    }
    changed
}

/// The card in the stack: persistent (no time), the tip's title and words, its one button if it has one, and "Don't show tips".
fn show(s: &mut Rundr, tip: Tip) -> u64 {
    let keys = |action: &str| s.keymap.label_for(action);
    let mut entry: Entry<ToastAct> = Entry::new(tip.title(), Some(tip.body(&keys)), true);
    entry.icon = Some(&ic::HELP);
    entry.buttons = tip
        .action()
        .map(|(label, action)| ToastButton::primary(label, ToastAct::TipDo { label: label.to_owned(), action: action.to_owned() }).with_key("toast-tip-do"))
        .into_iter()
        .chain([ToastButton::secondary("Don't show tips", ToastAct::TipOff).with_key("toast-tip-off")])
        .collect();
    toast::show(s, entry, None)
}

impl Rundr {
    /// "Don't show tips": the setting goes off (and the card, being closed, is handled).
    pub fn tips_off(&mut self) {
        self.settings.tips = false;
        self.settings_changed();
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod table_tests;
