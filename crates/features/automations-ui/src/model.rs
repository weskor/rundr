//! What the Automations page lists, read from the engine: every definition as a row (its status, its words), grouped Global and per workspace, filtered by a query and, in a workspace's own
//! view, seen from that workspace (its switch, its override, its own state). Pure over the engine's data and a clock, so a table test reads every state.

use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use rundr_automations::client::Client;
use rundr_automations::engine::Engine;
use rundr_automations::listening::{self, Facts, Listens, Not};
use rundr_automations::model::{Action, Definition, Info, Mode, Ms, Outcome, Override, Paused, Run, Scope, Source, Status, Target};
use rundr_automations::workspace::Workspace;

use super::words;

/// The state a row's dot shows. The role of the colour: success for `Active`; `Waiting` is the warning role (it waits for the person: an agent made it, or it was changed outside rundr);
/// `Failed` is the danger role (it paused itself for a reason); the rest are neutral.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dot {
    Active,
    /// Paused by the person.
    Paused,
    /// Paused until the person reviews it: made by an agent, or changed outside rundr.
    Waiting,
    /// Paused by itself, with a reason: a script that failed, a message nobody could take.
    Failed,
    /// Finished: a one-off that ran, or one that reached its run count.
    Done,
    Expired,
    /// Switched off for this workspace (only in a workspace's own view).
    Off,
}

/// One workspace's line of a global automation: what it remembers there.
#[derive(Clone, Debug, PartialEq)]
pub struct WsLine {
    pub key: String,
    pub name: String,
    pub status: Status,
    pub reason: Option<String>,
    pub last: Option<Ms>,
    pub runs: u64,
    pub off: bool,
    pub customised: bool,
    pub unavailable: Option<String>,
}

/// A message of an automation that waits to be delivered in a workspace: where, and why (the engine's own judgement: the cause says what the row offers).
#[derive(Clone, Debug, PartialEq)]
pub struct Waiting {
    pub key: String,
    pub workspace: String,
    pub why: rundr_automations::gate::Why,
}

/// The messages of an automation that are held for the person for one terminal (Hold for me): where, what, and what the person may do with them.
#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    pub workspace: String,
    pub workspace_name: String,
    pub terminal: String,
    /// How many messages are held for that terminal in all (they go together as one), and the text that would be sent.
    pub count: usize,
    pub text: String,
    pub phase: rundr_automations::engine::HeldPhase,
    pub failure: Option<String>,
    /// What is held, as a press on its buttons names it ([`rundr_automations::engine::stamp`]): the engine acts only if what is held then is what was drawn.
    pub stamp: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: String,
    pub name: String,
    pub def: Definition,
    pub dot: Dot,
    /// OpenCode's status words: Active, Paused, Paused after a failure, Completed, Expired; rundr's: Waiting for your review, Off for this workspace.
    pub status: String,
    /// Why it is paused or waits, when it does.
    pub reason: Option<String>,
    pub trigger: String,
    pub scope: String,
    /// What it does, in one sentence: "When a pipeline fails, sends to the agent in each workspace".
    pub summary: String,
    pub delivery: String,
    pub last: Option<Ms>,
    pub next: Option<Ms>,
    pub runs: u64,
    pub last_output: Option<String>,
    /// `last_output` is the engine's note that a message waits (`Info::waiting` is set), not what a run printed or returned.
    pub last_waits: bool,
    pub last_outcome: Option<Outcome>,
    /// Why it cannot work in the workspace seen (another machine, switched off).
    pub unavailable: Option<String>,
    /// A message of it waits to be delivered to a workspace's terminal (or a fresh agent's tab started there): the first workspace of the rows shown.
    pub waiting: Option<Waiting>,
    /// A message of it is held for the person (Hold for me): the first terminal that holds one.
    pub held: Option<Held>,
    /// A script of it asks the person something and the run waits: the question's title. The palette shows the question.
    pub asking: Option<String>,
    /// Whether it is listening right now: the one answer ([`rundr_automations::listening`]) every surface reads. "Active" is its own status; this is the engine's and its source's.
    pub listens: Listens,
    /// Seen from one workspace: it is switched off there / it has its own version there.
    pub off: bool,
    pub customised: bool,
    /// The workspaces a global automation is in.
    pub workspaces: Vec<WsLine>,
    /// A shipped automation the person has not turned on, changed or run: it is listed under Examples and is not counted as one of theirs.
    pub example: bool,
}

impl Row {
    pub fn is_global(&self) -> bool {
        self.def.scope == Scope::All
    }

    /// Whether the row is one the person can resume (paused by them, waiting for review, or paused with a reason).
    pub fn paused(&self) -> bool {
        matches!(self.dot, Dot::Paused | Dot::Waiting | Dot::Failed)
    }

    pub fn finished(&self) -> bool {
        matches!(self.dot, Dot::Done | Dot::Expired)
    }

    /// Whether it needs the person before it can work: made by an agent, changed outside rundr, or stopped by itself.
    pub fn needs_you(&self) -> bool {
        matches!(self.dot, Dot::Waiting | Dot::Failed)
    }

    /// The second line of a row: when it starts, in words, and the space it belongs to when it is one space's own.
    pub fn starts(&self) -> String {
        let trigger = words::capital(&self.trigger);
        if self.is_global() { trigger } else { format!("{trigger} \u{b7} {}", self.scope) }
    }

    /// Everything a query looks in.
    fn haystack(&self) -> String {
        format!("{} {} {} {} {}", self.name, self.trigger, self.scope, self.delivery, self.status).to_lowercase()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub key: String,
    pub title: String,
    /// Its heading folds it (Completed, which rests folded, and Examples, which rests open).
    pub fold: Option<Fold>,
    pub rows: Vec<Row>,
}

/// The groups whose heading folds them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fold {
    Completed,
    Examples,
}

/// Whether `def` is a shipped automation as it arrived: paused, never changed (every change of a definition moves its `updated`), and with nothing done or decided in any workspace.
fn is_example(def: &Definition, dot: Dot, lines: &[WsLine]) -> bool {
    matches!(def.source, Source::Default { .. }) && dot == Dot::Paused && def.time.updated == def.time.created && lines.iter().all(|l| l.runs == 0 && !l.off && !l.customised)
}

/// What the page is looking at.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filter {
    pub query: String,
    /// One workspace's own view (its key), else every workspace.
    pub workspace: Option<String>,
}

fn rank(dot: Dot) -> u8 {
    match dot {
        Dot::Active => 0,
        Dot::Waiting | Dot::Failed | Dot::Paused | Dot::Off => 1,
        Dot::Done | Dot::Expired => 2,
    }
}

fn same_folder(a: &str, b: &str) -> bool {
    a.trim_end_matches('/') == b.trim_end_matches('/')
}

fn applies(def: &Definition, ws: &Workspace) -> bool {
    match def.scope {
        Scope::All => true,
        Scope::Workspace => def.directory.as_deref().is_some_and(|d| same_folder(d, &ws.directory)),
    }
}

fn reason_of(info: &Info) -> Option<String> {
    match &info.paused {
        Some(Paused::Reason { reason }) => Some(reason.clone()),
        _ => None,
    }
}

/// The dot and the words of one definition as seen through `infos` (one per workspace it applies to).
fn state_of(def: &Definition, flagged: bool, infos: &[(&Workspace, &Info)], seen_from: Option<&str>) -> (Dot, String, Option<String>) {
    if flagged {
        return (Dot::Waiting, "Waiting for your review".to_owned(), Some(rundr_automations::definition::OUTSIDE.to_owned()));
    }
    if let Some(a) = &def.approval {
        return (Dot::Waiting, "Waiting for your review".to_owned(), Some(a.words()));
    }
    if def.status == Status::Paused {
        return (Dot::Paused, "Paused".to_owned(), None);
    }
    let own: Vec<&Info> = infos.iter().filter(|(w, _)| seen_from.is_none_or(|k| w.key == k)).map(|(_, i)| *i).collect();
    if let Some(i) = own.iter().find(|i| i.unavailable.as_deref() == Some("switched off for this space")) && seen_from.is_some() {
        let _ = i;
        return (Dot::Off, "Off for this space".to_owned(), None);
    }
    if let Some(info) = own.iter().find(|i| i.status == Status::Paused) {
        return match reason_of(info) {
            Some(reason) => (Dot::Failed, "Paused after a failure".to_owned(), Some(reason)),
            None => (Dot::Paused, "Paused".to_owned(), None),
        };
    }
    if !own.is_empty() && own.iter().all(|i| i.status == Status::Done) {
        return if own.iter().all(|i| i.last_outcome == Some(Outcome::Expired)) { (Dot::Expired, "Expired".to_owned(), None) } else { (Dot::Done, "Completed".to_owned(), None) };
    }
    (Dot::Active, "Active".to_owned(), None)
}

fn target_of(action: &Action) -> Option<&Target> {
    action.to()
}

/// Whether an automation listens now, seen through the workspaces shown: the first that does, else the reason of the first that does not.
fn listens_of(client: &Client, def: &Definition, dot: Dot, shown: &[&(&Workspace, &Info)]) -> Listens {
    if dot != Dot::Active {
        return Listens::No(Not::NotActive);
    }
    let source = listening::source_of(&def.trigger);
    let check = |status: Status, trouble: Option<&str>| listening::listens(Facts { engine: client.engine(), status, source, trouble });
    let mut verdicts: Vec<Listens> = shown.iter().filter(|(_, i)| i.status == Status::Active).map(|(w, i)| check(i.status, client.trouble(&w.key))).collect();
    if verdicts.is_empty() {
        verdicts.push(check(Status::Active, None));
    }
    verdicts.iter().find(|v| v.is_yes()).cloned().unwrap_or_else(|| verdicts.remove(0))
}

/// The rows of the page, in groups. `now` is only for the words that depend on it (none yet: the rows keep times, the views say them).
pub fn groups(client: &Client, filter: &Filter) -> Vec<Group> {
    let engine: &Engine = client;
    let workspaces = engine.workspaces();
    let overrides: &[Override] = engine.overrides();
    let infos: BTreeMap<String, Vec<Info>> = workspaces.iter().map(|w| (w.key.clone(), engine.list(&w.key))).collect();
    // Each workspace's infos by the automation they are of (the first of an id, as a search of the list found it): a definition's info is one lookup, not a walk of the list.
    let by_id: BTreeMap<&str, HashMap<&str, &Info>> = infos
        .iter()
        .map(|(key, list)| {
            let mut of: HashMap<&str, &Info> = HashMap::with_capacity(list.len());
            for i in list {
                of.entry(i.id.as_str()).or_insert(i);
            }
            (key.as_str(), of)
        })
        .collect();
    let held = engine.held();
    let seen_from = filter.workspace.as_deref();
    let seen_ws = seen_from.and_then(|k| workspaces.iter().find(|w| w.key == k));
    let query = filter.query.trim().to_lowercase();
    let mut rows: Vec<Row> = Vec::new();
    for def in engine.definitions() {
        if let Some(ws) = seen_ws
            && !applies(def, ws)
        {
            continue;
        }
        if seen_from.is_some() && seen_ws.is_none() {
            continue;
        }
        let mine: Vec<(&Workspace, &Info)> = workspaces.iter().filter(|w| applies(def, w)).filter_map(|w| by_id.get(w.key.as_str()).and_then(|of| of.get(def.id.as_str())).map(|i| (w, *i))).collect();
        let (dot, status, reason) = state_of(def, engine.is_flagged(&def.id), &mine, seen_from);
        let shown: Vec<&(&Workspace, &Info)> = mine.iter().filter(|(w, _)| seen_from.is_none_or(|k| w.key == k)).collect();
        let lines: Vec<WsLine> = mine
            .iter()
            .map(|(w, i)| {
                let ov = overrides.iter().find(|o| o.automation == def.id && o.workspace == w.key);
                WsLine { key: w.key.clone(), name: w.name.clone(), status: i.status, reason: reason_of(i), last: parse_iso(i.last_run_at.as_deref()), runs: i.run_count, off: ov.is_some_and(|o| o.disabled), customised: ov.is_some_and(|o| o.action.is_some() || o.to.is_some() || o.mode.is_some()), unavailable: i.unavailable.clone() }
            })
            .collect();
        let off_in = lines.iter().filter(|l| l.off).count();
        let shown_info = shown.first().map(|(_, i)| i);
        let (action, to_mode): (Action, Mode) = match shown_info {
            Some(i) => (i.action.clone(), i.mode),
            None => (def.action.clone(), def.mode),
        };
        let to = target_of(&action).cloned();
        let tz = def.tz.as_str();
        let next = shown.iter().filter(|(_, i)| i.status == Status::Active).filter_map(|(_, i)| parse_iso(i.next_due_at.as_deref())).min();
        let last = shown.iter().filter_map(|(_, i)| parse_iso(i.last_run_at.as_deref())).max();
        let newest = shown.iter().filter(|(_, i)| i.last_run_at.is_some()).max_by_key(|(_, i)| parse_iso(i.last_run_at.as_deref()));
        let trigger_words = words::trigger(&def.trigger, tz);
        let ws_name = workspaces.iter().find(|w| def.directory.as_deref().is_some_and(|d| same_folder(d, &w.directory))).map_or_else(|| def.directory.as_deref().map(folder_name).unwrap_or_default(), |w| w.name.clone());
        let place = if def.scope == Scope::All { "in each space".to_owned() } else { format!("in {ws_name}") };
        let row = Row {
            id: def.id.clone(),
            name: def.name.clone(),
            // Seen from a workspace, the action and mode are what it has there: its own version where it has one.
            def: Definition { action: action.clone(), mode: to_mode, ..def.clone() },
            dot,
            status,
            reason,
            trigger: trigger_words.clone(),
            scope: words::scope(def.scope, &ws_name, off_in),
            summary: words::summary(&trigger_words, &action, to.as_ref(), to_mode, &place),
            delivery: words::delivery(&action, to.as_ref(), to_mode),
            last,
            next,
            runs: shown.iter().map(|(_, i)| i.run_count).sum(),
            last_output: newest.and_then(|(_, i)| i.last_output.clone()).or_else(|| shown_info.and_then(|i| i.last_output.clone())),
            last_waits: newest.map(|(_, i)| i).or(shown_info).is_some_and(|i| i.waiting.is_some()),
            last_outcome: newest.and_then(|(_, i)| i.last_outcome),
            unavailable: shown_info.and_then(|i| i.unavailable.clone()),
            waiting: shown.iter().find_map(|(w, _)| engine.waiting_why(&w.key, &def.id).map(|why| Waiting { key: w.key.clone(), workspace: w.name.clone(), why })),
            asking: engine.asking().into_iter().find(|w| w.automation == def.id).map(|w| w.prompt.title),
            held: held.iter().find(|h| h.items.iter().any(|i| i.automation == def.id)).map(|h| Held { workspace: h.workspace.clone(), workspace_name: h.workspace_name.clone(), terminal: h.terminal.clone(), count: h.items.len(), text: h.text.clone(), phase: h.phase, failure: h.failure.clone(), stamp: rundr_automations::engine::stamp(&h.items) }),
            listens: listens_of(client, def, dot, &shown),
            off: seen_from.is_some() && lines.iter().any(|l| seen_from == Some(l.key.as_str()) && l.off),
            customised: seen_from.is_some() && lines.iter().any(|l| seen_from == Some(l.key.as_str()) && l.customised),
            example: is_example(def, dot, &lines),
            workspaces: lines,
        };
        if !query.is_empty() && !row.haystack().contains(&query) {
            continue;
        }
        rows.push(row);
    }
    rows.sort_by(|a, b| rank(a.dot).cmp(&rank(b.dot)).then_with(|| a.def.time.created.cmp(&b.def.time.created)).then_with(|| a.name.cmp(&b.name)).then_with(|| a.id.cmp(&b.id)));
    // Each row is in one group, so the rows move into theirs (a row is a definition with its words: 300 of them were cloned again at every frame the page was built).
    let (examples, rows): (Vec<Row>, Vec<Row>) = rows.into_iter().partition(|r| r.example);
    let (finished, rows): (Vec<Row>, Vec<Row>) = rows.into_iter().partition(Row::finished);
    let mut out: Vec<Group> = Vec::new();
    let mut put = |key: &str, title: &str, fold: Option<Fold>, rows: Vec<Row>| {
        if !rows.is_empty() {
            out.push(Group { key: key.to_owned(), title: title.to_owned(), fold, rows });
        }
    };
    if let Some(ws) = seen_ws {
        // One workspace's own view: what every space has (with its switch here), then what only this one has.
        let (global, local): (Vec<Row>, Vec<Row>) = rows.into_iter().partition(Row::is_global);
        put("global", "Global automations", None, global);
        put("space", &format!("This space \u{b7} {}", ws.name), None, local);
    } else {
        // Every space: by what each is doing, what needs the person first.
        let (needs, rows): (Vec<Row>, Vec<Row>) = rows.into_iter().partition(Row::needs_you);
        let (active, paused): (Vec<Row>, Vec<Row>) = rows.into_iter().partition(|r| r.dot == Dot::Active);
        put("needs-you", "Needs you", None, needs);
        put("active", "Active", None, active);
        put("paused", "Paused", None, paused);
    }
    put("completed", "Completed", Some(Fold::Completed), finished);
    put("examples", "Examples", Some(Fold::Examples), examples);
    out
}

/// The last part of a folder's path.
pub fn folder_name(dir: &str) -> String {
    dir.trim_end_matches('/').rsplit('/').next().unwrap_or(dir).to_owned()
}

fn parse_iso(text: Option<&str>) -> Option<Ms> {
    rundr_automations::model::parse_iso(text?)
}

// ---- history -----------------------------------------------------------------------------------------------------------------------------------

/// One line of a history list.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub at: Ms,
    pub workspace: String,
    pub automation: String,
    pub name: String,
    /// What happened, in words: "a pipeline failed", "the timer's slot", "run by hand on a sample".
    pub event: String,
    pub outcome: Outcome,
    /// What was sent, to whom, or why nothing was.
    pub output: String,
    /// The exact text typed or shown.
    pub sent: Option<String>,
    pub to: Option<String>,
    pub exit: Option<i32>,
    /// The event happened while the automation was not listening and was still true when it listened again (rundr's replay): the history says so.
    pub replayed: bool,
    /// The text went into an agent that was no longer at rest (it said `done` when rundr looked, and something else when the text went in): the history marks it with a warning.
    pub warned: bool,
    /// The call did not come back (the engine or the core went away while it was made): the text may have gone in, and was not sent again.
    pub uncertain: bool,
}

/// The event of a history entry in words.
pub fn event_words(run: &Run) -> String {
    let by_hand = run.event.as_deref().is_some_and(|e| e.starts_with("sample/"));
    let kind = run.kind.as_deref().and_then(|k| k.split_once('.')).map(|(server, event)| words::kind(server, event, run.data.as_ref().and_then(|d| d["minutes"].as_u64()), run.data.as_ref().and_then(|d| d["behind"].as_u64()), run.data.as_ref().and_then(|d| d["state"].as_str())).trim_start_matches("when ").to_owned());
    match (by_hand, kind) {
        (true, Some(k)) => format!("run by hand on a sample: {k}"),
        (true, None) => "run by hand".to_owned(),
        (false, Some(k)) => k,
        (false, None) => match run.event.as_deref() {
            Some("paused") => "paused".to_owned(),
            Some(e) if e.starts_with("slot/") => "its timer's slot".to_owned(),
            Some(e) if e.starts_with("run/") => "run by hand".to_owned(),
            _ => "an event".to_owned(),
        },
    }
}

thread_local! {
    /// What [`history`] last found, with the question it answered.
    static HISTORY: std::cell::RefCell<Option<(HistoryQuestion, Rc<Vec<Line>>)>> = const { std::cell::RefCell::new(None) };
}

type HistoryQuestion = (Vec<(String, String, Option<(std::time::SystemTime, u64)>)>, Option<String>);

/// The history of the workspaces `keys` (name by key), newest first, of one automation or all of them. Found once for what the files hold: while their signatures (time and length) and the question are the same
/// the answer is the one kept, so a page that is built again and again (a toast, a poll, an agent's word) does not read and sort two thousand runs each time.
pub fn history(engine: &Engine, workspaces: &[(String, String)], automation: Option<&str>) -> Rc<Vec<Line>> {
    let signature: Vec<_> = workspaces.iter().map(|(key, name)| (key.clone(), name.clone(), engine.history_signature(key))).collect();
    let question = (signature, automation.map(str::to_owned));
    if let Some(kept) = HISTORY.with_borrow(|h| h.as_ref().filter(|(asked, _)| *asked == question).map(|(_, lines)| lines.clone())) {
        return kept;
    }
    let mut out: Vec<Line> = Vec::new();
    for (key, name) in workspaces {
        for run in engine.history(key) {
            if automation.is_some_and(|a| a != run.automation) {
                continue;
            }
            out.push(Line { at: run.at, workspace: name.clone(), automation: run.automation.clone(), name: run.name.clone(), event: event_words(&run), outcome: run.outcome, output: run.output.clone(),
sent: run.sent.clone(), to: run.to.clone(), exit: run.exit, replayed: run.replayed, warned: run.delivered.as_ref().is_some_and(|d| d.changed), uncertain: run.delivered.as_ref().is_some_and(|d| d.uncertain) });
        }
    }
    out.sort_by_key(|line| std::cmp::Reverse(line.at));
    let out = Rc::new(out);
    HISTORY.with_borrow_mut(|h| *h = Some((question, out.clone())));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_iso_stamp_reads_back_to_the_milliseconds_the_engine_wrote() {
        for ms in [0_i64, 1_800_000_000_000, 1_800_000_123_456, 951_782_400_000] {
            assert_eq!(parse_iso(Some(&rundr_automations::model::iso(ms))), Some(ms), "{ms}");
        }
        assert_eq!(parse_iso(Some("not a time")), None);
    }

}
