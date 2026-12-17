#![forbid(unsafe_code)]
//! The Agent panel (`docs/agent-panel.md`): a third panel in a space's side region, beside Changes and Files. An agent describes what it wants shown as JSON held to a catalog of components rundr owns
//! (`rundr-show`); the engine keeps what every terminal shows and writes it as a snapshot ([`Client::show`]); this panel checks each entry again and draws it with the window's own views, and a press,
//! a pick or typed text goes back as one [`rundr_show::Answer`] (the engine command `ShowAnswer`).
//!
//! - [`plan`]: what an entry comes to before anything is drawn: the one function between an `Entry` and a view. An entry that fails the check draws none of it.
//! - [`form`]: what the person has picked and typed for a showing, and the answer it makes.
//! - [`machine`]: the phases of that form for the terminal in view: filling in, sent, refused, answered, ended.
//! - [`view`]: the head (who said it, when, the switch between agents, the close button) and the body (the spec's tree).
//!
//! **It never opens the region, never brings its tab in front and never takes the keyboard**: what arrives makes a dot ([`unread`]) and, for a spec that asks, one notification ([`AgentPanelHost::ask`]).
//! The tab is there while a terminal of the space shows something ([`available`]). The window implements [`AgentPanelHost`] and calls [`register`] once; nothing here names its state.

use std::collections::{BTreeMap, BTreeSet};

use rundr_automations::client::Client;
use rundr_automations::engine::Command;
use rundr_kernel::command::cmd;
use rundr_show::Entry;
use rundr_ui::window::{Commands, Panel, Panels};
use rune::{TextEdit, Tx};

pub mod fixtures;
pub mod form;
pub mod machine;
pub mod plan;
mod pick_row;
mod poses;
pub mod scenes;
pub mod view;

#[cfg(test)]
mod safe_tests;
#[cfg(test)]
mod page_tests;

pub use rundr_automations::model::Ms;
pub use rundr_show::Snapshot;
pub use scenes::{AgentPanelScenes, Arrange};

use form::Form;
use plan::{Plan, Plans};

/// What the panel asks of the window: the engine's client (the snapshot it last read, and the way to send the person's answer), which space a terminal is in and what its agent is called, the clock,
/// and the window's own commands, links and notifications.
pub trait AgentPanelHost: Panels + Commands + AgentLinks + rundr_kernel::host::ShellHost + rundr_ui::mermaid_view::DiagramHost + 'static {
    /// The panel's state, which the window owns.
    fn agent(&self) -> &Page;
    fn agent_mut(&mut self) -> &mut Page;
    /// The engine as the window has it, once the window opened it.
    fn engine(&self) -> Option<&Client>;
    /// The window's clock in ms (a scene pins it, so the times read the same in every render).
    fn now_ms(&self) -> Ms;
    /// The selected space.
    fn active_space(&self) -> Option<&str>;
    /// The space the terminal (a herdr-core terminal id) is in; none when it is in no space (gone).
    fn terminal_space(&self, terminal: &str) -> Option<&str>;
    /// What the window calls the agent in that terminal everywhere else ("Claude Code").
    fn agent_name(&self, terminal: &str) -> String;
    /// Sends `command` to the engine **off the UI thread** as the control `key`: the answer comes back to [`answered`].
    fn engine_send(&mut self, key: String, command: Command, request: String);
    /// What happens to the ask of the agent in `terminal` (see [`Ask`]).
    fn ask(&mut self, terminal: &str, ask: Ask);
    /// The selected space's region lets go of the Agent panel's tab, if it holds it: what the side machine says it shows then. Whether the region changed.
    fn withdraw(&mut self, tx: &mut Tx) -> bool;
}

/// What the panel asks of the window for a link in an agent's Markdown: the same question a link in a terminal's text gets.
pub trait AgentLinks {
    /// The person pressed a link that shows `shown` and goes to `target` (an `https://` address; `shown` is empty when the words are not known): the window opens it at once when `shown` is the
    /// address and asks first otherwise, as it does for a link in terminal text (`rundr_term::links::doubt`).
    fn ask_link(&mut self, shown: &str, target: &str);
}

/// What the window is told of an agent's ask.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// The agent asked something and the panel is not in view: said once, as an agent that needs the person is (settings decide whether it sounds or shows).
    Waits,
    /// The panel is in front and shows the terminal's content, in the window the person is at: the notification of its ask, if the window posted one, has done its work.
    InView,
    /// What the ask said is over: its showing was answered, cleared, replaced or ended. Its notification, if the window posted one, goes.
    Over,
}

/// What changed in an entry, as far as "unread" is concerned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Mark {
    seq: u64,
    answered: bool,
    ended: bool,
}

impl Mark {
    fn of(entry: &Entry) -> Mark {
        Mark { seq: entry.seq, answered: entry.answer.is_some(), ended: entry.ended }
    }
}

/// What the panel keeps.
#[derive(Default)]
pub struct Page {
    /// The terminal the person chose in each space; it stays until its content goes.
    chosen: BTreeMap<String, String>,
    /// The form of each terminal's showing.
    forms: BTreeMap<String, Form>,
    /// What each terminal showed when the panel was last in front.
    seen: BTreeMap<String, Mark>,
    /// The showings said aloud already.
    told: BTreeSet<(String, u64)>,
    /// The snapshot's revision the forms were last made from.
    revision: u64,
    /// What each terminal's showing comes to, checked once for each revision of the snapshot: a frame reads it and checks nothing.
    plans: Plans,
    /// A text a field's handler reaches when its form is gone.
    stray: TextEdit,
    /// Commands sent, for request ids.
    sent: u64,
    /// The spaces whose last poll, while they were the selected one, found them with no content and the keyboard in the terminals (the moment the region may let go of the tab): a space enters this
    /// set when that turns true and the event is sent then, once; another space's turn is its own.
    letting_go: BTreeSet<String>,
}

/// How recent a showing must be to be said aloud: an old one is a dot, not a notification.
const NEW_MS: Ms = 2 * 60 * 1000;

/// The snapshot the engine's client last read (`engine/show.json`): none while the window has no engine.
pub fn snapshot(s: &dyn AgentPanelHost) -> Option<&Snapshot> {
    s.engine().map(Client::show)
}

/// What `space`'s terminals show, the one that changed last first.
pub fn entries<'a>(s: &'a dyn AgentPanelHost, space: &str) -> Vec<&'a Entry> {
    let mut found: Vec<&Entry> = snapshot(s).map_or_else(Vec::new, |snap| snap.panels.iter().filter(|e| s.terminal_space(&e.terminal) == Some(space)).collect());
    found.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| a.terminal.cmp(&b.terminal)));
    found
}

/// Whether a terminal of `space` shows something: the tab is there.
pub fn available(s: &dyn AgentPanelHost, space: &str) -> bool {
    snapshot(s).is_some_and(|snap| snap.panels.iter().any(|e| s.terminal_space(&e.terminal) == Some(space)))
}

/// The entry in view in `space`: the person's choice while it still has content, else the one that changed last.
pub fn in_view<'a>(s: &'a dyn AgentPanelHost, space: &str) -> Option<&'a Entry> {
    let all = entries(s, space);
    let chosen = s.agent().chosen.get(space);
    chosen.and_then(|t| all.iter().find(|e| e.terminal == *t)).or_else(|| all.first()).copied()
}

/// Whether something of `space` changed since the Agent panel was last in front: the dot on its tab and on the titlebar's button.
pub fn unread(s: &dyn AgentPanelHost, space: &str) -> bool {
    let page = s.agent();
    entries(s, space).iter().any(|e| page.seen.get(&e.terminal) != Some(&Mark::of(e)))
}

/// The person chose which of the space's agents is in view.
pub fn choose(s: &mut dyn AgentPanelHost, space: &str, terminal: &str) {
    s.agent_mut().chosen.insert(space.to_owned(), terminal.to_owned());
}

/// Sends the answer `sender` makes of the form of `terminal`'s showing number `seq`, the one the control was drawn for (a press or a submit). Nothing goes when the terminal shows another number
/// by now, while the controls are busy, done or the showing is too new ([`machine::DWELL_MS`]), or when `sender` has nothing to send.
pub fn send(s: &mut dyn AgentPanelHost, terminal: &str, seq: u64, sender: &str) {
    if snapshot(s).and_then(|snap| snap.panels.iter().find(|e| e.terminal == terminal)).map(|e| e.seq) != Some(seq) {
        return;
    }
    let now = s.now_ms();
    let page = s.agent_mut();
    let Some(Plan::Show { spec, .. }) = page.plans.get(terminal, seq) else { return };
    let Some(form) = page.forms.get_mut(terminal).filter(|f| f.seq == seq) else { return };
    // The Send button answers as the control that has a value to send.
    let sender = if sender == form::SEND_KEY { form.send_as(spec) } else { Some(sender.to_owned()) };
    let Some(answer) = sender.and_then(|k| form.answer(spec, &k)) else { return };
    if machine::step(&mut form.state, machine::Event::Send { now }).is_empty() {
        return;
    }
    page.sent += 1;
    let request = format!("show-{now}-{}", page.sent);
    s.engine_send(format!("show-answer:{terminal}:{seq}"), Command::ShowAnswer { terminal: terminal.to_owned(), seq, answer }, request);
}

/// A press on the link `url` of an agent's Markdown `source` (what the kit draws): only an `https://` address is a link at all; it opens by the terminal's rule, with the words the link shows
/// against where it goes, so a link that says one address and goes to another is asked about whatever way it was pressed.
pub fn open_link(s: &mut dyn AgentPanelHost, source: &str, url: &str) {
    match rundr_change::safe::open_rule(url, "") {
        rundr_change::safe::Link::Refused => s.toast("Link not opened", &format!("{url} is not an https address, so it is not opened."), false),
        rundr_change::safe::Link::Origin | rundr_change::safe::Link::Https => s.ask_link(&rundr_change::safe::link_text(source, url), url),
    }
}

/// The head's close button: the terminal's content is taken away.
pub fn clear(s: &mut dyn AgentPanelHost, terminal: &str) {
    let page = s.agent_mut();
    page.sent += 1;
    let request = format!("show-clear-{}-{}", s.now_ms(), s.agent().sent);
    s.engine_send(format!("show-clear:{terminal}"), Command::ShowClear { terminal: terminal.to_owned() }, request);
}

/// The engine's word on a command sent as `key` (`show-answer:<terminal>:<seq>`, `show-clear:<terminal>`): a refusal of an answer is shown in the panel, with the controls live again, and a yes waits for the snapshot
/// to say so; a refusal of the close is a toast.
pub fn answered(s: &mut dyn AgentPanelHost, key: &str, result: Result<(), String>) {
    let Some((kind, rest)) = key.split_once(':') else { return };
    // The close button's command: nothing waits on it, and a refusal is said.
    if let (true, Err(why)) = (kind == "show-clear", &result) {
        s.toast("Agent panel", why, true);
    }
    let (true, Some((terminal, seq))) = (kind == "show-answer", rest.rsplit_once(':')) else { return };
    if let (Err(why), Ok(seq)) = (result, seq.parse::<u64>())
        && let Some(form) = s.agent_mut().forms.get_mut(terminal).filter(|f| f.seq == seq)
    {
        machine::step(&mut form.state, machine::Event::Refused(why));
    }
}

/// The window's poll: the forms follow the snapshot (a new showing starts a form again, an answer or an end is what the controls show), what the person has seen is kept while the panel is in front,
/// a spec that asks is said once, and the region lets go of the tab when the last content went. True when something drawn changed.
pub fn tick(s: &mut dyn AgentPanelHost, tx: &mut Tx) -> bool {
    let Some(space) = s.active_space().map(str::to_owned) else { return false };
    let revision = s.engine().map_or(0, Client::show_revision);
    let mut changed = false;
    if revision != s.agent().revision {
        changed = true;
        follow(s, revision);
    }
    let here = entries(s, &space).iter().map(|e| (e.terminal.clone(), Mark::of(e))).collect::<Vec<_>>();
    if s.panel_front(Panel::Agent).is_some() {
        let page = s.agent_mut();
        for (terminal, mark) in &here {
            changed |= page.seen.insert(terminal.clone(), *mark) != Some(*mark);
        }
        if let Some(terminal) = in_view(s, &space).map(|e| e.terminal.clone()) {
            s.ask(&terminal, Ask::InView);
        }
    }
    // Content that went never moves the keyboard: the region lets go of the tab only while the keyboard is in the terminals, and is asked again when it gets there.
    let letting_go = here.is_empty() && !s.panel_keys();
    let page = s.agent_mut();
    let turned = if letting_go { page.letting_go.insert(space) } else { page.letting_go.remove(&space); false };
    changed | (turned && s.withdraw(tx))
}

/// The forms follow the snapshot read at `revision`; what is new and asks is said.
fn follow(s: &mut dyn AgentPanelHost, revision: u64) {
    let now = s.now_ms();
    let loud = !s.seams_allowed();
    let Some(snap) = s.engine().map(|c| c.show().clone()) else { return };
    let (mut say, mut over) = (Vec::new(), Vec::new());
    let in_front = s.panel_front(Panel::Agent).is_some();
    let page = s.agent_mut();
    page.revision = revision;
    page.plans.refresh(revision, &snap.panels);
    // The terminals whose ask was said, and whose showing no longer asks (or is not there) after this snapshot: their notification has nothing left to say.
    let said: BTreeSet<String> = page.told.iter().map(|(terminal, _)| terminal.clone()).collect();
    page.forget(&snap.panels);
    let mut open = BTreeSet::new();
    for entry in &snap.panels {
        let (spec, answered) = match page.plans.get(&entry.terminal, entry.seq) {
            Some(Plan::Show { spec, answered, .. }) => (Some(spec), answered.is_some()),
            _ => (None, false),
        };
        let asks = spec.is_some_and(|spec| spec.asks());
        start_form(&mut page.forms, entry, spec.map(|v| &**v), in_front, now);
        if let Some(form) = page.forms.get_mut(&entry.terminal) {
            machine::step(&mut form.state, machine::Event::Snapshot { answered, ended: entry.ended });
        }
        let fresh = now.saturating_sub(entry.at as Ms) < NEW_MS;
        let waits = asks && !entry.ended && entry.answer.is_none();
        if waits {
            open.insert(entry.terminal.clone());
        }
        if waits && fresh && page.told.insert((entry.terminal.clone(), entry.seq)) {
            // A replaced question's notice is over whether the new one is said or not (not, under the panel in front).
            over.push(entry.terminal.clone());
            if loud && !in_front {
                say.push(entry.terminal.clone());
            }
        }
    }
    over.extend(said.into_iter().filter(|terminal| !open.contains(terminal)));
    for terminal in over {
        s.ask(&terminal, Ask::Over);
    }
    for terminal in say {
        s.ask(&terminal, Ask::Waits);
    }
}

/// A showing that is not the one the terminal's form was made for starts a form again (and its diagrams their zoom): the first, one after a clear, or a replacement. One that arrives under a panel in
/// view takes no press at first.
fn start_form(forms: &mut BTreeMap<String, Form>, entry: &Entry, spec: Option<&rundr_show::Checked>, in_front: bool, now: Ms) {
    if forms.get(&entry.terminal).is_some_and(|f| f.seq == entry.seq) {
        return;
    }
    let mut form = spec.map_or_else(|| Form::new(entry.seq), |spec| Form::new(entry.seq).with_fields(spec));
    if in_front {
        machine::step(&mut form.state, machine::Event::Replaced { now });
    }
    forms.insert(entry.terminal.clone(), form);
}

/// The diagrams of the showing in view in `space`, which a press or a drag on one of them moves: none when nothing is shown there or the form of the showing is not made yet.
pub fn diagram_panes<'a>(s: &'a mut dyn AgentPanelHost, space: &str) -> Option<&'a mut rundr_ui::mermaid_view::Panes> {
    let (terminal, seq) = in_view(s, space).map(|e| (e.terminal.clone(), e.seq))?;
    s.agent_mut().forms.get_mut(&terminal).filter(|f| f.seq == seq).map(|f| &mut f.diagrams)
}

/// `agent.open` and `agent.close`: the panel in the selected space's region, with the keyboard; nothing in a space whose agents show nothing.
pub fn agent_command(s: &mut dyn AgentPanelHost, name: &str, tx: &mut Tx) -> Result<(), String> {
    let space = s.active_space().map(str::to_owned).ok_or("no space")?;
    match name {
        "agent.open" => {
            if !available(s, &space) {
                return Err("no agent of this space shows anything".to_owned());
            }
            s.panel_show(Panel::Agent, &space, tx);
        }
        _ => s.panel_close(Panel::Agent, tx),
    }
    Ok(())
}

/// Lists the panel's commands, palette entries, scenes, poses and area in the window's tables.
pub fn register<H: AgentPanelScenes>(r: &mut rundr_ui::story::Registry<H>) {
    r.poses_from(poses::POSES);
    r.command(cmd("agent.open", &[], "Open the Agent panel of the selected space: what its agents show, and the questions they ask. It does nothing in a space whose agents show nothing."));
    r.command(cmd("agent.close", &[], "Close the Agent panel of the selected space: its tab leaves the strip and the other tab is back.").keeping());
    r.palette("Open agent panel", "agent.open", Some("files.close"));
    r.palette("Close agent panel", "agent.close", Some("agent.open"));
    scenes::register(r);
}

impl Page {
    /// What the panel kept for terminals that show nothing any more is dropped: their forms, with the zoom of their diagrams, what they showed last, their choice and what was said of them.
    fn forget(&mut self, panels: &[Entry]) {
        let shows = |terminal: &str| panels.iter().any(|e| e.terminal == terminal);
        self.forms.retain(|terminal, _| shows(terminal));
        self.seen.retain(|terminal, _| shows(terminal));
        self.chosen.retain(|_, terminal| shows(terminal));
        self.told.retain(|(terminal, _)| shows(terminal));
    }

    /// What a scene says the person has done with the form of `terminal`'s showing `seq`.
    pub fn pretend(&mut self, terminal: &str, seq: u64, change: impl FnOnce(&mut Form)) {
        let form = self.forms.entry(terminal.to_owned()).or_insert_with(|| Form::new(seq));
        change(form);
    }
}
