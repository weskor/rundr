//! What the page does to the engine and to itself: opening and closing, the form (open, check, save), pause, resume, delete, duplicate, run now, the per-workspace layer, the Settings of the
//! automations, and the Test panel. Each carries the engine's answer out through the window's own loop (`Rundr::auto_apply`), and says a refusal in a toast.

use rundr_automations::engine::Engine;
use rundr_automations::model::{Action, Event, Mode, Ms, Override, Request, Settings, Source, Status};
use rundr_automations::preview::{self, Test as Trial};
use rundr_automations::script::Space;
use rune::{Key, KeyEvent, Mods, Tx};

use super::draft::{self, Draft, Field, Kind};
use super::mode::{self, Effect};
use super::{Checked, Tab, Test, mark, model, words};
use crate::state::Rundr;

impl Rundr {
    pub fn autos_engine(&self) -> Option<&Engine> {
        self.automations.as_ref().map(|a| &a.engine)
    }

    pub(crate) fn autos_engine_mut(&mut self) -> Option<&mut Engine> {
        self.automations.as_mut().map(|a| &mut a.engine)
    }

    /// The page's clock: the window's (a scene or a test pins it so the times read the same in every render).
    pub fn autos_now(&self) -> Ms {
        self.activity_clock.now() as Ms
    }

    fn autos_say(&mut self, why: impl Into<String>) {
        self.toast("Automations", why, true, None);
    }

    /// What the list shows now: the groups of rows for the page's query and workspace.
    pub fn autos_groups(&self) -> Vec<model::Group> {
        match self.autos_engine() {
            Some(engine) => model::groups(engine, &model::Filter { query: self.autos.query.text.clone(), workspace: self.autos.workspace.clone() }),
            None => Vec::new(),
        }
    }

    /// The row the inspector shows: the selected one, else the first listed.
    pub fn autos_selected_row(&self) -> Option<model::Row> {
        let groups = self.autos_groups();
        let all = groups.iter().flat_map(|g| g.rows.iter());
        self.autos.selected.as_ref().and_then(|id| all.clone().find(|r| &r.id == id)).or_else(|| all.clone().next()).cloned()
    }

    /// The workspaces the engine knows, `(key, name)`, the one in front first.
    pub fn autos_workspaces(&self) -> Vec<(String, String)> {
        let Some(engine) = self.autos_engine() else { return Vec::new() };
        let mut list = engine.workspaces();
        list.sort_by_key(|w| !w.front);
        list.into_iter().map(|w| (w.key, w.name)).collect()
    }

    // ---- opening and leaving ---------------------------------------------------------------------------------------------------------------

    /// Opens the page: for every workspace, or one workspace's own view (its key).
    pub fn open_autos(&mut self, workspace: Option<String>) {
        self.close_settings();
        mode::step(&mut self.autos.mode, mode::Event::Open);
        self.autos.workspace = workspace;
        self.autos.tab = Tab::Automations;
        self.autos.notice = None;
        self.autos.draft = None;
        self.autos.customising = None;
        self.autos.selected = self.autos_groups().first().and_then(|g| g.rows.first()).map(|r| r.id.clone());
    }

    /// Back to the app.
    pub fn close_autos(&mut self) {
        if self.autos.is_open() {
            mode::step(&mut self.autos.mode, mode::Event::Leave);
            self.autos.draft = None;
            self.autos.customising = None;
            self.autos.query = rune::TextEdit::new("");
        }
    }

    /// The workspace key of a space, where the engine knows it.
    pub fn autos_key_of_space(&self, space: &str) -> Option<String> {
        self.automations.as_ref()?.workspace_key(space)
    }

    // ---- the machine --------------------------------------------------------------------------------------------------------------------------

    /// Something the person did: the machine decides, and what it asks for is done here.
    pub fn autos_event(&mut self, event: mode::Event, tx: &mut Tx) {
        let effects = mode::step(&mut self.autos.mode, event);
        for effect in effects {
            match effect {
                Effect::OpenEditor(id) => self.autos_open_editor(id),
                Effect::CloseEditor => {
                    self.autos.draft = None;
                    self.autos.customising = None;
                }
                Effect::Delete(id) => self.autos_delete(&id),
                Effect::RunNow { id, sample, workspace } => self.autos_run_now(&id, sample, workspace),
                Effect::Forget(workspace) => self.autos_forget(&workspace),
                Effect::Resume(id) => self.autos_resume(&id),
                Effect::Focus(key) => tx.focus(key, false),
            }
        }
    }

    // ---- the form ----------------------------------------------------------------------------------------------------------------------------

    fn zone(&self) -> String {
        rundr_automations::time::system_zone()
    }

    fn autos_open_editor(&mut self, id: Option<String>) {
        let default_mode = self.autos_engine().map_or(Mode::Wait, |e| e.settings().default_mode);
        let directory = self.autos.workspace.as_ref().and_then(|k| self.autos_engine()?.workspaces().into_iter().find(|w| &w.key == k).map(|w| w.directory));
        let draft = match &id {
            None => Draft::new(directory, default_mode, &self.zone()),
            Some(id) => match self.autos_engine().and_then(|e| e.definitions().iter().find(|d| &d.id == id).cloned()) {
                Some(def) => Draft::of(&def, &self.zone()),
                None => return,
            },
        };
        self.autos.customising = None;
        self.autos_put_draft(draft);
    }

    fn autos_put_draft(&mut self, draft: Draft) {
        let last_real = draft.id.as_ref().and_then(|id| self.autos_last_real(id));
        self.autos.opened_with = draft.snapshot();
        self.autos.draft = Some(Box::new(draft));
        self.autos.test = Test { sample: 0, last_real, result: None, stamp: String::new() };
        self.autos_recheck();
    }

    /// "Last real event": the newest event this automation was run on, with its data, from its history.
    fn autos_last_real(&self, id: &str) -> Option<Event> {
        let engine = self.autos_engine()?;
        let lines = model::history(engine, &self.autos_workspaces(), Some(id));
        for line in lines {
            let runs = engine.history(&self.autos_workspaces().iter().find(|(_, n)| *n == line.workspace)?.0);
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
    pub fn autos_dirty(&self) -> bool {
        self.autos.draft.as_ref().is_some_and(|d| d.snapshot() != self.autos.opened_with)
    }

    /// The form changed: it is checked again (the problems under its fields, the script's error with its line, a timer's next runs), and a test of an older form is dropped.
    pub fn autos_recheck(&mut self) {
        let now = self.autos_now();
        let Some(d) = self.autos.draft.as_deref() else { return };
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
        self.autos.checked = Checked { problems, runs, valid };
        if self.autos.test.stamp != stamp {
            self.autos.test.result = None;
        }
    }

    /// A field of the form was changed by a press or an edit.
    pub fn autos_changed(&mut self) {
        self.autos_recheck();
    }

    /// Saves the form: the engine validates and writes it; a refusal stays in the form. A workspace's version of a global automation is saved as its override.
    pub fn autos_save(&mut self, tx: &mut Tx) {
        let Some(d) = self.autos.draft.as_deref().cloned() else { return };
        let now = self.autos_now();
        if let Some(ws) = self.autos.customising.clone() {
            return self.autos_save_override(&d, &ws, tx);
        }
        let request: Request = match d.request() {
            Ok(r) => r,
            Err(_) => {
                self.autos_recheck();
                return;
            }
        };
        let shell = matches!(request.action, Action::Shell { .. });
        let workspace_name = self.autos_workspaces().into_iter().find(|(k, _)| Some(k) == self.autos.workspace.as_ref()).map(|(_, n)| n).unwrap_or_default();
        let result = {
            let Some(engine) = self.autos_engine_mut() else { return };
            match &d.id {
                Some(id) => engine.update(id, request.clone(), Source::User, &workspace_name, now),
                None => engine.create(request.clone(), Source::User, request.directory.as_deref(), &workspace_name, false, now),
            }
        };
        match result {
            Ok(created) => {
                let id = created.definition.id.clone();
                if shell && d.shell_approved && let Some(engine) = self.autos_engine_mut() {
                    // The person ticked "I approve this exact command" in this editor: the only place a command is approved.
                    let _ = engine.approve_shell(&id, now);
                }
                self.auto_apply(created.outputs);
                self.autos_unavailable_notice(&id, &request.name);
                self.autos.selected = Some(id);
                self.autos_event(mode::Event::Saved, tx);
            }
            Err(why) => self.autos_say(why),
        }
    }

    /// An automation saved for a workspace it cannot work in (another machine's, for a source rundr reads on this computer only) says so now, with the engine's own reason, not only in the list.
    fn autos_unavailable_notice(&mut self, id: &str, name: &str) {
        let Some(engine) = self.autos_engine() else { return };
        let mut reasons: Vec<String> = Vec::new();
        for w in engine.workspaces() {
            if let Some(why) = engine.list(&w.key).into_iter().find(|i| i.id == id).and_then(|i| i.unavailable).filter(|w| w.starts_with("not available")) && !reasons.contains(&why) {
                reasons.push(why);
            }
        }
        if !reasons.is_empty() {
            self.toast("Automations", format!("\u{201c}{name}\u{201d} is saved, but it is {}", reasons.join("; ")), false, None);
        }
    }

    fn autos_save_override(&mut self, d: &Draft, ws: &str, tx: &mut Tx) {
        let now = self.autos_now();
        let Some(id) = d.id.clone() else { return };
        let action = match d.action() {
            Ok(a) => a,
            Err(p) => return self.autos_say(p.text),
        };
        let was_off = self.autos_engine().is_some_and(|e| e.overrides().iter().any(|o| o.automation == id && o.workspace == ws && o.disabled));
        let to = match &action {
            Action::Prompt { to, .. } | Action::Code { to, .. } => to.clone(),
            Action::Shell { .. } => None,
        };
        let ov = Override { automation: id, workspace: ws.to_owned(), disabled: was_off, action: Some(action), to, mode: Some(d.mode) };
        let result = self.autos_engine_mut().map(|e| e.set_override(ov, now));
        match result {
            Some(Ok(outs)) => {
                self.auto_apply(outs);
                self.autos_event(mode::Event::Saved, tx);
            }
            Some(Err(why)) => self.autos_say(why),
            None => {}
        }
    }

    // ---- what the rows do ----------------------------------------------------------------------------------------------------------------------

    /// Pauses an automation: in every workspace, or, from a workspace's own view of a global one, in that workspace.
    pub fn autos_pause(&mut self, id: &str) {
        let now = self.autos_now();
        let ws = self.autos_scope_ws(id);
        let r = self.autos_engine_mut().map(|e| e.pause(id, ws.as_deref(), now));
        self.autos_after(r);
    }

    /// "Resume" as a person presses it: an automation that presses Enter asks first (the agent then acts without them), every other resumes at once. No key or palette command resumes one.
    pub fn autos_resume_ask(&mut self, id: &str, tx: &mut Tx) {
        let enter = self.autos_engine().is_some_and(|e| e.definitions().iter().any(|d| d.id == id && d.mode == Mode::Enter) || e.overrides().iter().any(|o| o.automation == id && o.mode == Some(Mode::Enter)));
        if enter {
            self.autos_event(mode::Event::AskResume { id: id.to_owned() }, tx);
        } else {
            self.autos_resume(id);
        }
    }

    /// Resumes: the definition when it is paused as a whole (or waits for review), else the workspaces that paused it.
    pub fn autos_resume(&mut self, id: &str) {
        let now = self.autos_now();
        let Some(engine) = self.autos_engine() else { return };
        let Some(def) = engine.definitions().iter().find(|d| d.id == id).cloned() else { return };
        let whole = def.status == Status::Paused || def.approval.is_some() || engine.is_flagged(id);
        let targets: Vec<Option<String>> = if whole {
            vec![None]
        } else {
            let own = self.autos.workspace.clone();
            engine.workspaces().into_iter().filter(|w| own.as_ref().is_none_or(|k| &w.key == k)).filter(|w| engine.list(&w.key).iter().any(|i| i.id == id && i.status == Status::Paused)).map(|w| Some(w.key)).collect()
        };
        for ws in targets {
            let r = self.autos_engine_mut().map(|e| e.resume(id, ws.as_deref(), now));
            self.autos_after(r);
        }
    }

    /// The workspace a pause or resume is for: the page's own workspace when the automation is global and the page is one workspace's view.
    fn autos_scope_ws(&self, id: &str) -> Option<String> {
        let ws = self.autos.workspace.clone()?;
        let engine = self.autos_engine()?;
        let def = engine.definitions().iter().find(|d| d.id == id)?;
        (def.scope == rundr_automations::model::Scope::All).then_some(ws)
    }

    fn autos_after(&mut self, r: Option<Result<Vec<rundr_automations::engine::Output>, String>>) {
        match r {
            Some(Ok(outs)) => {
                self.auto_apply(outs);
            }
            Some(Err(why)) => self.autos_say(why),
            None => {}
        }
    }

    fn autos_delete(&mut self, id: &str) {
        let now = self.autos_now();
        let r = self.autos_engine_mut().map(|e| e.delete(id, now));
        self.autos_after(r);
        if self.autos.selected.as_deref() == Some(id) {
            self.autos.selected = self.autos_groups().first().and_then(|g| g.rows.first()).map(|r| r.id.clone());
        }
    }

    /// "Duplicate": a paused copy, opened in the editor.
    pub fn autos_duplicate(&mut self, id: &str, tx: &mut Tx) {
        let now = self.autos_now();
        let r = self.autos_engine_mut().map(|e| e.duplicate(id, now));
        match r {
            Some(Ok(created)) => {
                let copy = created.definition.id.clone();
                self.auto_apply(created.outputs);
                self.autos.selected = Some(copy.clone());
                self.autos_event(mode::Event::Edit { id: copy }, tx);
            }
            Some(Err(why)) => self.autos_say(why),
            None => {}
        }
    }

    /// The samples "Run now" offers for an automation: the one its trigger waits for first, then one per kind; none for a timer's.
    pub fn autos_run_samples(&self, id: &str) -> Vec<(String, Event)> {
        let now = self.autos_now();
        let Some(def) = self.autos_engine().and_then(|e| e.definitions().iter().find(|d| d.id == id).cloned()) else { return Vec::new() };
        match &def.trigger {
            rundr_automations::model::Trigger::Event { .. } => draft::samples(Some(&def.trigger), now),
            _ => Vec::new(),
        }
    }

    /// "Run now" asks first: the sample and the workspace are chosen in its dialog.
    pub fn autos_ask_run(&mut self, id: &str, tx: &mut Tx) {
        self.autos.run_samples = self.autos_run_samples(id);
        self.autos.run_query = rune::TextEdit::new("");
        let workspace = self.autos.workspace.clone().or_else(|| self.autos_workspaces().into_iter().next().map(|(k, _)| k));
        self.autos_event(mode::Event::AskRun { id: id.to_owned(), workspace }, tx);
    }

    /// "Deliver now" on a message that waits to be typed into a workspace's terminal: the workspace comes to the front (the page closes, and the terminal is in view when the message lands), and
    /// what waits there is asked for at once: the minute between messages and the wait after a failed typing no longer hold it. What the person typed in that terminal a moment ago still does.
    pub fn autos_deliver_now(&mut self, workspace: &str, tx: &mut Tx) {
        if let Some(space) = self.auto_space(workspace) {
            self.run("space.select", serde_json::json!({ "id": space }), tx);
            self.close_autos();
        }
        let now = self.autos_now();
        let outs = self.autos_engine_mut().map(|e| e.deliver_now(workspace, now)).unwrap_or_default();
        self.auto_apply(outs);
    }

    /// "Show terminal" on a message that waits because something on the terminal is in the way: the terminal that has the message waiting comes to the front, the page closes. Nothing is typed.
    pub fn autos_show_terminal(&mut self, workspace: &str, tx: &mut Tx) {
        match self.auto_waiting_terminal(workspace) {
            Some(address) => {
                self.run("agent.focus", serde_json::json!({ "terminal": address }), tx);
                self.close_autos();
            }
            None => self.autos_say("There is no agent terminal in that workspace to show"),
        }
    }

    /// "Why isn't it typing?": the panel of what rundr sees in the terminal that has the message waiting.
    pub fn autos_why(&mut self, workspace: &str, tx: &mut Tx) {
        match self.auto_waiting_terminal(workspace) {
            Some(address) => self.why_open(&address, tx),
            None => self.autos_say("There is no agent terminal in that workspace to look at"),
        }
    }

    /// "Skip this event": the message of `id` that waits in `workspace` is passed over (recorded as skipped, its event consumed).
    pub fn autos_skip_waiting(&mut self, id: &str, workspace: &str) {
        let now = self.autos_now();
        let r = self.autos_engine_mut().map(|e| e.skip_waiting(id, workspace, now));
        self.autos_after(r);
    }

    fn autos_run_now(&mut self, id: &str, sample: usize, workspace: Option<String>) {
        let now = self.autos_now();
        let event = self.autos.run_samples.get(sample).map(|(_, e)| e.clone());
        let Some(ws) = workspace.or_else(|| self.autos_workspaces().into_iter().next().map(|(k, _)| k)) else { return self.autos_say("There is no workspace to run it in") };
        let r = self.autos_engine_mut().map(|e| e.run_now(id, &ws, event, now));
        self.autos_after(r);
    }

    fn autos_forget(&mut self, workspace: &str) {
        let now = self.autos_now();
        let r = self.autos_engine_mut().map(|e| e.forget_workspace(workspace, now));
        self.autos_after(r);
        self.autos.selected = None;
    }

    /// The workspace key of a space whose folder no other space shares (what closing it may forget), where the engine knows it.
    fn autos_space_key(&self, space: &str) -> Option<String> {
        let a = self.automations.as_ref()?;
        let key = a.workspace_key(space)?;
        let shared = self.model.spaces.iter().any(|sp| sp.id != space && a.workspace_key(&sp.id).as_deref() == Some(key.as_str()));
        (!shared).then_some(key)
    }

    /// The line the "Close space?" confirm adds when the space has automations of its own or overrides of global ones: they are deleted with it.
    pub fn autos_space_forgetting(&self, space: &str) -> Option<String> {
        let key = self.autos_space_key(space)?;
        let (own, overrides) = self.autos_engine()?.forgettable(&key);
        if own + overrides == 0 {
            return None;
        }
        let plural = |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
        Some(format!("Its automations go with it: {}, {}, with what they remember and their history.", plural(own, "automation of its own", "automations of its own"), plural(overrides, "override of a global one", "overrides of global ones")))
    }

    /// A confirmed close of a space: its overrides, its own automations and its state are deleted.
    pub fn autos_forget_space(&mut self, space: &str) {
        if let Some(key) = self.autos_space_key(space) {
            self.autos_forget(&key);
        }
    }

    // ---- a workspace's layer ---------------------------------------------------------------------------------------------------------------

    /// Switches a global automation off (or on again) for one workspace: its override keeps everything else it had.
    pub fn autos_switch(&mut self, id: &str, workspace: &str, off: bool) {
        let now = self.autos_now();
        let Some(engine) = self.autos_engine() else { return };
        let mut ov = engine.overrides().iter().find(|o| o.automation == id && o.workspace == workspace).cloned().unwrap_or(Override { automation: id.to_owned(), workspace: workspace.to_owned(), disabled: false, action: None, to: None, mode: None });
        ov.disabled = off;
        let r = self.autos_engine_mut().map(|e| e.set_override(ov, now));
        self.autos_after(r);
    }

    /// "Reset to global": the workspace's own version goes, the switch with it.
    pub fn autos_reset(&mut self, id: &str, workspace: &str) {
        let now = self.autos_now();
        let ov = Override { automation: id.to_owned(), workspace: workspace.to_owned(), disabled: false, action: None, to: None, mode: None };
        let r = self.autos_engine_mut().map(|e| e.set_override(ov, now));
        self.autos_after(r);
    }

    /// "Customise for this workspace": the form of the global automation, as this workspace sees it, whose save is the workspace's override.
    pub fn autos_customise(&mut self, id: &str, workspace: &str, tx: &mut Tx) {
        let Some(engine) = self.autos_engine() else { return };
        let Some(def) = engine.definitions().iter().find(|d| d.id == id).cloned() else { return };
        let info = engine.list(workspace).into_iter().find(|i| i.id == id);
        let mut d = Draft::of(&def, &self.zone());
        if let Some(info) = info {
            // As this workspace sees it: its override applied.
            let seen = rundr_automations::model::Definition { action: info.action.clone(), mode: info.mode, ..def.clone() };
            d = Draft::of(&seen, &self.zone());
        }
        self.autos_event(mode::Event::Edit { id: id.to_owned() }, tx);
        self.autos.customising = Some(workspace.to_owned());
        self.autos_put_draft(d);
    }

    // ---- the Settings of the automations -----------------------------------------------------------------------------------------------------

    pub fn autos_settings(&self) -> Settings {
        self.autos_engine().map(|e| e.settings().clone()).unwrap_or_default()
    }

    /// Changes the Settings of the automations and applies them at once.
    pub fn autos_set_settings(&mut self, change: impl FnOnce(&mut Settings)) {
        let now = self.autos_now();
        let mut settings = self.autos_settings();
        change(&mut settings);
        let r = self.autos_engine_mut().map(|e| e.apply_settings(settings, now));
        self.autos_after(r);
    }

    /// "Pause all automations" / "Resume all automations": the master switch.
    pub fn autos_run_all(&mut self, on: bool) {
        self.autos_set_settings(|s| s.run = on);
    }

    // ---- the Test panel ------------------------------------------------------------------------------------------------------------------------

    /// The samples the Test panel offers for the form's trigger: one per kind (the form's first), then "Last real event" where this automation has one.
    pub fn autos_test_samples(&self) -> Vec<(String, Event)> {
        let Some(d) = self.autos.draft.as_deref() else { return Vec::new() };
        if d.family != draft::Family::Event {
            return Vec::new();
        }
        let mut samples = draft::samples(d.trigger().ok().as_ref(), self.autos_now());
        if let Some(real) = &self.autos.test.last_real {
            samples.push(("Last real event".to_owned(), real.clone()));
        }
        samples
    }

    /// Runs the form's automation over the picked sample, as a real run would prepare it, and keeps what it would do. Nothing is typed, started, shown or saved.
    pub fn autos_test(&mut self, tx: &mut Tx) {
        let Some(d) = self.autos.draft.as_deref().cloned() else { return };
        let _ = tx;
        let action = match d.action() {
            Ok(a) => a,
            Err(p) => {
                self.autos.checked.problems.push(p);
                return;
            }
        };
        let samples = self.autos_test_samples();
        let event = samples.get(self.autos.test.sample.min(samples.len().saturating_sub(1))).map(|(_, e)| e.clone());
        let to = match &action {
            Action::Prompt { to, .. } | Action::Code { to, .. } => to.clone(),
            Action::Shell { .. } => None,
        };
        let (name, repo, branch) = self.autos_front_words();
        let preview = preview::test(Trial { name: d.name.text.trim(), action: &action, mode: d.mode, to: to.as_ref(), creator: d.session_id.as_deref(), event, state: None, runs: 0, space: Space { name, repo, branch, away_minutes: None }, now: self.autos_now() });
        self.autos.test.result = Some(preview);
        self.autos.test.stamp = d.snapshot();
    }

    /// What a test tells a script of the workspace it runs in: the front workspace's name, repository and branch.
    fn autos_front_words(&self) -> (String, String, String) {
        match self.autos_engine().and_then(|e| e.workspaces().into_iter().find(|w| w.front)) {
            Some(w) => (w.name, w.repo, w.branch),
            None => ("example".to_owned(), "example".to_owned(), "main".to_owned()),
        }
    }

    // ---- the words of the page ---------------------------------------------------------------------------------------------------------------

    /// The relative times the page shows now, as one number: the poll draws the page again only when it changes.
    pub fn autos_times_hash(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let now = self.autos_now();
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for g in self.autos_groups() {
            for r in g.rows {
                r.last.map(|t| words::short(t, now)).hash(&mut h);
                r.next.map(|t| words::short(t, now)).hash(&mut h);
            }
        }
        h.finish()
    }

    /// The keyboard goes back to the element a dialog that closed without a `Tx` (Escape, a press outside) was opened from. True when it did.
    pub fn autos_refocus(&mut self, tx: &mut Tx) -> bool {
        let Some(key) = self.autos.refocus.take() else { return false };
        tx.focus(key, false);
        true
    }

    /// The window's poll: true when something the page or the marks show reads differently now (a relative time, a mark that expired or whose terminal is gone).
    pub fn autos_tick(&mut self) -> bool {
        let mut marks = self.autos_marks_tick();
        // The check on a copy button goes back to the copy icon after a moment.
        if self.autos.copied.as_ref().is_some_and(|(_, at)| self.autos_now() - *at > 1500) {
            self.autos.copied = None;
            marks = true;
        }
        if !self.autos.is_open() {
            return marks;
        }
        let seen = self.autos_times_hash();
        if seen == self.autos.seen {
            return marks;
        }
        self.autos.seen = seen;
        true
    }

    /// Marks follow their terminal: one that was submitted or cleared is dropped by `person_typed`; here an old "sent" mark expires and a terminal that is gone loses its own.
    fn autos_marks_tick(&mut self) -> bool {
        if self.autos.marks.is_empty() {
            return false;
        }
        let now = self.autos_now();
        let live: std::collections::HashSet<&str> = self.terms.values().map(|t| t.address.as_str()).collect();
        let mut changed = false;
        for (address, state) in &mut self.autos.marks {
            let event = if live.contains(address.as_str()) { mark::Event::Tick { now } } else { mark::Event::Gone };
            changed |= !mark::step(state, event).is_empty();
        }
        self.autos.marks.retain(|_, state| *state != mark::State::Clear);
        changed
    }

    /// "Add the shipped automations" in the empty state: the defaults the file lacks, paused.
    pub fn autos_restore_defaults(&mut self) {
        let now = self.autos_now();
        let r = self.autos_engine_mut().map(|e| e.restore_defaults(now));
        self.autos_after(r);
    }

    /// A key while the page is open and no menu or dialog has the keys: Escape clears the search, then leaves the editor (asking when it changed), then the page.
    pub fn autos_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if !self.autos.is_open() || ev.key != Key::Escape || ev.mods != Mods::default() {
            return false;
        }
        match &self.autos.mode {
            mode::State::Editing { .. } => {
                let dirty = self.autos_dirty();
                self.autos_event(mode::Event::Close { dirty }, tx);
            }
            mode::State::Browsing => {
                if !self.autos.query.text.is_empty() {
                    self.autos.query = rune::TextEdit::new("");
                } else if self.autos.show_detail {
                    self.autos.show_detail = false;
                } else {
                    self.close_autos();
                }
            }
            // A dialog's own Escape closes it.
            _ => return false,
        }
        true
    }
}
