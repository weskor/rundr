//! The Automations page of the main window, in OpenCode's anatomy (`packages/app/src/automations/`, and the Rune rewrite's `surfaces/automations/`): a header with the title, a search field and
//! "New automation"; the list of every automation (Global, then each workspace's own) on the left with its status dot, its words and its last and next time; the inspector on the right (the
//! title with its status and trigger, the Action, Arguments, Last output, the history, the quiet footer). rundr adds what OpenCode leaves to agents: the editor (an automation made by hand, with
//! the trigger builder, simple conditions, the script and a Test panel that never sends), the per-workspace layer (a switch and "Customise for this workspace"), and the history.
//!
//! The page is a page of the main window like Settings (`settings_page`): it opens from the sidebar's Automations row, the palette, a space's menu and the Changes Overview's `⋯` menu, and
//! Escape or any tab or space returns. What it is doing is one machine ([`mode`]); the form is a [`draft::Draft`]; what it lists is read from the engine each frame ([`model`]); the
//! messages held for the person (Hold for me) are the engine's ([`rundr_automations::held`]); the page lists them on the rows of the automations that made them.

#![forbid(unsafe_code)]

pub mod actions;
pub mod ask;
pub mod calls;
pub mod describe;
pub mod dialogs;
pub mod draft;
pub mod editor;
pub mod failed;
pub mod history;
pub mod list;
pub mod mode;
pub mod model;
pub mod notice;
pub mod parts;
pub mod start;
pub mod stories;
pub mod detail;
pub mod testpanel;
pub mod trace;
pub mod trial;
pub mod view;
pub mod words;

pub use actions::*;

#[cfg(test)]
mod ask_tests;
#[cfg(test)]
mod calls_tests;
#[cfg(test)]
mod describe_tests;
#[cfg(test)]
mod draft_tests;
#[cfg(test)]
mod mode_tests;
#[cfg(test)]
mod notice_tests;
#[cfg(test)]
mod start_tests;

use std::collections::{HashMap, HashSet};

use rundr_automations::model::{Event, Ms};
use rundr_automations::preview::Preview;
use opencode_ui::popup::{Menu, PopupHost};
use rundr_automations::client::Client;
use rundr_automations::engine::Command;
use rundr_settings::SettingsHost;
use rundr_ui::dialog::DialogHost;
use rundr_ui::window::Commands;
use rune::{TextEdit, Tx};

/// What a menu's pick does once a row is chosen (or the menu closed).
pub type Pick = Box<dyn FnOnce(&mut dyn AutosHost, Option<&str>, &mut Tx)>;

/// What a later turn of the window does: the window's thread runs it.
pub type Later = Box<dyn FnOnce(&mut dyn AutosHost, &mut Tx) + Send>;

/// The agents of a space and the way to write to one, for what the page asks an agent to do (make an automation, look at a failing one). It is the person's own send, as "Ask the agent" is.
pub trait AgentAsk {
    /// The agents of `space`, the most recently focused first.
    fn agents_of(&self, space: &str) -> Vec<rundr_automations::ask::Agent>;

    /// Sends `text` to `agent` (when it is idle, if it works now); with none, copies it and says so.
    fn tell_agent(&mut self, space: &str, agent: Option<&rundr_automations::ask::Agent>, text: String, tx: &mut Tx);
}

/// What the page asks of the window: its own state, the engine the window drives, the loop that carries the engine's answers out, the menus, the toast and the few things of
/// the window around it (which space, which terminals are live, what can be started). The window's own command by name (`space.select`, `agent.focus`) is `rundr_ui::window::Commands::run`.
pub trait AutosHost: SettingsHost + DialogHost + Commands + AgentAsk {
    /// The page's state, which the window owns.
    fn autos(&self) -> &Page;

    fn autos_mut(&mut self) -> &mut Page;

    /// The engine as the window has it (a read-only copy of the store and the way to ask for a change), once the window opened it (the page is empty before).
    fn engine(&self) -> Option<&Client>;

    /// Sends `command` to the engine **off the UI thread** (the window's spawn seam) as command `ticket` of the machine `key` ([`calls`]), under the request id `request` (the engine does a command of one id once: "Try again" sends the same one): [`actions::autos_answered`] runs when the answer comes back. An
    /// engine of this process (a scene, a test) answers where it is, before this returns.
    fn engine_send(&mut self, key: &str, ticket: u64, command: Command, request: String);

    /// "Start the engine": starts it in herdr-core (it is not running, or an older build is).
    fn engine_start(&mut self, tx: &mut Tx);

    /// The window's clock in ms (a scene or a test pins it, so the times read the same in every render).
    fn now_ms(&self) -> Ms;

    /// The workspace key the engine has for a space, where it knows it.
    fn workspace_key(&self, space: &str) -> Option<String>;

    /// The ids of the window's spaces.
    fn space_ids(&self) -> Vec<String>;

    /// What the agent in the terminal at `address` is doing, as the sidebar's row names it (`rundr_core::titles::terminal_label`), cut to `cap` characters: how a history line names the tab a message went to.
    /// None when the terminal is in no space.
    fn terminal_label(&self, address: &str, cap: usize) -> Option<String>;

    /// The agents rundr can start, `(key, name)`, the one a fresh-agent automation names first.
    fn startable(&self) -> Vec<(String, String)>;

    /// The space a workspace key is, where one is open.
    fn auto_space(&self, workspace: &str) -> Option<String>;

    /// The terminal a workspace has waiting for a person, if one.
    fn auto_waiting_terminal(&self, workspace: &str) -> Option<String>;


    /// Opens the dialog that edits the messages held for the terminal at `address` of workspace `workspace` (the engine is told they are being edited), if they are what `asked` says (the stamp of what the person was
    /// shown); none: what is held.
    fn held_edit(&mut self, workspace: &str, address: &str, asked: Option<&str>, tx: &mut Tx);

    /// The "What rundr sees in this terminal" panel for the terminal at `address`.
    fn why_open(&mut self, address: &str, tx: &mut Tx);


    /// The Settings page leaves when this page opens (one page is in front).
    fn leave_other_pages(&mut self);

    /// The window is the narrow one (the list and the inspector take turns).
    fn is_narrow(&self) -> bool;

    /// Opens a drawn menu under the element keyed `anchor`; the pick runs when a row is chosen or the menu closes.
    fn show_menu(&mut self, menu: Menu, anchor: &str, tx: &mut Tx, pick: Pick);

    /// Whether the menu under `anchor` is open.
    fn menu_open_at(&self, anchor: &str) -> bool;

    /// Runs `later` on the window's thread, at the next turn.
    fn post(&self, later: Later);
}

/// What the page's views are generic over: the window's state, which the drawn menus of `opencode-ui` also ask for (the host trait itself is a trait object's).
pub trait AutosView: AutosHost + PopupHost + 'static {}

impl<T: AutosHost + PopupHost + 'static> AutosView for T {}

/// What the page shows, of every space or of one: the automations, or what they did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Automations,
    Activity,
}

/// What the form's last check found: the request it makes, or every problem with it; whether the script reads; the next runs of a timer.
#[derive(Clone, Debug, Default)]
pub struct Checked {
    pub problems: Vec<draft::Problem>,
    pub runs: Vec<String>,
    pub valid: bool,
}

/// The Test panel: which sample, and what the last test said. Nothing here sends anything.
#[derive(Clone, Debug, Default)]
pub struct Test {
    pub sample: usize,
    /// "Last real event": the newest event of this automation in the history, with its data.
    pub last_real: Option<Event>,
    pub result: Option<Preview>,
    /// The form as it was when the result was made: a result of an older form is not shown as this one's.
    pub stamp: String,
}

/// What happened while the person was away, counted when the page opens: runs since it was last in front, and messages that wait for them now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Since {
    pub runs: usize,
    pub waiting: usize,
}

/// What the page keeps.
pub struct Page {
    /// The question a script asks, shown in the window's palette, and what the person has typed in its field ([`ask`]).
    pub ask: Option<ask::Ask>,
    pub ask_edit: TextEdit,
    /// The questions this window answered or cancelled that the engine still lists (live.json is a moment behind): not shown again, dropped once they leave the list ([`ask::sync`]).
    pub answered: HashSet<String>,
    /// The questions this window has already shown or told of: one is told of once, and a hidden one is told of again ([`ask::hide`]).
    pub noticed: HashSet<String>,
    /// The run a person started in this window last, `(automation id, when)`: its question may open at once, because they wait for it ([`ask::WAITED_FOR`]).
    pub started: Option<(String, Ms)>,
    /// When the page was last in front, in ms (the window keeps it in `ui.json`); 0: never. "Since you were last here" counts from it.
    pub last_here: Ms,
    /// Starting the engine from the page (and at launch): [`start`].
    pub start: start::State,
    /// The commands to the engine that wait for an answer or failed, by control ([`calls`]).
    pub calls: calls::Calls<Command>,
    /// An automation saved a moment ago `(id, name)`: once the engine's copy has it, a workspace it cannot work in is said ([`actions::autos_tick`]).
    pub saved: Option<(String, String)>,
    /// "Since you were last here", from the moment the page was opened; none when nothing happened (or the page was never open before).
    pub since: Option<Since>,
    pub mode: mode::State,
    pub query: TextEdit,
    /// One workspace's own view (its key), else every workspace.
    pub workspace: Option<String>,
    /// What was seen of the runs, for the lines under the spaces in the sidebar.
    pub traces: trace::Traces,
    /// The automation the inspector shows.
    pub selected: Option<String>,
    pub show_done: bool,
    /// The Examples group was folded by the person.
    pub hide_examples: bool,
    /// What the person wants a new automation to do, as typed, and the terminal of the agent they chose to make it (none: the first).
    pub wish: TextEdit,
    pub wish_to: Option<String>,
    pub tab: Tab,
    /// The open form, and the form as it was opened (to tell whether it changed).
    pub draft: Option<Box<draft::Draft>>,
    pub opened_with: String,
    /// Editing a workspace's version of a global automation (its key), not the automation itself.
    pub customising: Option<String>,
    pub checked: Checked,
    pub test: Test,
    /// A line the page says in its banner: why an action did not happen.
    pub notice: Option<String>,
    /// When the times the list shows next read differently (ms on the page's clock): a poll before it has nothing to draw.
    pub seen: Ms,
    /// The folds of long texts that the person opened (`<automation>/<slot>`).
    pub open_folds: HashSet<String>,
    /// The agents a scene (or a test with no core) types into, by terminal address: what a real agent would show of what was typed (`scenes::agent`).
    pub scene_agents: HashMap<String, rundr_automations::scene_agent::SceneAgent>,
    /// The sample the "Run now" dialog stands on is in `mode`; its list is made when it opens.
    pub run_samples: Vec<(String, Event)>,
    /// What the "Run now" dialog's search field holds: the samples whose words contain it are listed.
    pub run_query: TextEdit,
    /// The allowlist field of Settings, as typed.
    pub login: TextEdit,
    /// What the shown keys is of the inspector's history (how many entries are listed).
    pub history_shown: usize,
    /// What a field handler that outlived its form edits instead (so none ever has nothing to edit).
    pub stray: TextEdit,
    /// A narrow window shows the inspector in place of the list while this is set.
    pub show_detail: bool,
    /// A section of the editor to bring into view once it is laid out (a scene, a refused save).
    pub scroll_to: Option<String>,
    /// The element a dialog closed without a `Tx` (Escape, the scrim) hands the keyboard back to, at the next poll.
    pub refocus: Option<String>,
}

impl Default for Page {
    fn default() -> Self {
        Page {
            ask: None,
            ask_edit: TextEdit::new(""),
            answered: HashSet::new(),
            noticed: HashSet::new(),
            started: None,
            last_here: 0,
            start: start::State::Idle,
            calls: calls::Calls::default(),
            saved: None,
            since: None,
            mode: mode::State::Closed,
            query: TextEdit::new(""),
            workspace: None,
            traces: trace::Traces::default(),
            selected: None,
            show_done: false,
            hide_examples: false,
            wish: TextEdit::new(""),
            wish_to: None,
            tab: Tab::Automations,
            draft: None,
            opened_with: String::new(),
            customising: None,
            checked: Checked::default(),
            test: Test::default(),
            notice: None,
            seen: 0,
            open_folds: HashSet::new(),
            scene_agents: HashMap::new(),
            run_samples: Vec::new(),
            run_query: TextEdit::new(""),
            login: TextEdit::new(""),
            history_shown: 20,
            refocus: None,
            stray: TextEdit::new(""),
            show_detail: false,
            scroll_to: None,
        }
    }
}

impl Page {
    /// Whether the page is in front: its machine is anywhere but Closed.
    pub fn is_open(&self) -> bool {
        self.mode != mode::State::Closed
    }
}

/// The words of the mark on the sidebar's Automations row when the automations that are on cannot run: the engine is not running (or an older build is, and the window is not the one to wait for).
pub fn autos_engine_mark(s: &dyn AutosHost) -> Option<&'static str> {
    use rundr_automations::listening::{Facts, Listens, Not, Source, listens};
    let client = s.engine()?;
    let status = rundr_automations::model::Status::Active;
    if !matches!(listens(Facts { engine: client.engine(), status, source: Source::Timer, trouble: None }), Listens::No(Not::EngineDown(_))) {
        return None;
    }
    let active = client.workspaces().iter().any(|w| client.list(&w.key).iter().any(|i| i.status == status));
    active.then_some("Not listening: the engine is not running, so automations do not run until it is started")
}

/// The words of what automations hold for the terminal `address`, for the sidebar's rows and a tooltip: whose messages, and what the person can do with them.
pub fn autos_mark_words(s: &dyn AutosHost, address: &str) -> Option<String> {
    let held = s.engine()?.held_for(address)?;
    let who: Vec<String> = held.items.iter().fold(Vec::new(), |mut names, i| {
        if !names.contains(&i.name) {
            names.push(i.name.clone());
        }
        names
    });
    let quoted: Vec<String> = who.iter().map(|n| format!("\u{201c}{n}\u{201d}")).collect();
    Some(format!("An automation has a message for this agent ({}): send it, edit it or discard it", quoted.join(", ")))
}


/// Lists the page's stories in the window's tables. Its scenes, which need the window's engine and agents, are the window's.
pub fn register<H: AutosView>(r: &mut rundr_ui::story::Registry<H>) {
    for story in stories::stories::<H>() {
        r.story(story);
    }
}
