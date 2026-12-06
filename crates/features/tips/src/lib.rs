//! Tips: a card now and then that says one thing rundr can do, paced as OpenCode's are (`features/tips`, `packages/app/src/tips/queue.ts`; MIT, `THIRD_PARTY_NOTICES.md`).
//!
//! The pacing is a machine of its own ([`step`] over [`Phase`], [`Event`] and [`Effect`]) that knows nothing of the window: it is told the facts at a tick ([`Facts`]) and
//! says what to do ([`Effect`]). At most one card a day (wall clock, from the day the last one was shown or closed); the first after an hour of use (the time the window was
//! shown, counted from the clock, not the time since the first launch); only while the window is shown and the person has not touched it for a few seconds; never while a
//! dialog, a menu or the palette is open (a card on screen goes away when one opens, and comes back when it is closed: it is not handled until it is closed or
//! its button is pressed); each tip once. "Don't show tips" on the card turns the setting off. What was shown and what was handled is `tips.json` in rundr's folder.
//!
//! The window implements [`TipsHost`] and calls [`register`] once; nothing here names its state.
//!
//! The clock is injected ([`Clock`]): a test moves time and nothing sleeps. The tick is cheap and runs at most every [`CHECK_MS`]; nothing is drawn unless a card comes or goes.

#![forbid(unsafe_code)]

use rundr_kernel::clock::{Clock, System};
use rundr_kernel::host::SceneHost;
use rundr_kernel::registry::Area;
use rundr_ui::story::{Registry, Story};
use rundr_settings::SettingsHost;
use rune::Tx;
use serde::{Deserialize, Serialize};

mod poses;
pub mod scenes;
#[cfg(test)]
mod table_tests;

/// What this feature asks of the window, besides the settings ([`SettingsHost`]: the "Show tips" setting, the keys a card names).
pub trait TipsHost: SettingsHost {
    /// The pacing's state, which the window owns.
    fn tips(&self) -> &Tips;

    fn tips_mut(&mut self) -> &mut Tips;

    /// Whether the window is the one the person is at (active).
    fn window_active(&self) -> bool;

    /// A dialog, a menu, the palette or a panel of the Changes view is open: a card is not shown over it.
    fn dialog_open(&self) -> bool;

    /// Whether the card `id` is still in the window's stack (the stack tells of a timeout only, not of a cross, a button or a replacement).
    fn card_is_up(&self, id: u64) -> bool;

    /// Puts the card in the window's stack and says which it is: persistent, with the tip's one button if it has one, and "Don't show tips".
    fn show_card(&mut self, card: &Card) -> u64;

    /// Takes the card `id` out of the stack.
    fn hide_card(&mut self, id: u64);
}

/// What a card says.
pub struct Card {
    pub title: &'static str,
    pub body: String,
    /// The card's one button: its label and the action it runs (a command).
    pub action: Option<(&'static str, &'static str)>,
    /// The key the tip teaches, as caps (what the keymap binds the tip's command to now; none where it has none): the card shows them under its words, never in them.
    pub keys: Vec<String>,
}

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
    Regions,
    SpaceMenu,
    Requests,
    Files,
    SearchFiles,
    TermFind,
    AskAgent,
    Themes,
}

pub const TIPS: [Tip; 9] = [Tip::Keys, Tip::Regions, Tip::SpaceMenu, Tip::Requests, Tip::Files, Tip::SearchFiles, Tip::TermFind, Tip::AskAgent, Tip::Themes];

impl Tip {
    pub fn id(self) -> &'static str {
        match self {
            Tip::Keys => "keys",
            Tip::Regions => "regions",
            Tip::SpaceMenu => "space-menu",
            Tip::Requests => "requests",
            Tip::Files => "files",
            Tip::SearchFiles => "search-files",
            Tip::TermFind => "terminal-find",
            Tip::AskAgent => "ask-agent",
            Tip::Themes => "themes",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Tip::Keys => "Every key in one list",
            Tip::Regions => "Reach the window by keyboard",
            Tip::SpaceMenu => "Right-click a space",
            Tip::Requests => "Watch requests in Settings",
            Tip::Files => "Browse a space's files",
            Tip::SearchFiles => "Search in files",
            Tip::TermFind => "Find in a terminal",
            Tip::AskAgent => "Send notes to the agent",
            Tip::Themes => "47 colour themes",
        }
    }

    /// The words under the title: never a key written as text (the keys are [`Tip::key_command`]'s, shown as caps by the card).
    pub fn body(self) -> String {
        match self {
            Tip::Keys => "Every key rundr answers to: in the Changes view, the palette elsewhere.".to_owned(),
            Tip::Regions => "Move between the sidebar, the tabs, the pane headers and the panel, then the arrows; Escape goes back to the terminal.".to_owned(),
            Tip::SpaceMenu => "Open its folder, make a worktree, rename or close it.".to_owned(),
            Tip::Requests => "rundr shows the request of each space's branch under the space.".to_owned(),
            Tip::Files => "A space's folder as a tree, with previews of Markdown, pictures and tables.".to_owned(),
            Tip::SearchFiles => "Search every file of the space, grouped by file.".to_owned(),
            Tip::TermFind => "Search a terminal's screen and what scrolled off it.".to_owned(),
            Tip::AskAgent => "In the Changes view, ask about the lines you are on or write a note on them.".to_owned(),
            Tip::Themes => "Each has a light and a dark half; the terminal follows.".to_owned(),
        }
    }

    /// The command whose key the tip teaches, if it teaches one: its caps are on the card.
    pub fn key_command(self) -> Option<&'static str> {
        match self {
            Tip::Keys => Some("app.help"),
            Tip::Regions => Some("focus.next_region"),
            Tip::SearchFiles => Some("files.search"),
            Tip::TermFind => Some("terminal.find"),
            _ => None,
        }
    }

    /// The card's one button: its label and the action it runs (a command), if the tip has one.
    pub fn action(self) -> Option<(&'static str, &'static str)> {
        match self {
            Tip::Keys => Some(("Keyboard shortcuts", "app.help")),
            Tip::Regions => None,
            Tip::SpaceMenu => None,
            Tip::Requests => Some(("Open Settings", "app.settings:requests")),
            Tip::Files => Some(("Open files", "files.open")),
            Tip::SearchFiles => Some(("Search", "files.search")),
            Tip::TermFind => None,
            Tip::AskAgent => None,
            Tip::Themes => Some(("Choose a theme", "app.color_theme")),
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
pub fn select(history: &History, now: i64) -> Option<Tip> {
    let eligible = |tip: &Tip| !history.dismissed.iter().any(|d| d == tip.id());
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
                let Some(tip) = select(history, f.now) else { return Vec::new() };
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
        self.history.get_or_insert_with(|| rundr_settings::load_json("tips.json").unwrap_or_default())
    }
}

fn save(h: &History) {
    if let Ok(text) = serde_json::to_string_pretty(h) {
        rundr_settings::write_atomic(&rundr_settings::file("tips.json"), &text);
    }
}

/// The poll's turn: cheap, and does anything only every [`CHECK_MS`].
pub fn poll(s: &mut dyn TipsHost, tx: &mut Tx) -> bool {
    let mono = s.tips().clock.mono_ms();
    if mono < s.tips().next_check {
        return false;
    }
    s.tips_mut().next_check = mono + CHECK_MS;
    tick(s, tx)
}

fn idle() -> bool {
    rune::last_input().is_none_or(|at| at.elapsed().as_millis() as u64 >= IDLE_MS)
}

/// One look at the facts: the time of use counted, a card shown or taken away. True when the stack changed.
pub fn tick(s: &mut dyn TipsHost, _tx: &mut Tx) -> bool {
    let (mono, wall) = (s.tips().clock.mono_ms(), s.tips().clock.wall_ms());
    // The stack tells of a timeout only (`ToastHost::on_closed`), not of a cross, a button or a replacement: a card that is no longer in it was closed.
    if let Phase::Showing { toast, .. } = s.tips().phase
        && !s.card_is_up(toast)
    {
        apply(s, Event::Closed { toast, now: wall });
    }
    let shown = s.tips().shown && s.window_active();
    let step_ms = s.tips_mut().last_mono.replace(mono).map_or(0, |before| mono.saturating_sub(before).min(MAX_STEP_MS));
    if shown && step_ms > 0 {
        s.tips_mut().history_mut().used_ms += step_ms;
        s.tips_mut().unsaved_ms += step_ms;
    }
    let facts = Facts { now: wall, enabled: s.settings().tips, shown, idle: idle(), dialog: s.dialog_open() };
    let changed = apply(s, Event::Tick(facts));
    if s.tips().unsaved_ms >= SAVE_EVERY_MS {
        flush(s);
    }
    changed
}

/// Writes what the time of use has gathered since the last write.
pub fn flush(s: &mut dyn TipsHost) {
    if s.tips().unsaved_ms > 0
        && let Some(h) = &s.tips().history
    {
        save(h);
        s.tips_mut().unsaved_ms = 0;
    }
}

/// A card of the stack left it (any way): the machine hears of it.
pub fn closed(s: &mut dyn TipsHost, toast: u64) {
    let now = s.tips().clock.wall_ms();
    apply(s, Event::Closed { toast, now });
}

/// Shows `tip` now, outside the pacing (a scene, a palette-less test).
pub fn force(s: &mut dyn TipsHost, tip: Tip) -> bool {
    apply(s, Event::Forced(tip))
}

/// Steps the machine and carries out what it asks; true when a card came or went.
fn apply(s: &mut dyn TipsHost, event: Event) -> bool {
    let t = s.tips_mut();
    let mut phase = t.phase;
    // The history is read only when something needs it: a tick, and a card closing.
    let mut history = t.history_mut().clone();
    let effects = step(&mut phase, &mut history, event);
    s.tips_mut().phase = phase;
    s.tips_mut().history = Some(history);
    let mut changed = false;
    for effect in effects {
        match effect {
            Effect::Show { tip, history } => {
                if let Some(h) = history {
                    save(&h);
                    s.tips_mut().unsaved_ms = 0;
                }
                let toast = show(s, tip);
                // The id is the stack's front.
                let mut phase = s.tips().phase;
                let mut h = s.tips().history.clone().unwrap_or_default();
                step(&mut phase, &mut h, Event::Opened { tip, toast });
                s.tips_mut().phase = phase;
                changed = true;
            }
            Effect::Hide(toast) => {
                s.hide_card(toast);
                changed = true;
            }
            Effect::Write(h) => {
                save(&h);
                s.tips_mut().unsaved_ms = 0;
                changed = true;
            }
        }
    }
    changed
}

/// The card in the stack: the tip's title and words, and the key that is bound now as caps.
fn show(s: &mut dyn TipsHost, tip: Tip) -> u64 {
    let keys = tip.key_command().and_then(|action| s.keymap().caps_for(action)).unwrap_or_default();
    s.show_card(&Card { title: tip.title(), body: tip.body(), action: tip.action(), keys })
}

/// "Don't show tips": the setting goes off (and the card, being closed, is handled).
pub fn off(s: &mut dyn TipsHost) {
    s.settings_mut().tips = false;
    s.settings_changed();
}

/// Lists the feature's scenes, its story and its area in the window's tables (the feature has no command: the setting is "Show tips").
pub fn register<H: TipsHost + SceneHost + 'static>(r: &mut Registry<H>) {
    r.poses_from(poses::POSES);
    r.scene("tools-tip", scenes::tip::<H>);
    r.scene("tools-tip-plain", scenes::tip_plain::<H>);
    r.scene("tools-tip-long", scenes::tip_long::<H>);
    r.story(Story::new("tip-card", "Tips", "A tip card: one thing rundr can do, its button and \u{201c}Don\u{2019}t show tips\u{201d}", scenes::tip_card::<H>).setup(scenes::show_tip::<H>));
    r.area(Area { name: "tips", about: "the tip card: one thing rundr can do, its button and \u{201c}Don\u{2019}t show tips\u{201d}", paths: &["crates/features/tips/"], scenes: &["tools-tip*"], stories: &["Tips"] });
}
