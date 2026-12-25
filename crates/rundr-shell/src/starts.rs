//! The panes that are starting a terminal, by pane id: one [`start`] machine each, with what its request needs, where the placeholder sits in the model, and the rules that keep a late terminal from
//! being orphaned or doubled (docs/window-features.md, "A terminal that is starting"). Pure data and no I/O: the window's driver sends the request, feeds the answer, and carries out what it is told ([`Do`]).
//!
//! **The placeholder.** A pane that is starting is `Content::Starting` in the model: the title it will have, and nothing else. It is a pane for the layout (it can be focused, split, closed, dragged) and not
//! for the core: [`rundr_core::mirror::Document::capture`] leaves it out (and a tab or a space that has only placeholders), so herdr-app never sees half a pane, and the document is written when the core has answered and
//! the placeholder has become `Content::Terminal`. A document that replaces the model (another screen changed the layout) takes the placeholders with it; [`Starts::restore`] puts back those whose place still exists.
//!
//! **No orphan, no double.** Every request carries a label `rundr.start=<token>` (the token is this window's session and a number). A terminal with such a label that is in no pane is [`claim`](Starts::claim)ed:
//! it fills the pane that waits for that token, else (the pane was closed, or another terminal already filled it) it is killed. A token of another session is not ours to judge: it is left for the adoption of
//! terminals by their labels, as before.

use rundr_core::hc::Core;
use rundr_core::layout::{Axis, Content, Node};
use rundr_core::model::{FolderInfo, Model, Tab};
use crate::start::{self, Effect, Event, State};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

/// The label that tells which request made a terminal.
pub const LABEL: &str = "rundr.start";

/// How long a closed pane's token is remembered: the core's own bound for the request, and a margin.
const CANCELLED_FOR: f64 = start::OUTER + 5.0;

/// How many answered tokens are remembered, with the terminal each made.
const SETTLED_KEPT: usize = 64;

/// A terminal counts as just born (its launch facts are for these seconds), and its record is kept this long.
const BORN_FOR: Duration = Duration::from_secs(5);
const BORN_KEPT: Duration = Duration::from_secs(30);

/// Where a placeholder sits in the model.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    /// A new space with its first tab.
    Space { space: String, tab: String, name: String, folder: String, machine: Option<String>, tab_name: String },
    /// A new tab after the selected one, which it selects.
    Tab { space: String, tab: String, tab_name: String },
    /// Beside `target`, which it splits along `axis`.
    Split { target: String, axis: Axis },
}

/// What the core is asked: the same again after a "Try again".
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub argv: Vec<String>,
    pub cwd: Option<String>,
    /// The labels, `rundr.start` among them.
    pub labels: Value,
    pub on: Option<String>,
}

/// Asks the core for the terminal `request` describes: its address, or why not. Blocks for the core (its own bound is 10 s): **a worker's, never the window's thread**. An agent on a machine without `sh`
/// (Windows) is started in its PowerShell instead.
pub fn run_request(core: &Core, request: &Request) -> Result<String, String> {
    let Request { argv, cwd, labels, on } = request;
    match core.run(argv.clone(), cwd.clone(), labels.clone(), on.as_deref()) {
        Err(e) if on.is_some() && argv.first().map(String::as_str) == Some("sh") && format!("{e:#}").contains("not found") => core.run(rundr_core::launch::powershell_argv(argv), cwd.clone(), labels.clone(), on.as_deref()),
        r => r,
    }
    .map_err(|e| format!("cannot start a terminal: {e:#}"))
}

/// A new pane, as the driver describes it.
pub struct Spec {
    pub pane: String,
    /// The title the pane will have.
    pub title: String,
    pub place: Place,
    pub argv: Vec<String>,
    pub cwd: Option<String>,
    pub labels: Value,
    pub on: Option<String>,
    /// What the sidebar knows of the folder (git's facts), put to the terminal when it is made.
    pub after: Option<FolderInfo>,
}

pub struct Item {
    pub token: String,
    pub title: String,
    pub place: Place,
    pub request: Request,
    pub state: State,
    /// What the pane says under its line: what typed text did not do. Gone with the next try.
    pub said: Option<&'static str>,
    after: Option<FolderInfo>,
}

/// What the driver does.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    /// Ask the core for this pane's terminal off the UI thread; the answer is `Starts::answer(pane, token, ..)`.
    Send { pane: String, token: String, request: Request },
    /// Ask for a turn at this time (seconds on the window's clock).
    WakeAt(f64),
    /// Tell the person.
    Say(&'static str),
    /// The pane is now the terminal at `address`; what was held while it started waits for its slot to be attached ([`Starts::take_typed`]).
    Attached { pane: String, address: String },
    /// A terminal nobody wants (its pane was closed, or another one filled the pane): end it.
    Kill(String),
}

/// What a worker found when it asked the core for a pane's terminal: the pane, the token of the request, and the terminal's address or why not.
pub struct Answer {
    pub pane: String,
    pub token: String,
    pub result: Result<String, String>,
}

pub struct Starts {
    session: String,
    next: u64,
    items: BTreeMap<String, Item>,
    /// Tokens of panes closed while their request was out, until when (seconds on the window's clock).
    cancelled: BTreeMap<String, f64>,
    /// The tokens that were answered, with the terminal each made (the last [`SETTLED_KEPT`]).
    settled: VecDeque<(String, String)>,
    /// Terminals that were told to end for no pane wanting them.
    killed: HashSet<String>,
    /// What was typed into a pane while it started, by the terminal that came for it, with when it is let go (seconds on the window's clock): written once the terminal is attached.
    typed: HashMap<String, (f64, Vec<u8>)>,
    /// Terminals this window started, when: what a launch failure's toast is for, and what a listing taken before the terminal ended is not to be trusted about.
    born: HashMap<String, Instant>,
    /// Where the workers leave their answers: the window takes them on its own thread ([`Starts::take_answers`]), told by a posted update.
    mailbox: (Sender<Answer>, Receiver<Answer>),
}

impl Default for Starts {
    fn default() -> Self {
        Starts::new()
    }
}

/// A block that is a pane being started.
fn block(pane: &str, title: &str) -> Node {
    Node::block(pane, Content::Starting { starting: title.to_owned() })
}

/// Puts a placeholder where `place` says. False when that place is gone (its space, tab or target pane).
pub fn place(model: &mut Model, place: &Place, pane: &str, title: &str) -> bool {
    match place {
        Place::Space { space, tab, name, folder, machine, tab_name } => {
            model.add_space(space, name, folder, Tab::with_pane(tab, tab_name, block(pane, title)));
            if let Some(p) = model.space_mut(space) {
                p.machine = machine.clone();
            }
            true
        }
        Place::Tab { space, tab, tab_name } => {
            if !model.add_tab(space, Tab::with_pane(tab, tab_name, block(pane, title))) {
                return false;
            }
            model.active = Some(space.clone());
            true
        }
        Place::Split { target, axis } => model.split_with(target, *axis, block(pane, title)),
    }
}

/// The node of `pane`, wherever it is.
fn node_mut<'a>(model: &'a mut Model, pane: &str) -> Option<&'a mut Node> {
    model.spaces.iter_mut().flat_map(|s| s.tabs.iter_mut()).find_map(|t| t.root.find_mut(pane))
}

/// Whether `pane` is a placeholder in the model.
pub fn is_starting(model: &Model, pane: &str) -> bool {
    model.tabs().find_map(|t| t.root.find(pane)).is_some_and(|n| matches!(n.content(), Some(Content::Starting { .. })))
}

/// The placeholder `pane` becomes the terminal `address`, in the same place. False when it is not a placeholder any more.
pub fn confirm(model: &mut Model, pane: &str, address: &str) -> bool {
    match node_mut(model, pane) {
        Some(n) if matches!(n.content(), Some(Content::Starting { .. })) => {
            n.kind = rundr_core::layout::Kind::Block { content: Content::Terminal { terminal: address.to_owned() } };
            true
        }
        _ => false,
    }
}

impl Starts {
    pub fn new() -> Starts {
        use std::hash::{BuildHasher, Hasher};
        let random = std::collections::hash_map::RandomState::new().build_hasher().finish();
        Starts { session: format!("{random:016x}").chars().take(6).collect(), next: 0, items: BTreeMap::new(), cancelled: BTreeMap::new(), settled: VecDeque::new(), killed: HashSet::new(), typed: HashMap::new(), born: HashMap::new(), mailbox: channel() }
    }

    /// A pane is asked for at `now`: its placeholder is in the model (nothing happens when its place is gone), and its request goes off. The token is the label's value.
    pub fn begin(&mut self, model: &mut Model, now: f64, spec: Spec) -> Vec<Do> {
        let Spec { pane, title, place: at, argv, cwd, mut labels, on, after } = spec;
        if !place(model, &at, &pane, &title) {
            return Vec::new();
        }
        self.next += 1;
        let token = format!("{}-{}", self.session, self.next);
        if let Some(map) = labels.as_object_mut() {
            map.insert(LABEL.to_owned(), json!(token));
        }
        let (state, effects) = start::begin(now);
        self.items.insert(pane.clone(), Item { token, title, place: at, request: Request { argv, cwd, labels, on }, state, said: None, after });
        self.carry_out(model, now, &pane, effects)
    }

    /// Feeds one event to the machine of `pane`; what it asks for comes back.
    pub fn feed(&mut self, model: &mut Model, now: f64, pane: &str, event: Event) -> Vec<Do> {
        let Some(item) = self.items.get_mut(pane) else { return Vec::new() };
        if matches!(event, Event::Retry { .. }) {
            item.said = None;
        }
        let effects = start::step(&mut item.state, event);
        self.carry_out(model, now, pane, effects)
    }

    /// The worker's answer to the request of `pane` that carried `token`. An answer to a request that is not the one the pane waits for (it was closed, or asked again and filled) is a late terminal: [`Starts::claim`].
    pub fn answer(&mut self, model: &mut Model, now: f64, pane: &str, token: &str, result: Result<String, String>) -> Vec<Do> {
        if self.items.get(pane).is_some_and(|i| i.token == token) {
            return self.feed(model, now, pane, Event::Answered { now, result });
        }
        match result {
            Ok(address) => self.claim(model, now, token, &address).unwrap_or_default(),
            Err(_) => Vec::new(),
        }
    }

    /// A terminal this window's request may have made, found in no pane (from its labels, or from a late answer). `None`: it is not for this to judge (another session's, or one that is in no pane because
    /// the person moved it: the adoption of terminals by their labels decides). `Some`: handled: it fills the pane that waits for its token, or is killed because nothing waits for it.
    pub fn claim(&mut self, model: &mut Model, now: f64, token: &str, address: &str) -> Option<Vec<Do>> {
        if !token.starts_with(&format!("{}-", self.session)) {
            return None;
        }
        if self.killed.contains(address) {
            return Some(Vec::new());
        }
        if let Some(pane) = self.items.iter().find(|(_, i)| i.token == token).map(|(p, _)| p.clone()) {
            return Some(self.feed(model, now, &pane, Event::Answered { now, result: Ok(address.to_owned()) }));
        }
        if self.cancelled.remove(token).is_some() {
            return Some(self.kill(address));
        }
        match self.settled.iter().find(|(t, _)| t == token) {
            Some((_, made)) if made != address => Some(self.kill(address)),
            _ => None,
        }
    }

    fn kill(&mut self, address: &str) -> Vec<Do> {
        if self.killed.len() >= 256 {
            self.killed.clear();
        }
        self.killed.insert(address.to_owned());
        vec![Do::Kill(address.to_owned())]
    }

    /// The clock: every machine hears it. Whether any pane's state changed (it is drawn again), and what the machines ask for. A closed pane's token is forgotten when the core's own bound for it has passed, and
    /// what was held for a terminal that never attached is let go, said.
    pub fn tick(&mut self, model: &mut Model, now: f64) -> (Vec<Do>, bool) {
        self.cancelled.retain(|_, until| *until > now);
        let before: Vec<State> = self.items.values().map(|i| i.state.clone()).collect();
        let panes: Vec<String> = self.items.keys().cloned().collect();
        let mut out: Vec<Do> = panes.iter().flat_map(|p| self.feed(model, now, p, Event::Tick { now })).collect();
        let stale = self.typed.values().filter(|(until, _)| *until <= now).count();
        if stale > 0 {
            self.typed.retain(|_, (until, _)| *until > now);
            out.push(Do::Say(start::NOT_SENT));
        }
        let after: Vec<State> = self.items.values().map(|i| i.state.clone()).collect();
        let changed = before != after || stale > 0;
        (out, changed)
    }

    /// What was typed into the pane that became the terminal `address`, to write now that it is attached: the bytes while they are fresh, and whether they were let go instead (they were held longer than
    /// the pane holds anything).
    pub fn take_typed(&mut self, address: &str, now: f64) -> (Vec<u8>, bool) {
        match self.typed.remove(address) {
            Some((until, bytes)) if now < until => (bytes, false),
            Some(_) => (Vec::new(), true),
            None => (Vec::new(), false),
        }
    }

    /// The terminal `address` could not be attached: what was held for it is gone. Whether there was any.
    pub fn drop_typed(&mut self, address: &str) -> bool {
        self.typed.remove(address).is_some()
    }

    /// A document replaced the model: the placeholders that were in it are put back where they were; one whose place is gone is closed.
    pub fn restore(&mut self, model: &mut Model, now: f64) -> Vec<Do> {
        let lost: Vec<String> = self.items.keys().filter(|p| !pane_exists(model, p)).cloned().collect();
        let mut out = Vec::new();
        for pane in lost {
            let Some(item) = self.items.get(&pane) else { continue };
            if !place(model, &item.place, &pane, &item.title) {
                out.extend(self.feed(model, now, &pane, Event::Close));
            }
        }
        out
    }

    /// A pane that is not in the model any more (its tab or space was closed) is closed.
    pub fn reap(&mut self, model: &mut Model, now: f64) -> Vec<Do> {
        let gone: Vec<String> = self.items.keys().filter(|p| !pane_exists(model, p)).cloned().collect();
        gone.iter().flat_map(|p| self.feed(model, now, p, Event::Close)).collect()
    }

    fn carry_out(&mut self, model: &mut Model, now: f64, pane: &str, effects: Vec<Effect>) -> Vec<Do> {
        let mut out = Vec::new();
        let mut says = Vec::new();
        for effect in effects {
            match effect {
                Effect::Send => {
                    if let Some(item) = self.items.get(pane) {
                        out.push(Do::Send { pane: pane.to_owned(), token: item.token.clone(), request: item.request.clone() });
                    }
                }
                Effect::WakeAt(at) => out.push(Do::WakeAt(at)),
                Effect::Say(words) => says.push(words),
                Effect::Attach { address, typed } => {
                    let Some(mut item) = self.items.remove(pane) else { continue };
                    self.settled.push_back((item.token.clone(), address.clone()));
                    while self.settled.len() > SETTLED_KEPT {
                        self.settled.pop_front();
                    }
                    if confirm(model, pane, &address) {
                        if let Some(info) = item.after.take() {
                            model.folder_info.insert(address.clone(), info);
                        }
                        self.born.insert(address.clone(), Instant::now());
                        if !typed.is_empty() {
                            self.typed.insert(address.clone(), (now + start::SLOW_AFTER, typed));
                        }
                        out.push(Do::Attached { pane: pane.to_owned(), address });
                    } else {
                        // The placeholder is not there any more: nobody wants this terminal.
                        out.extend(self.kill(&address));
                    }
                }
                Effect::Cancel => {
                    if let Some(item) = self.items.remove(pane) {
                        self.cancelled.insert(item.token, now + CANCELLED_FOR);
                    }
                }
            }
        }
        // What the pane has to say stays in it while it is there; a pane that is over (closed, or the terminal) has no place for it: the person is told.
        for words in says {
            match self.items.get_mut(pane) {
                Some(item) => item.said = Some(words),
                None => out.push(Do::Say(words)),
            }
        }
        out
    }

    /// Where a worker leaves its answer.
    pub fn mailbox(&self) -> Sender<Answer> {
        self.mailbox.0.clone()
    }

    /// The answers the workers left, in the order they came.
    pub fn take_answers(&self) -> Vec<Answer> {
        self.mailbox.1.try_iter().collect()
    }

    /// The facts the sidebar has of the folder a pane that is starting will work in: put to its terminal when it is made.
    pub fn set_after(&mut self, pane: &str, info: FolderInfo) {
        if let Some(item) = self.items.get_mut(pane) {
            item.after = Some(info);
        }
    }

    /// The machine of `pane`, while it has one.
    pub fn get(&self, pane: &str) -> Option<&Item> {
        self.items.get(pane)
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// When the machines next want a turn.
    pub fn wake(&self) -> Option<f64> {
        self.items.values().filter_map(|i| i.state.wake()).min_by(f64::total_cmp)
    }

    // ---- terminals this window started ---------------------------------------------------------------------------------------------------

    /// A terminal was made by a request of this window (a scene's, or the answer of one that needs no pane).
    pub fn born(&mut self, address: &str) {
        self.born.insert(address.to_owned(), Instant::now());
    }

    /// How many terminals are remembered (a scene names its terminals by it).
    pub fn born_count(&self) -> usize {
        self.born.len()
    }

    /// Whether the terminal was made a moment ago (its launch facts are for these seconds).
    pub fn just_born(&mut self, address: &str) -> bool {
        self.born.retain(|_, t| t.elapsed() < BORN_KEPT);
        self.born.get(address).is_some_and(|t| t.elapsed() < BORN_FOR)
    }

    /// The terminal's launch is looked at now: whether it was this window's, once.
    pub fn unborn(&mut self, address: &str) -> bool {
        self.born.remove(address).is_some()
    }
}

/// Whether `pane` is anywhere in the model.
pub fn pane_exists(model: &Model, pane: &str) -> bool {
    model.tabs().any(|t| t.root.find(pane).is_some())
}
