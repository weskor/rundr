//! What the page does to the engine and to itself: opening and closing, the form (open, check, save), pause, resume, delete, duplicate, run now, the per-workspace layer, the Settings of the
//! automations, and the Test panel. Each is a command to the engine, and **none waits for it**: [`autos_send`] hands the command to the window's worker (`AutosHost::engine_send`), the control that asked is
//! pending at once ([`crate::calls`]), and [`autos_answered`] carries on when the answer comes back; a refusal or no answer in two seconds is the row's inline error with "Try again".

use rundr_automations::client::Client;
use rundr_automations::engine::{Command, HeldAction, Reply};
use rundr_automations::model::{Action, Event, Mode, Ms, Override, Request, Settings, Source, Status};
use rundr_automations::preview::{self, Test as Trial};
use rundr_automations::script::Space;
use rune::{Key, KeyEvent, Mods, Tx};
use std::rc::Rc;

use super::draft::{self, Draft, Field, Kind};
use super::mode::{self, Effect};
use super::{Checked, Tab, Test, model, words};
use crate::*;

pub fn autos_engine(s: &dyn AutosHost) -> Option<&Client> {
    s.engine()
}

/// The page's clock: the window's (a scene or a test pins it so the times read the same in every render).
pub fn autos_now(s: &dyn AutosHost) -> Ms {
    s.now_ms()
}

pub(crate) fn autos_say(s: &mut dyn AutosHost, why: impl Into<String>) {
    let why: String = why.into();
    s.toast("Automations", &why, true);
}

/// The window's clock in seconds, for the machines of the commands.
fn secs(s: &dyn AutosHost) -> f64 {
    autos_now(s) as f64 / 1000.0
}

/// Asks the engine for `command` as the control `key` (see [`crate::calls::keys`]): pending at once, sent off the UI thread, answered by [`autos_answered`]. A control whose command is still waiting is
/// disabled (the view reads [`crate::calls::Calls::is_pending`]); a press that gets here anyway is the same press and sends nothing.
pub fn autos_send(s: &mut dyn AutosHost, key: String, command: Command) {
    let now = secs(s);
    if let Some((ticket, request)) = s.autos_mut().calls.send(&key, now, command.clone()) {
        s.engine_send(&key, ticket, command, request);
    }
}

/// "Try again" on the failure of `key`: the same command again, with the **same request id**, so that an engine that did it the first time does not do it twice.
pub fn autos_retry(s: &mut dyn AutosHost, key: &str) {
    let now = secs(s);
    if let Some((ticket, command, request)) = s.autos_mut().calls.retry(key, now) {
        s.engine_send(key, ticket, command, request);
    }
}

/// The failure of `key` is closed.
pub fn autos_dismiss(s: &mut dyn AutosHost, key: &str) {
    s.autos_mut().calls.dismiss(key);
}

/// The answer to command `ticket` of the control `key` (`Err`: the engine refused it, or could not be reached): the machine takes it, and what follows a yes is done here. What a refusal shows is
/// the row's inline error, from the machine. Keys that are not the page's (what the window sends for a held message or a queue) are the window's to carry on.
pub fn autos_answered(s: &mut dyn AutosHost, key: &str, ticket: u64, result: Result<Reply, String>, tx: &mut Tx) {
    let flat = result.as_ref().map(|_| ()).map_err(Clone::clone);
    let yes = s.autos_mut().calls.answered(key, ticket, flat);
    let Ok(reply) = result else { return };
    if yes {
        autos_done(s, key, reply, tx);
    }
}

/// The commands that were not answered in time are looked for in the store: the engine's file of done request ids says it did one (what it answered is there too), and the row stops saying it did not,
/// as a late yes would. The window's poll, once a second.
pub fn autos_reconcile(s: &mut dyn AutosHost, tx: &mut Tx) {
    for (key, ticket, request) in s.autos().calls.unknown() {
        let Some(reply) = s.engine().and_then(|e| e.request_done(&request)).cloned() else { continue };
        if s.autos_mut().calls.confirmed(&key, ticket) {
            autos_done(s, &key, reply, tx);
        }
    }
}

/// What follows a command that the engine did: the selection, the editor, the Saved event.
fn autos_done(s: &mut dyn AutosHost, key: &str, reply: Reply, tx: &mut Tx) {
    let (kind, rest) = key.split_once(':').unwrap_or((key, ""));
    match (kind, reply) {
        ("save", Reply::Created { definition }) => autos_saved(s, *definition, tx),
        ("save-override", _) => autos_event(s, mode::Event::Saved, tx),
        ("duplicate", Reply::Created { definition }) => {
            let copy = definition.id.clone();
            s.autos_mut().selected = Some(copy.clone());
            autos_event(s, mode::Event::Edit { id: copy }, tx);
        }
        ("delete", _) => {
            if s.autos().selected.as_deref() == Some(rest) {
                s.autos_mut().selected = None;
            }
        }
        ("forget", _) => s.autos_mut().selected = None,
        _ => {}
    }
}

thread_local! {
    /// What [`autos_groups`] last made, and the question it answered: the client's revision, the query and the workspace.
    static GROUPS: std::cell::RefCell<Option<(GroupsQuestion, Rc<Vec<model::Group>>)>> = const { std::cell::RefCell::new(None) };
}

type GroupsQuestion = (u64, String, Option<String>);

/// What the list shows now: the groups of rows for the page's query and workspace. Made once for what the engine's copy holds ([`Client::revision`]) and the question: the page is built again for a toast, a poll or an
/// agent's word, and 300 rows with their sentences are not made again each time.
pub fn autos_groups(s: &dyn AutosHost) -> Rc<Vec<model::Group>> {
    let Some(client) = s.engine() else { return Rc::new(Vec::new()) };
    let page = s.autos();
    let question = (client.revision(), page.query.text.clone(), page.workspace.clone());
    if let Some(kept) = GROUPS.with_borrow(|g| g.as_ref().filter(|(asked, _)| *asked == question).map(|(_, groups)| groups.clone())) {
        return kept;
    }
    let groups = Rc::new(model::groups(client, &model::Filter { query: question.1.clone(), workspace: question.2.clone() }));
    GROUPS.with_borrow_mut(|g| *g = Some((question, groups.clone())));
    groups
}

/// The row the inspector shows: the selected one, else the first listed.
pub fn autos_selected_row(s: &dyn AutosHost) -> Option<model::Row> {
    selected_in(s, &autos_groups(s))
}

/// The row the inspector shows among `groups`: the selected one, else the first that is the person's own (an example is shown only once it is chosen).
pub fn selected_in(s: &dyn AutosHost, groups: &[model::Group]) -> Option<model::Row> {
    let all = groups.iter().flat_map(|g| g.rows.iter());
    s.autos().selected.as_ref().and_then(|id| all.clone().find(|r| &r.id == id)).or_else(|| all.clone().find(|r| !r.example)).cloned()
}

/// The workspaces the engine knows, `(key, name)`, the one in front first.
pub fn autos_workspaces(s: &dyn AutosHost) -> Vec<(String, String)> {
    let Some(engine) = autos_engine(s) else { return Vec::new() };
    let mut list = engine.workspaces();
    list.sort_by_key(|w| !w.front);
    list.into_iter().map(|w| (w.key, w.name)).collect()
}

// ---- opening and leaving ---------------------------------------------------------------------------------------------------------------

/// "Since you were last here": the runs the engine made since `seen` (a fired, late or failed run, in any workspace) and the messages that wait for the person now. None when the page was never open
/// before (`seen` 0) or nothing happened.
pub fn autos_since(s: &dyn AutosHost, seen: Ms) -> Option<crate::Since> {
    if seen <= 0 {
        return None;
    }
    let engine = autos_engine(s)?;
    let runs = autos_workspaces(s).iter().map(|(key, _)| engine.history(key).iter().filter(|r| r.at > seen && matches!(r.outcome, rundr_automations::model::Outcome::Fired | rundr_automations::model::Outcome::Late | rundr_automations::model::Outcome::Failed)).count()).sum();
    let waiting = engine.held().len();
    (runs + waiting > 0).then_some(crate::Since { runs, waiting })
}

/// The words of "Since you were last here": `3 runs, 1 waiting for you`.
pub fn autos_since_words(since: crate::Since) -> String {
    let runs = if since.runs == 1 { "1 run".to_owned() } else { format!("{} runs", since.runs) };
    match (since.runs, since.waiting) {
        (_, 0) => runs,
        (0, w) => format!("{w} waiting for you"),
        (_, w) => format!("{runs}, {w} waiting for you"),
    }
}

/// Opens the page: for every workspace, or one workspace's own view (its key).
pub fn open_autos(s: &mut dyn AutosHost, workspace: Option<String>) {
    s.leave_other_pages();
    if !s.autos().is_open() {
        let seen = s.autos().last_here;
        s.autos_mut().since = autos_since(s, seen);
    }
    mode::step(&mut s.autos_mut().mode, mode::Event::Open);
    s.autos_mut().workspace = workspace;
    s.autos_mut().tab = Tab::Automations;
    s.autos_mut().notice = None;
    s.autos_mut().draft = None;
    s.autos_mut().customising = None;
    s.autos_mut().selected = None;
    s.autos_mut().selected = autos_selected_row(s).map(|r| r.id);
}

/// Back to the app.
pub fn close_autos(s: &mut dyn AutosHost) {
    if s.autos().is_open() {
        let now = autos_now(s);
        s.autos_mut().last_here = now;
        mode::step(&mut s.autos_mut().mode, mode::Event::Leave);
        s.autos_mut().draft = None;
        s.autos_mut().customising = None;
        s.autos_mut().query = rune::TextEdit::new("");
    }
}

/// The workspace key of a space, where the engine knows it.
pub fn autos_key_of_space(s: &dyn AutosHost, space: &str) -> Option<String> {
    s.workspace_key(space)
}

// ---- the machine --------------------------------------------------------------------------------------------------------------------------

/// Something the person did: the machine decides, and what it asks for is done here.
pub fn autos_event(s: &mut dyn AutosHost, event: mode::Event, tx: &mut Tx) {
    let effects = mode::step(&mut s.autos_mut().mode, event);
    for effect in effects {
        match effect {
            Effect::OpenEditor(id) => autos_open_editor(s, id),
            Effect::CloseEditor => {
                s.autos_mut().draft = None;
                s.autos_mut().customising = None;
            }
            Effect::AskAgent => describe::send(s, tx),
            Effect::Try { id, sample } => trial::work_out(s, &id, sample),
            Effect::Delete(id) => autos_delete(s, &id),
            Effect::RunNow { id, sample, workspace } => autos_run_now(s, &id, sample, workspace),
            Effect::Forget(workspace) => autos_forget(s, &workspace),
            Effect::Resume(id) => autos_resume(s, &id),
            Effect::Focus(key) => tx.focus(key, false),
        }
    }
}

// ---- the form ----------------------------------------------------------------------------------------------------------------------------

pub(crate) fn zone() -> String {
    rundr_automations::time::system_zone()
}

pub(crate) fn autos_open_editor(s: &mut dyn AutosHost, id: Option<String>) {
    let default_mode = autos_engine(s).map_or(Mode::Hold, |e| e.settings().default_mode);
    let directory = s.autos().workspace.as_ref().and_then(|k| autos_engine(s)?.workspaces().into_iter().find(|w| &w.key == k).map(|w| w.directory));
    let draft = match &id {
        None => Draft::new(directory, default_mode, &zone()),
        Some(id) => match autos_engine(s).and_then(|e| e.definitions().iter().find(|d| &d.id == id).cloned()) {
            Some(def) => Draft::of(&def, &zone()),
            None => return,
        },
    };
    s.autos_mut().customising = None;
    autos_put_draft(s, draft);
}

pub(crate) fn autos_put_draft(s: &mut dyn AutosHost, draft: Draft) {
    let last_real = draft.id.as_ref().and_then(|id| autos_last_real(s, id));
    s.autos_mut().opened_with = draft.snapshot();
    s.autos_mut().draft = Some(Box::new(draft));
    s.autos_mut().test = Test { sample: 0, last_real, result: None, stamp: String::new() };
    autos_recheck(s);
}

/// "Last real event": the newest event this automation was run on, with its data, from its history.
pub(crate) fn autos_last_real(s: &dyn AutosHost, id: &str) -> Option<Event> {
    let engine = autos_engine(s)?;
    let lines = model::history(engine, &autos_workspaces(s), Some(id));
    for line in lines.iter() {
        let runs = engine.history(&autos_workspaces(s).iter().find(|(_, n)| *n == line.workspace)?.0);
        let run = runs.iter().rev().find(|r| r.at == line.at && r.automation == id)?;
        if let (Some(kind), Some(data)) = (&run.kind, &run.data)
            && let Some((server, event)) = kind.split_once('.')
        {
            return Some(Event { id: run.event.clone().unwrap_or_default(), server: server.to_owned(), event: event.to_owned(), time: run.at, data: data.clone() });
        }
    }
    None
}

/// Whether the form differs from what it was opened with.
pub(crate) fn autos_dirty(s: &dyn AutosHost) -> bool {
    s.autos().draft.as_ref().is_some_and(|d| d.snapshot() != s.autos().opened_with)
}

/// The form changed: it is checked again (the problems under its fields, the script's error with its line, a timer's next runs), and a test of an older form is dropped.
pub fn autos_recheck(s: &mut dyn AutosHost) {
    let now = autos_now(s);
    let Some(d) = s.autos().draft.as_deref() else { return };
    let mut problems = match d.request() {
        Ok(_) => Vec::new(),
        Err(p) => p,
    };
    let code = match d.kind {
        Kind::Script => Some(d.script.text.clone()),
        Kind::Message if d.conds.any() => d.script_text().ok(),
        _ => None,
    };
    let script = code.and_then(|c| rundr_automations::script::check(&c).err());
    if let Some(why) = &script
        && !problems.iter().any(|p| p.field == Field::Script)
    {
        problems.push(draft::Problem { field: Field::Script, text: why.clone() });
    }
    for p in problems.iter_mut().filter(|p| p.field == Field::Script) {
        p.text = words::script_error(&p.text);
    }
    let runs = d.next_runs(now);
    let stamp = d.snapshot();
    let valid = problems.is_empty();
    s.autos_mut().checked = Checked { problems, runs, valid };
    if s.autos().test.stamp != stamp {
        s.autos_mut().test.result = None;
    }
}

/// A field of the form was changed by a press or an edit.
pub(crate) fn autos_changed(s: &mut dyn AutosHost) {
    autos_recheck(s);
}

/// Saves the form: the engine validates and writes it; a refusal stays with the form (its inline error, with "Try again"). A workspace's version of a global automation is saved as its override.
pub fn autos_save(s: &mut dyn AutosHost, tx: &mut Tx) {
    let Some(d) = s.autos().draft.as_deref().cloned() else { return };
    if let Some(ws) = s.autos().customising.clone() {
        return autos_save_override(s, &d, &ws, tx);
    }
    let request: Request = match d.request() {
        Ok(r) => r,
        Err(_) => {
            autos_recheck(s);
            return;
        }
    };
    let workspace_name = autos_workspaces(s).into_iter().find(|(k, _)| Some(k) == s.autos().workspace.as_ref()).map(|(_, n)| n).unwrap_or_default();
    let command = match &d.id {
        Some(id) => Command::Update { id: id.clone(), request, source: Source::User, workspace_name },
        None => Command::Create { directory: request.directory.clone(), request, source: Source::User, workspace_name, paused: false },
    };
    autos_send(s, calls::keys::save(), command);
}

/// The engine made or changed the automation: what the form's save does next. The shell command the person approved in this form is approved (the only place a command is approved), the automation is
/// the one shown, and the form closes.
fn autos_saved(s: &mut dyn AutosHost, definition: rundr_automations::model::Definition, tx: &mut Tx) {
    let id = definition.id.clone();
    let approve = matches!(definition.action, Action::Shell { .. }) && s.autos().draft.as_deref().is_some_and(|d| d.shell_approved);
    if approve {
        autos_send(s, calls::keys::approve(&id), Command::ApproveShell { id: id.clone() });
    }
    s.autos_mut().saved = Some((id.clone(), definition.name.clone()));
    s.autos_mut().selected = Some(id);
    autos_event(s, mode::Event::Saved, tx);
}

/// An automation saved for a workspace it cannot work in (another machine's, for a source rundr reads on this computer only) says so now, with the engine's own reason, not only in the list.
pub(crate) fn autos_unavailable_notice(s: &mut dyn AutosHost, id: &str, name: &str) {
    let Some(engine) = autos_engine(s) else { return };
    let mut reasons: Vec<String> = Vec::new();
    for w in engine.workspaces() {
        if let Some(why) = engine.list(&w.key).into_iter().find(|i| i.id == id).and_then(|i| i.unavailable).filter(|w| w.starts_with("not available")) && !reasons.contains(&why) {
            reasons.push(why);
        }
    }
    if !reasons.is_empty() {
        s.toast("Automations", &format!("\u{201c}{name}\u{201d} is saved, but it is {}", reasons.join("; ")), false);
    }
}

pub(crate) fn autos_save_override(s: &mut dyn AutosHost, d: &Draft, ws: &str, _tx: &mut Tx) {
    let Some(id) = d.id.clone() else { return };
    let action = match d.action() {
        Ok(a) => a,
        Err(p) => return autos_say(s, p.text),
    };
    let was_off = autos_engine(s).is_some_and(|e| e.overrides().iter().any(|o| o.automation == id && o.workspace == ws && o.disabled));
    let to = match &action {
        Action::Prompt { to, .. } | Action::Code { to, .. } => to.clone(),
        Action::Shell { .. } => None,
    };
    let ov = Override { automation: id.clone(), workspace: ws.to_owned(), disabled: was_off, action: Some(action), to, mode: Some(d.mode) };
    autos_send(s, calls::keys::save_override(&id, ws), Command::SetOverride { ov });
}

// ---- what the rows do ----------------------------------------------------------------------------------------------------------------------

/// Pauses an automation: in every workspace, or, from a workspace's own view of a global one, in that workspace.
pub(crate) fn autos_pause(s: &mut dyn AutosHost, id: &str) {
    let ws = autos_scope_ws(s, id);
    autos_send(s, calls::keys::pause(id, ws.as_deref()), Command::Pause { id: id.to_owned(), workspace: ws });
}

/// "Resume" as a person presses it: an automation that sends asks first (the agent then acts without them), every other resumes at once. No key or palette command resumes one.
pub fn autos_resume_ask(s: &mut dyn AutosHost, id: &str, tx: &mut Tx) {
    let enter = autos_engine(s).is_some_and(|e| e.definitions().iter().any(|d| d.id == id && d.mode == Mode::Send) || e.overrides().iter().any(|o| o.automation == id && o.mode == Some(Mode::Send)));
    if enter {
        autos_event(s, mode::Event::AskResume { id: id.to_owned() }, tx);
    } else {
        autos_resume(s, id);
    }
}

/// Resumes: the definition when it is paused as a whole (or waits for review), else the workspaces that paused it.
pub(crate) fn autos_resume(s: &mut dyn AutosHost, id: &str) {
    let Some(engine) = autos_engine(s) else { return };
    let Some(def) = engine.definitions().iter().find(|d| d.id == id).cloned() else { return };
    let whole = def.status == Status::Paused || def.approval.is_some() || engine.is_flagged(id);
    let targets: Vec<Option<String>> = if whole {
        vec![None]
    } else {
        let own = s.autos().workspace.clone();
        engine.workspaces().into_iter().filter(|w| own.as_ref().is_none_or(|k| &w.key == k)).filter(|w| engine.list(&w.key).iter().any(|i| i.id == id && i.status == Status::Paused)).map(|w| Some(w.key)).collect()
    };
    for ws in targets {
        autos_send(s, calls::keys::resume(id, ws.as_deref()), Command::Resume { id: id.to_owned(), workspace: ws });
    }
}

/// The workspace a pause or resume is for: the page's own workspace when the automation is global and the page is one workspace's view.
pub(crate) fn autos_scope_ws(s: &dyn AutosHost, id: &str) -> Option<String> {
    let ws = s.autos().workspace.clone()?;
    let engine = autos_engine(s)?;
    let def = engine.definitions().iter().find(|d| d.id == id)?;
    (def.scope == rundr_automations::model::Scope::All).then_some(ws)
}

pub(crate) fn autos_delete(s: &mut dyn AutosHost, id: &str) {
    autos_send(s, calls::keys::delete(id), Command::Delete { id: id.to_owned() });
}

/// "Duplicate": a paused copy, opened in the editor once the engine made it.
pub(crate) fn autos_duplicate(s: &mut dyn AutosHost, id: &str, _tx: &mut Tx) {
    autos_send(s, calls::keys::duplicate(id), Command::Duplicate { id: id.to_owned() });
}

/// The samples "Run now" offers for an automation: the one its trigger waits for first, then one per kind; none for a timer's.
pub(crate) fn autos_run_samples(s: &dyn AutosHost, id: &str) -> Vec<(String, Event)> {
    let now = autos_now(s);
    let Some(def) = autos_engine(s).and_then(|e| e.definitions().iter().find(|d| d.id == id).cloned()) else { return Vec::new() };
    match &def.trigger {
        rundr_automations::model::Trigger::Event { .. } => draft::samples(Some(&def.trigger), now),
        _ => Vec::new(),
    }
}

/// "Run now" asks first: the sample and the workspace are chosen in its dialog.
pub fn autos_ask_run(s: &mut dyn AutosHost, id: &str, tx: &mut Tx) {
    s.autos_mut().run_samples = autos_run_samples(s, id);
    s.autos_mut().run_query = rune::TextEdit::new("");
    let workspace = s.autos().workspace.clone().or_else(|| autos_workspaces(s).into_iter().next().map(|(k, _)| k));
    autos_event(s, mode::Event::AskRun { id: id.to_owned(), workspace }, tx);
}

/// "Deliver now" on a message that waits to be delivered to a workspace's terminal: the workspace comes to the front (the page closes, and the terminal is in view when the message lands), and
/// what waits there is asked for at once: the minute between messages and the wait after a failed typing no longer hold it. What the person typed in that terminal a moment ago still does.
pub(crate) fn autos_deliver_now(s: &mut dyn AutosHost, workspace: &str, tx: &mut Tx) {
    if let Some(space) = s.auto_space(workspace) {
        s.run("space.select", serde_json::json!({ "id": space }), tx);
        close_autos(s);
    }
    autos_send(s, calls::keys::deliver(workspace), Command::DeliverNow { workspace: workspace.to_owned() });
}

/// "Show terminal" on a message that waits because something on the terminal is in the way: the terminal that has the message waiting comes to the front, the page closes. Nothing is sent.
pub(crate) fn autos_show_terminal(s: &mut dyn AutosHost, workspace: &str, tx: &mut Tx) {
    match s.auto_waiting_terminal(workspace) {
        Some(address) => {
            s.run("agent.focus", serde_json::json!({ "terminal": address }), tx);
            close_autos(s);
        }
        None => autos_say(s, "There is no agent terminal in that space to show"),
    }
}

/// "Why isn't it typing?": the panel of what rundr sees in the terminal that has the message waiting.
pub fn autos_why(s: &mut dyn AutosHost, workspace: &str, tx: &mut Tx) {
    match s.auto_waiting_terminal(workspace) {
        Some(address) => s.why_open(&address, tx),
        None => autos_say(s, "There is no agent terminal in that space to look at"),
    }
}

/// "Skip this event": the message of `id` that waits in `workspace` is passed over (recorded as skipped, its event consumed).
pub(crate) fn autos_skip_waiting(s: &mut dyn AutosHost, id: &str, workspace: &str) {
    autos_send(s, calls::keys::skip(id, workspace), Command::SkipWaiting { id: id.to_owned(), workspace: workspace.to_owned() });
}

/// "Run now" on a row, after its dialog chose the sample and the workspace (`workspace` none: the one the engine has in front).
pub fn autos_run_now(s: &mut dyn AutosHost, id: &str, sample: usize, workspace: Option<String>) {
    let event = s.autos().run_samples.get(sample).map(|(_, e)| e.clone());
    let Some(ws) = workspace.or_else(|| autos_workspaces(s).into_iter().next().map(|(k, _)| k)) else { return autos_say(s, "There is no space to run it in") };
    autos_run(s, id, ws, event);
}

/// "Run: <name>" from the palette or a key: no event (nothing a dialog loaded for another automation) in `workspace`, the workspace of the space in front; none in front says so.
pub fn autos_run_by_hand(s: &mut dyn AutosHost, id: &str, workspace: Option<String>) {
    let Some(ws) = workspace else { return autos_say(s, "There is no space in front to run it in: open a space first") };
    autos_run(s, id, ws, None);
}

/// Asks the engine to run `id` in `ws` for the person at this window: its question, if the script asks one, opens here at once ([`crate::ask::WAITED_FOR`]).
fn autos_run(s: &mut dyn AutosHost, id: &str, ws: String, event: Option<Event>) {
    let now = s.now_ms();
    s.autos_mut().started = Some((id.to_owned(), now));
    autos_send(s, calls::keys::run_now(id), Command::RunNow { id: id.to_owned(), workspace: ws, event });
}

/// A workspace's overrides, own automations, state and history are deleted.
pub fn autos_forget(s: &mut dyn AutosHost, workspace: &str) {
    s.autos_mut().traces.seen.remove(workspace);
    autos_send(s, calls::keys::forget(workspace), Command::ForgetWorkspace { workspace: workspace.to_owned() });
}

/// The workspace key of a space whose folder no other space shares (what closing it may forget), where the engine knows it.
pub fn autos_space_key(s: &dyn AutosHost, space: &str) -> Option<String> {
    let key = s.workspace_key(space)?;
    let shared = s.space_ids().iter().any(|id| id != space && s.workspace_key(id).as_deref() == Some(key.as_str()));
    (!shared).then_some(key)
}

/// The line the "Close space?" confirm adds when the space has automations of its own or overrides of global ones: they are deleted with it.
pub fn autos_space_forgetting(s: &dyn AutosHost, space: &str) -> Option<String> {
    let key = autos_space_key(s, space)?;
    let (own, overrides) = autos_engine(s)?.forgettable(&key);
    if own + overrides == 0 {
        return None;
    }
    let plural = |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    Some(format!("Its automations go with it: {}, {}, with what they remember and their history.", plural(own, "automation of its own", "automations of its own"), plural(overrides, "override of a global one", "overrides of global ones")))
}

// ---- a workspace's layer ---------------------------------------------------------------------------------------------------------------

/// Switches a global automation off (or on again) for one workspace: its override keeps everything else it had.
pub fn autos_switch(s: &mut dyn AutosHost, id: &str, workspace: &str, off: bool) {
    let Some(engine) = autos_engine(s) else { return };
    let mut ov = engine.overrides().iter().find(|o| o.automation == id && o.workspace == workspace).cloned().unwrap_or(Override { automation: id.to_owned(), workspace: workspace.to_owned(), disabled: false, action: None, to: None, mode: None });
    ov.disabled = off;
    autos_send(s, calls::keys::override_of(id, workspace), Command::SetOverride { ov });
}

/// "Reset to global": the workspace's own version goes, the switch with it.
pub fn autos_reset(s: &mut dyn AutosHost, id: &str, workspace: &str) {
    let ov = Override { automation: id.to_owned(), workspace: workspace.to_owned(), disabled: false, action: None, to: None, mode: None };
    autos_send(s, calls::keys::override_of(id, workspace), Command::SetOverride { ov });
}

/// "Customise for this workspace": the form of the global automation, as this workspace sees it, whose save is the workspace's override.
pub fn autos_customise(s: &mut dyn AutosHost, id: &str, workspace: &str, tx: &mut Tx) {
    let Some(engine) = autos_engine(s) else { return };
    let Some(def) = engine.definitions().iter().find(|d| d.id == id).cloned() else { return };
    let info = engine.list(workspace).into_iter().find(|i| i.id == id);
    let mut d = Draft::of(&def, &zone());
    if let Some(info) = info {
        // As this workspace sees it: its override applied.
        let seen = rundr_automations::model::Definition { action: info.action.clone(), mode: info.mode, ..def.clone() };
        d = Draft::of(&seen, &zone());
    }
    autos_event(s, mode::Event::Edit { id: id.to_owned() }, tx);
    s.autos_mut().customising = Some(workspace.to_owned());
    autos_put_draft(s, d);
}

// ---- the Settings of the automations -----------------------------------------------------------------------------------------------------

/// The settings of the automations as the page shows them: the engine's, and **while a change waits for the engine's answer the changed ones** (the store is the truth and the engine only has to notice: a
/// switch does not jump back and forth). A refused change shows the engine's again, with its error.
pub fn autos_settings(s: &dyn AutosHost) -> Settings {
    if let Some(Command::ApplySettings { settings }) = s.autos().calls.waiting_for(&calls::keys::settings()) {
        return settings.clone();
    }
    autos_engine(s).map(|e| e.settings().clone()).unwrap_or_default()
}

/// Whether a change of the settings waits for the engine: their controls are disabled.
pub fn autos_settings_busy(s: &dyn AutosHost) -> bool {
    s.autos().calls.is_pending(&calls::keys::settings())
}

/// Changes the Settings of the automations and applies them at once.
pub fn autos_set_settings(s: &mut dyn AutosHost, change: impl FnOnce(&mut Settings)) {
    let mut settings = autos_settings(s);
    change(&mut settings);
    autos_send(s, calls::keys::settings(), Command::ApplySettings { settings });
}

/// "Pause all automations" / "Resume all automations": the master switch.
pub fn autos_run_all(s: &mut dyn AutosHost, on: bool) {
    autos_set_settings(s, |s| s.run = on);
}

// ---- the Test panel ------------------------------------------------------------------------------------------------------------------------

/// The samples the Test panel offers for the form's trigger: one per kind (the form's first), then "Last real event" where this automation has one.
pub fn autos_test_samples(s: &dyn AutosHost) -> Vec<(String, Event)> {
    let Some(d) = s.autos().draft.as_deref() else { return Vec::new() };
    if d.family != draft::Family::Event {
        return Vec::new();
    }
    let mut samples = draft::samples(d.trigger().ok().as_ref(), autos_now(s));
    if let Some(real) = &s.autos().test.last_real {
        samples.push(("Last real event".to_owned(), real.clone()));
    }
    samples
}

/// Runs the form's automation over the picked sample, as a real run would prepare it, and keeps what it would do. Nothing is sent, started, shown or saved.
pub fn autos_test(s: &mut dyn AutosHost, tx: &mut Tx) {
    let Some(d) = s.autos().draft.as_deref().cloned() else { return };
    let _ = tx;
    let action = match d.action() {
        Ok(a) => a,
        Err(p) => {
            s.autos_mut().checked.problems.push(p);
            return;
        }
    };
    let samples = autos_test_samples(s);
    let event = samples.get(s.autos().test.sample.min(samples.len().saturating_sub(1))).map(|(_, e)| e.clone());
    let to = match &action {
        Action::Prompt { to, .. } | Action::Code { to, .. } => to.clone(),
        Action::Shell { .. } => None,
    };
    let (name, repo, branch) = autos_front_words(s);
    let preview = preview::test(Trial { name: d.name.text.trim(), action: &action, mode: d.mode, to: to.as_ref(), creator: d.session_id.as_deref(), event, state: None, runs: 0, space: Space { name, repo, branch, away_minutes: None }, now: autos_now(s) });
    s.autos_mut().test.result = Some(preview);
    s.autos_mut().test.stamp = d.snapshot();
}

/// What a test tells a script of the workspace it runs in: the front workspace's name, repository and branch.
pub(crate) fn autos_front_words(s: &dyn AutosHost) -> (String, String, String) {
    match autos_engine(s).and_then(|e| e.workspaces().into_iter().find(|w| w.front)) {
        Some(w) => (w.name, w.repo, w.branch),
        None => ("example".to_owned(), "example".to_owned(), "main".to_owned()),
    }
}

// ---- the words of the page ---------------------------------------------------------------------------------------------------------------

/// When the times the list shows next read differently (`rundr_ui::when::soonest_change`: the minute a "just now" turns, the hour a "3 h ago" does): the poll draws the page again at that instant and not before.
pub(crate) fn autos_times_due(s: &dyn AutosHost) -> Ms {
    let now = autos_now(s);
    let mut times = trace::times(s);
    if s.autos().is_open() {
        times.extend(autos_groups(s).iter().flat_map(|g| g.rows.iter()).flat_map(|r| [r.last, r.next]).flatten());
    }
    rundr_ui::when::soonest_change(times, now).map_or(Ms::MAX, |wait| now.saturating_add(wait.as_millis() as Ms))
}

/// The keyboard goes back to the element a dialog that closed without a `Tx` (Escape, a press outside) was opened from. True when it did.
pub fn autos_refocus(s: &mut dyn AutosHost, tx: &mut Tx) -> bool {
    let Some(key) = s.autos_mut().refocus.take() else { return false };
    tx.focus(key, false);
    true
}

/// The window's poll: true when something the page shows reads differently now (a relative time, a check mark that went back to the copy icon).
pub fn autos_tick(s: &mut dyn AutosHost) -> bool {
    let mut marks = false;
    // A command that was not answered in time is the row's failure now.
    let now = secs(s);
    marks |= s.autos_mut().calls.tick(now);
    // An automation saved a moment ago: once the engine's copy has it, a workspace it cannot work in is said.
    if let Some((id, name)) = s.autos().saved.clone() && autos_engine(s).is_some_and(|e| e.definition_of(&id).is_some()) {
        s.autos_mut().saved = None;
        autos_unavailable_notice(s, &id, &name);
        marks = true;
    }
    trace::saw(s);
    let due = autos_times_due(s);
    let changed = autos_now(s) >= s.autos().seen;
    s.autos_mut().seen = due;
    marks || changed
}

/// The terminal an `automations.held_send`, `held_edit` or `held_discard` is about, as `(workspace, terminal)`, or none where nothing is held for the one that has the keyboard (`focused`). A press that
/// names its message (the row, the pane's strip, the confirm that follows) carries both `workspace` and `terminal`: they are checked **before anything is asked or done**, and name a terminal only when a
/// message is held for exactly that terminal in exactly that workspace, so that no script or command-socket call can act on what is not held. One of the two alone is refused.
pub fn autos_held_target(s: &dyn AutosHost, name: &str, workspace: Option<&str>, terminal: Option<&str>, focused: Option<&str>) -> Result<Option<(String, String)>, String> {
    let held_for = |terminal: &str| s.engine().and_then(|client| client.held_for(terminal));
    match (workspace, terminal) {
        (Some(workspace), Some(terminal)) => match s.engine().and_then(|client| client.held_of(workspace, terminal)) {
            Some(h) => Ok(Some((h.workspace, h.terminal))),
            None => Err(format!("{name}: nothing is held for {terminal} in {workspace}; it may have been sent, edited or discarded already")),
        },
        (None, None) => Ok(focused.and_then(held_for).map(|h| (h.workspace, h.terminal))),
        _ => Err(format!("{name}: give workspace and terminal together, or neither (the terminal that has the keyboard)")),
    }
}

/// What a press on Send, Edit or Discard of the message held for `terminal` carries: the stamp ([`rundr_automations::engine::stamp`]) of what the person was shown. `shown` is the stamp the strip or the row
/// was drawn with (or a script's `held`); none: what the window holds now. A `shown` that is not what the window holds is refused here in the engine's words, at once and to the caller; one the window's copy still
/// agrees with is checked again by the engine, which may know of a message the window does not yet. None when the window holds nothing for the terminal.
pub fn autos_held_asked(s: &dyn AutosHost, action: &str, workspace: &str, terminal: &str, shown: Option<&str>) -> Result<Option<String>, String> {
    let now = autos_held_stamp(s, workspace, terminal);
    match (shown, now) {
        (Some(shown), Some(now)) if shown != now => Err(match action {
            "automations.held_send" => HeldAction::SendAsked(String::new()),
            "automations.held_edit" => HeldAction::EditAsked(String::new()),
            _ => HeldAction::DiscardAsked(String::new()),
        }
        .changed_words()
        .to_owned()),
        (shown, now) => Ok(shown.map(str::to_owned).or(now)),
    }
}

/// "Send" on a message held for a terminal (the pane's header, the workspace's row, the page): everything held for that terminal goes together as one `terminal.send`, never forced, and only if it is what
/// `asked` says (the stamp of what the strip or the row showed); none: whatever is held when the engine gets it.
pub fn autos_held_send(s: &mut dyn AutosHost, workspace: &str, terminal: &str, asked: Option<&str>) {
    let action = asked.map_or(HeldAction::Send, |a| HeldAction::SendAsked(a.to_owned()));
    autos_send(s, calls::keys::held(terminal), Command::Held { workspace: workspace.to_owned(), terminal: terminal.to_owned(), action });
}

/// "Edit" on a message held for a terminal: a small dialog with its text first, if it is what `asked` says; nothing is sent until its own Send.
pub fn autos_held_edit(s: &mut dyn AutosHost, workspace: &str, terminal: &str, asked: Option<&str>, tx: &mut Tx) {
    s.held_edit(workspace, terminal, asked, tx);
}

/// The person pressed "Discard" on a message held for a terminal: the window asks first (`automations.held_discard` opens its confirm, and does this once it is said yes). `asked`: what the strip or the
/// row showed.
pub fn autos_held_discard_ask(s: &mut dyn AutosHost, workspace: &str, terminal: &str, asked: &str, tx: &mut Tx) {
    s.run("automations.held_discard", serde_json::json!({ "workspace": workspace, "terminal": terminal, "held": asked }), tx);
}

/// What is held for `terminal` in `workspace` as a press names it ([`rundr_automations::engine::stamp`]): the window's read copy at the time of the question.
pub fn autos_held_stamp(s: &dyn AutosHost, workspace: &str, terminal: &str) -> Option<String> {
    Some(rundr_automations::engine::stamp(&s.engine()?.held_of(workspace, terminal)?.items))
}

/// The yes of the Discard confirm: the command carries what the person was asked about (`asked`, the confirm's stamp) and the engine drops what is held only if it is that (it checks its own state, which the
/// window's copy may trail), saying why when it is not. No stamp: the call said `confirmed` itself (a script or a key binding that means it).
pub fn autos_held_discard_confirmed(s: &mut dyn AutosHost, workspace: &str, terminal: &str, asked: Option<&str>) {
    let action = asked.map_or(HeldAction::Discard, |a| HeldAction::DiscardAsked(a.to_owned()));
    autos_send(s, calls::keys::held(terminal), Command::Held { workspace: workspace.to_owned(), terminal: terminal.to_owned(), action });
}

/// "Discard" on a message held for a terminal, with no question asked about it: it is dropped, and the history says so.
pub fn autos_held_discard(s: &mut dyn AutosHost, workspace: &str, terminal: &str) {
    autos_held_discard_confirmed(s, workspace, terminal, None);
}

/// "Add the shipped automations" in the empty state: the defaults the file lacks, paused.
pub(crate) fn autos_restore_defaults(s: &mut dyn AutosHost) {
    autos_send(s, calls::keys::defaults(), Command::RestoreDefaults);
}

/// A key while the page is open and no menu or dialog has the keys: Escape clears the search, then leaves the editor (asking when it changed), then the page.
pub fn autos_key(s: &mut dyn AutosHost, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if !s.autos().is_open() || ev.key != Key::Escape || ev.mods != Mods::default() {
        return false;
    }
    match &s.autos().mode {
        mode::State::Editing { .. } => {
            let dirty = autos_dirty(s);
            autos_event(s, mode::Event::Close { dirty }, tx);
        }
        mode::State::Browsing => {
            if !s.autos().query.text.is_empty() {
                s.autos_mut().query = rune::TextEdit::new("");
            } else if s.autos().show_detail {
                s.autos_mut().show_detail = false;
            } else {
                close_autos(s);
            }
        }
        // A dialog's own Escape closes it.
        _ => return false,
    }
    true
}

