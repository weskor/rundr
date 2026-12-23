//! Commands: the one way to change anything. Keys, the palette, clicks and menus all run
//! them (`run`), each producing what it made or why not. Ported from herdr-app's `window.rs`
//! (`run_as`, `dispatch`, the creating helpers) without the mod and layout commands.

use rundr_feature_review::traits::*;
use rundr_feature_walkthrough::traits::*;
use rundr_change::Mode;
use rundr_settings::seq::Act;
use crate::state::{Overlay, Rundr};
use crate::starts::New;
use rundr_core::launch;
use rundr_kernel::command::{arg, argv, owned};
use crate::{agents, commands, titles};
use rundr_core::starts::Place;
use rundr_core::layout::Axis;
use rundr_core::model::{self, Tab};
use rune::Tx;
use serde_json::{Value, json};

/// A terminal that ended is a failure to report only when it was just started.
pub enum TerminalChange {
    /// Give a running terminal a pane in `space`/`tab`: split `target`, or a tab of its own.
    Keep { space: String, tab: String, pane: String, name: String, target: Option<String>, axis: Axis },
    Park,
}

impl Rundr {
    // ---- running commands ---------------------------------------------------

    /// Runs an action string (`pane.split:right`) for the person.
    pub fn run_action(&mut self, action: &str, tx: &mut Tx) {
        match commands::parse_action(action) {
            Ok((c, args)) => self.run(c.name, args, tx),
            Err(e) => self.toast(rundr_settings::keyedit::failed_words(action), e, true, None),
        }
    }

    /// Runs a command for the person (keys, clicks, menus): a missing name is asked for, a
    /// failure shown as a toast.
    pub fn run(&mut self, name: &str, args: Value, tx: &mut Tx) {
        let before = self.model.active_tab().map(|t| t.id.clone());
        if let Some(error) = self.run_as(name, args, true, tx).get("error").and_then(Value::as_str) {
            self.toast(rundr_settings::keyedit::failed_words(name), error, true, None);
        }
        // The tab that is shown is in view in a strip that scrolls: whichever way it was chosen (a key, the palette, an agent's row).
        if let Some(tab) = self.model.active_tab().map(|t| t.id.clone()).filter(|t| Some(t) != before.as_ref()) {
            tx.scroll_into_view_in("tabs-scroll", format!("t-{tab}"));
        }
    }

    /// Runs a command and says what it made or why not. A script (`person: false`) never gets
    /// a dialog: a missing argument is an error.
    pub fn run_as(&mut self, name: &str, args: Value, person: bool, tx: &mut Tx) -> Value {
        // A command lands at once, whoever ran it; the ones that mean a motion ask for it afterwards (`rundr_ui::motion`).
        rundr_ui::motion::at_once(tx);
        rundr_ui::motion::colours_at_once(tx);
        // What takes a person to a space, a tab, a pane, an agent or the Changes view leaves Settings first: the page is a place, and they are going somewhere else.
        if ["tab.", "space.", "pane.", "agent.", "terminal.", "change.", "side."].iter().any(|prefix| name.starts_with(prefix)) {
            self.show_page(crate::hosts::Front::Panes);
        }
        let Some(command) = commands::find(name) else {
            return json!({ "error": format!("unknown command {name:?}") });
        };
        // A saved copy of the window has no core behind it: only the window's own commands run until the layout is in.
        if !self.boot_live() && !rundr_core::boot::allowed(name) {
            self.boot_key_dropped();
            return json!({ "error": "Still connecting to herdr-core" });
        }
        if let Err(error) = commands::validate_args(command, &args) {
            return json!({ "error": error });
        }
        if let Some(why) = self.needs_a_shown_tab(name, &args) {
            return json!({ "error": why });
        }
        // A command run from the narrow window's drawer (a space, a tab, an agent) is the drawer's last word: it closes, once the command is one that will run
        // (a refused one has not done what the drawer was opened for) or asks the person for the name it needs.
        let asks = person && (name.ends_with(".rename") || name == "folder.new") && args.get("name").is_none_or(Value::is_null);
        let missing = if asks { None } else { commands::missing(command, &args) };
        if name != "sidebar.toggle" && missing.is_none() {
            self.narrow_drawer(crate::narrow::Event::Chose, tx);
        }
        if asks {
            self.ask_name(name, args);
            return json!({ "asked": "name" });
        }
        if let Some(arg) = missing {
            return json!({ "error": format!("{name} needs {arg}") });
        }
        if matches!(
                name,
                "space.new" | "space.close" | "space.rename" | "space.move" | "space.shift" | "tab.new" | "tab.close" | "tab.close_others" | "tab.rename" | "tab.move" | "pane.split" | "pane.close" | "pane.swap" | "terminal.keep" | "terminal.park" | "tab.shift" | "tab.to_space" | "tab.merge" | "pane.move" | "pane.to_tab" | "pane.dock"
            )
        {
            let node = ["id", "space", "pane"].into_iter().find_map(|k| arg(&args, k));
            let target = node.and_then(|id| self.model.space(id).or_else(|| self.model.space_of(id))).or_else(|| self.model.active_space());
            let machine = if name == "space.new" {
                arg(&args, "machine")
            } else if name == "terminal.park" {
                arg(&args, "terminal").and_then(|a| a.split_once('/').map(|(m, _)| m))
            } else {
                target.and_then(|s| s.machine.as_deref())
            };
            if let Err(error) = self.require_document(machine.filter(|m| !m.is_empty())) {
                return json!({ "error": error });
            }
        }
        self.reply = None;
        self.dispatch(name, &args, person, tx);
        // A terminal asked for (a tab shown, a pane or an agent chosen) has the keyboard, and the region's panel stays beside it; a maximised panel gives the room back.
        let failed = self.reply.as_ref().is_some_and(|r| r.get("error").is_some());
        if !failed && !(name == "pane.focus" && self.float_keys().is_some()) && matches!(name, "tab.new" | "tab.select" | "tab.next" | "tab.prev" | "terminal.open" | "agent.focus" | "agent.next" | "agent.prev" | "pane.focus" | "pane.go" | "pane.to_tab" | "tab.merge") {
            self.side_reveal(tx);
        }
        // Where the window is now is a place of the history (`nav`).
        self.nav_observe(tx.clock());
        // Coverage of a view that is no longer in front (closed, left for a tab, its space switched away from or closed)
        // is written now rather than when its debounce ends.
        self.change_flush(false);
        if name == "space.close" {
            // A closed space's view goes with it: what it has not written yet is written first.
            self.change_flush(true);
            self.prune_views();
        }
        self.flush_documents(false);
        self.reply.take().unwrap_or_else(|| json!({ "ok": true }))
    }

    /// Why a command is refused while the side panel is maximised. The terminals are hidden then (alive, but not drawn), so a command that acts on "the shown tab" or "the focused pane" would act on
    /// a pane the person cannot see: it needs the target said (a script's `id`, `pane` or `terminal`), or the terminals shown first (`side.maximize` restores them). Beside the terminals the focused
    /// pane is in view and these commands act on it as they always did. `terminal.copy`, `terminal.paste` and `terminal.paste_image` need no rule: no terminal has the keyboard while the panel
    /// does (`keyboard_key`), so they do nothing.
    fn needs_a_shown_tab(&self, name: &str, a: &Value) -> Option<String> {
        if !self.side_state().is_maximised() {
            return None;
        }
        let named = match name {
            "tab.rename" | "tab.settle" | "tab.unsettle" | "tab.shift" | "tab.to_space" | "tab.merge" => arg(a, "id"),
            "pane.split" | "pane.close" | "pane.float" | "pane.zoom" | "terminal.show" | "pane.move" | "pane.to_tab" | "pane.dock" => arg(a, "pane"),
            "terminal.right_click" => arg(a, "terminal"),
            "pane.go" | "pane.swap" => None,
            "terminal.open" | "terminal.keep" if matches!(arg(a, "place"), Some("right" | "down")) => None,
            _ => return None,
        };
        named.is_none().then(|| format!("{name} acts on a tab or pane, and the side panel is maximised over them: restore it first (side.maximize) or name the target"))
    }

    fn answer(&mut self, r: Result<Value, String>) {
        if let Err(e) = &r {
            tracing::warn!("{e}");
        }
        self.reply = Some(r.unwrap_or_else(|e| json!({ "error": e })));
    }

    fn fail(&mut self, message: impl Into<String>) {
        self.answer(Err(message.into()));
    }

    /// Asks the person for a new name (space.rename, tab.rename), then runs it with it.
    /// The prompt starts with the name someone gave, empty for an automatic one.
    fn ask_name(&mut self, name: &str, mut args: Value) {
        if !args.is_object() {
            args = json!({});
        }
        let (title, hint, current) = if name == "space.rename" {
            let id = owned(&args, "id").or_else(|| self.model.active.clone());
            let current = id.as_deref().and_then(|i| self.model.space(i)).map(|p| p.field_text());
            args["id"] = json!(id);
            ("Rename space", "empty: named after its folder", current)
        } else if let Some((title, hint, current)) = rundr_feature_spaces::prompt(self, name, &args) {
            (title, hint, Some(current))
        } else {
            let id = owned(&args, "id").or_else(|| self.model.active_tab().map(|c| c.id.clone()));
            let current = id.as_deref().and_then(|i| self.model.tab(i)).map(|c| c.field_text());
            args["id"] = json!(id);
            ("Rename tab", "empty: its number", current)
        };
        self.prompt = rune::TextEdit::new(current.unwrap_or_default());
        self.prompt.anchor = 0;
        self.prompt.focused = true;
        self.open_overlay(Overlay::Prompt { title: title.into(), hint: hint.into(), command: name.into(), args });
    }

    fn confirm(&mut self, title: &str, detail: &str, action: &str, command: &str, args: Value) {
        self.open_overlay(Overlay::Confirm { title: title.into(), detail: detail.into(), action: action.into(), command: command.into(), args });
    }

    // ---- creating terminals -------------------------------------------------

    /// A space with its first tab and terminal, shown at once: the pane is a placeholder (`starts`) while herdr-core is asked, off the UI thread, for its terminal.
    /// `machine`: another machine (`hc machine ls`); its space starts in that machine's home.
    pub fn new_space(&mut self, a: &Value, tx: &mut Tx) -> Result<Value, String> {
        let (name, folder, ctx_name, argv, task, machine) = (arg(a, "name").unwrap_or_default(), owned(a, "folder"), arg(a, "tab"), argv(a), arg(a, "task"), owned(a, "machine").filter(|m| !m.is_empty()));
        let on = machine.as_deref();
        // The focused pane's folder only means something on its own machine.
        let here = || {
            self.model
                .focused_pane()
                .and_then(|p| self.model.address_of(&p))
                .filter(|a| a.split_once('/').map(|(m, _)| m) == on)
                .and_then(|a| self.cwds.get(&a).cloned())
        };
        let folder = folder.or_else(here).unwrap_or_else(|| if on.is_some() { String::new() } else { self.home() });
        let (space, ctx, pane) = (self.model.fresh_id_on("sp", on), self.model.fresh_id_on("tb", on), self.model.fresh_id_on("p", on));
        let ctx_name = ctx_name.map(str::trim).unwrap_or_default();
        let place = Place::Space { space: space.clone(), tab: ctx.clone(), name: name.trim().to_owned(), folder: folder.clone(), machine: machine.clone(), tab_name: ctx_name.to_owned() };
        let run = launch::agent_argv(self.taught(&argv, on), task, on).or(argv.clone());
        self.start_terminal(New { pane: &pane, place, asked: argv, run, name: ctx_name, cwd: folder, space: &space, ctx: &ctx, on }, json!({}), tx)?;
        Ok(json!({ "space": space, "tab": ctx, "pane": pane, "pending": true }))
    }

    /// A tab in a space (default: the shown one), shown at once.
    fn new_tab(&mut self, space: Option<String>, name: &str, folder: Option<String>, argv: Option<Vec<String>>, task: Option<&str>, tx: &mut Tx) -> Result<Value, String> {
        let space = space.or_else(|| self.model.active_space().map(|p| p.id.clone())).ok_or("no space yet: make one first (space.new)")?;
        if self.model.space(&space).is_none() {
            return Err(format!("no space {space:?}"));
        }
        let folder = folder.unwrap_or_else(|| self.folder_for(&space));
        let on = self.machine_of(&space);
        let (ctx, pane) = (self.model.fresh_id_on("tb", on.as_deref()), self.model.fresh_id_on("p", on.as_deref()));
        let place = Place::Tab { space: space.clone(), tab: ctx.clone(), tab_name: name.trim().to_owned() };
        let run = launch::agent_argv(self.taught(&argv, on.as_deref()), task, on.as_deref()).or(argv.clone());
        self.start_terminal(New { pane: &pane, place, asked: argv, run, name: name.trim(), cwd: folder, space: &space, ctx: &ctx, on: on.as_deref() }, json!({}), tx)?;
        Ok(json!({ "space": space, "tab": ctx, "pane": pane, "pending": true }))
    }

    fn split(&mut self, pane: Option<String>, axis: Axis, argv: Option<Vec<String>>, tx: &mut Tx) -> Result<Value, String> {
        let target = pane.or_else(|| self.model.focused_pane()).ok_or("no pane to split")?;
        let (Some(p), Some(c)) = (self.model.space_of(&target), self.model.tab_of(&target)) else { return Err(format!("no pane {target:?}")) };
        let (space, ctx, folder) = (p.id.clone(), c.id.clone(), p.folder.clone());
        let target_addr = self.model.address_of(&target);
        let cwd = target_addr.as_ref().and_then(|a| self.cwds.get(a).cloned()).unwrap_or(folder);
        // A split stays on the machine of the pane it splits (else its space's).
        let on = target_addr.and_then(|a| a.split_once('/').map(|(m, _)| m.to_owned())).or_else(|| self.machine_of(&space));
        let new = self.model.fresh_id_on("p", on.as_deref());
        let place = Place::Split { target, axis };
        self.start_terminal(New { pane: &new, place, asked: argv.clone(), run: argv, name: "", cwd, space: &space, ctx: &ctx, on: on.as_deref() }, json!({}), tx)?;
        Ok(json!({ "pane": new, "pending": true }))
    }

    /// Gives a running terminal without a pane (a sub-agent, say) one in the shown space and
    /// focuses it; already in a pane: focuses that.
    fn keep_terminal(&mut self, addr: &str, place: &str) -> Result<Value, String> {
        if let Some(p) = self.model.pane_of(addr) {
            self.model.focus_pane(&p);
            return Ok(json!({ "pane": p }));
        }
        if !self.live.contains_key(addr) {
            return Err(format!("no running terminal {addr:?}"));
        }
        if self.changing_terminals.contains(addr) {
            return Err("This terminal already has a pane change in progress.".into());
        }
        let space = self.model.active_space().map(|p| p.id.clone()).ok_or("no space to keep it in")?;
        let machine = self.machine_of(&space);
        if addr.split_once('/').map(|(m, _)| m) != machine.as_deref() {
            return Err("A terminal's pane must stay on its own machine.".into());
        }
        self.require_document(machine.as_deref())?;
        let target = matches!(place, "right" | "down").then(|| self.model.focused_pane()).flatten();
        let ctx = target.as_deref().and_then(|p| self.model.tab_of(p)).map(|t| t.id.clone()).unwrap_or_else(|| self.model.fresh_id_on("tb", machine.as_deref()));
        let pane = self.model.fresh_id_on("p", machine.as_deref());
        let name = self
            .live
            .get(addr)
            .and_then(|r| r["name"].as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .or_else(|| self.model.agents.get(addr).and_then(|a| a.app.as_deref()).map(titles::agent_name))
            .unwrap_or_else(|| addr.to_owned());
        let reply = json!({"pending":true,"terminal":addr,"pane":pane,"tab":ctx});
        self.start_terminal_change(addr.to_owned(), TerminalChange::Keep { space, tab: ctx, pane, name, target, axis: if place == "right" { Axis::Row } else { Axis::Column } });
        Ok(reply)
    }

    /// Parking changes labels/keep in the background; only a successful reply removes the pane.
    fn park_terminal(&mut self, addr: &str) -> Result<Value, String> {
        self.require_document(addr.split_once('/').map(|(m, _)| m))?;
        if self.changing_terminals.contains(addr) {
            return Err("This terminal already has a pane change in progress.".into());
        }
        self.start_terminal_change(addr.to_owned(), TerminalChange::Park);
        Ok(json!({"pending":true,"terminal":addr}))
    }

    fn start_terminal_change(&mut self, address: String, change: TerminalChange) {
        let core = self.core.clone();
        // A scene has no core: its changes just succeed.
        if core.is_none() && !crate::scenes::requested() {
            return;
        }
        let machine = address.split_once('/').map(|(m, _)| m);
        let (keep, labels) = match &change {
            TerminalChange::Keep { space, tab, .. } => (
                true,
                json!({ "herdr.space": rundr_core::mirror::local(space, machine), "herdr.tab": rundr_core::mirror::local(tab, machine) }),
            ),
            TerminalChange::Park => (false, json!({"herdr.space":"","herdr.tab":""})),
        };
        self.changing_terminals.insert(address.clone());
        if let TerminalChange::Keep { tab, target: None, .. } = &change {
            self.keeping.insert(address.clone(), tab.clone());
        }
        let generation = self.generation;
        self.host.spawn("rundr-change", move |host| {
            let result = (|| {
                if let Some(core) = &core {
                    core.call("terminal.label", json!({"terminal":address,"labels":labels}))?;
                    core.call("terminal.keep", json!({"terminal":address,"keep":keep}))?;
                }
                anyhow::Ok(())
            })()
            .map_err(|e| format!("{e:#}"));
            host.post(move |s, tx| {
                if generation == s.generation {
                    s.apply_terminal_change(address, change, result, tx);
                }
            });
        });
    }

    fn apply_terminal_change(&mut self, address: String, change: TerminalChange, result: Result<(), String>, tx: &mut Tx) {
        self.changing_terminals.remove(&address);
        self.keeping.remove(&address);
        if let Err(error) = result {
            tracing::error!("terminal change for {address} failed: {error}");
            self.toast("Could not change terminal pane", error, true, None);
            return;
        }
        match change {
            TerminalChange::Keep { space, tab, pane, name, target, axis } => {
                // The peek showing it closes with the answer, whatever it is; when the pane
                // arrives the card flies into it.
                self.finish_peek(&address);
                if !self.live.contains_key(&address) {
                    return;
                }
                if self.model.space(&space).is_none() {
                    if let Err(error) = self.park_terminal(&address) {
                        tracing::error!("cannot undo pane placement into closed space: {error}");
                    }
                    return;
                }
                if self.model.pane_of(&address).is_none() {
                    tx.unclipped_flights();
                    let destination = target
                        .filter(|p| self.model.tab_of(p).is_some_and(|t| t.id == tab))
                        .or_else(|| self.model.tab(&tab).and_then(|t| t.root.panes().first().map(|p| p.id.clone())));
                    if let Some(target) = destination {
                        self.model.split(&target, axis, &pane, &address);
                    } else {
                        self.model.add_tab(&space, Tab::new(&tab, &name, &pane, &address));
                    }
                }
                if let Some(pane) = self.model.pane_of(&address) {
                    self.model.focus_pane(&pane);
                    // The kept terminal is shown, and has the keyboard.
                    self.side_reveal(tx);
                }
            }
            TerminalChange::Park => {
                if let Some(pane) = self.model.pane_of(&address) {
                    self.model.remove_pane(&pane);
                }
            }
        }
        self.sync(tx);
        self.flush_documents(false);
    }

    /// Kills terminals and their sub-agents, all the way down. Core keeps a sub-agent
    /// running when its parent dies; closing one here means done with its whole tree. Kept
    /// sub-agents (given a tab) are the person's: spared.
    pub fn kill(&self, addresses: &[String]) {
        let Some(core) = self.core.clone() else { return };
        let doomed = self.doomed(addresses);
        // Off the UI thread: a kill waits for the program to go, and for slow machines. The pane is gone at once; a kill the core refused says so, and the terminal, still running with its labels, comes back
        // in its tab by the adoption of terminals by their labels (`core_sync::reconcile`).
        self.host.spawn("rundr-kill", move |host| {
            let failed: Vec<String> = doomed.iter().filter_map(|a| core.call("terminal.kill", json!({ "terminal": a })).err().map(|e| format!("{a}: {e:#}"))).collect();
            if !failed.is_empty() {
                host.post(move |s: &mut Rundr, _| s.toast("Could not end a terminal", failed.join("\n"), true, None));
            }
        });
    }

    /// The terminals to end for `addresses`: themselves and the sub-agents under them, all the way down.
    pub(crate) fn doomed(&self, addresses: &[String]) -> Vec<String> {
        agents::doomed(&self.live, addresses)
    }

    // ---- the agent list's order ---------------------------------------------

    /// What the agents list shows: terminals with a status that sit in a pane.
    pub fn agent_rows(&self) -> Vec<agents::Agent> {
        agents::rows(&self.model, &self.home())
    }

    /// Every terminal core lists, for the sub-agent trees.
    pub fn kids(&self) -> Vec<agents::Kid> {
        agents::kids(&self.live)
    }

    /// The order agent.next and agent.prev walk: the list as shown.
    pub fn agent_order(&self) -> Vec<String> {
        agents::arrange(&self.tracker, &self.agent_rows(), &self.kids()).list.into_iter().map(|a| a.address).collect()
    }

    /// The agent shown: the focused pane's, else none.
    pub fn shown_agent(&self) -> Option<String> {
        let focused = self.model.focused_pane().and_then(|p| self.model.address_of(&p))?;
        self.model.status(&focused).is_some().then_some(focused)
    }

    /// Shows an agent: its pane, or for a sub-agent without one a peek over the tab.
    pub fn focus_agent(&mut self, addr: &str) {
        if let Some(p) = self.model.pane_of(addr) {
            self.model.focus_pane(&p);
            self.swapped.remove(&p);
        } else {
            self.open_overlay(Overlay::Peek { address: addr.to_owned() });
        }
    }

    // ---- the commands -------------------------------------------------------

    fn dispatch(&mut self, name: &str, a: &Value, person: bool, tx: &mut Tx) {
        let active_ctx = self.model.active_tab().map(|c| c.id.clone());
        match name {
            // ---- spaces
            "space.new" => {
                let r = self.new_space(a, tx);
                self.answer(r);
            }
            "space.close" => {
                let Some(id) = owned(a, "id").or_else(|| self.model.active.clone()) else { return self.fail("no space to close") };
                let Some(p) = self.model.space(&id) else { return self.fail(format!("no space {id:?}")) };
                if a.get("confirmed").and_then(Value::as_bool) != Some(true) {
                    if !person {
                        return self.fail("space.close ends its terminals: pass confirmed: true");
                    }
                    let panes: usize = p.tabs.iter().map(|c| c.root.panes().len()).sum();
                    let (tabs, undo) = (p.tabs.len(), self.settings.terminal_keep_closed.secs());
                    let mut detail = format!("Ends the {panes} terminal{} in {} ({tabs} tab{}).{}", if panes == 1 { "" } else { "s" }, self.model.space_name(p, &self.home()), if tabs == 1 { "" } else { "s" }, if undo > 0 { format!(" You can undo for {undo} s.") } else { String::new() });
                    if let Some(line) = rundr_feature_automations_ui::autos_space_forgetting(self, &id) {
                        detail.push_str(&format!("\n{line}"));
                    }
                    self.confirm("Close space?", &detail, "Close space", "space.close", json!({ "id": id, "confirmed": true }));
                    return;
                }
                // Its automations' own overrides and state go with it when the close ends (the confirm said so); Undo brings the space back with them.
                self.auto_forget_when_ended(&id);
                self.close_space(&id, tx);
            }
            "space.rename" => {
                let Some(id) = owned(a, "id").or_else(|| self.model.active.clone()) else { return self.fail("no space to rename") };
                let Some(name) = arg(a, "name") else { return self.fail("space.rename needs name (empty: automatic)") };
                let Some(p) = self.model.space_mut(&id) else { return self.fail(format!("no space {id:?}")) };
                p.rename(name);
            }
            "space.move" => {
                let (Some(id), Some(target)) = (arg(a, "id"), arg(a, "target")) else { return self.fail("space.move needs id and target") };
                if let Err(error) = self.space_move(id, target, a.get("before").and_then(Value::as_bool).unwrap_or(true)) {
                    return self.fail(error);
                }
            }
            "space.shift" => {
                let up = match arg(a, "to") {
                    Some("up") => true,
                    Some("down") => false,
                    _ => return self.fail("space.shift needs to: \"up\" or \"down\""),
                };
                let Some(id) = owned(a, "id").or_else(|| self.model.active.clone()) else { return self.fail("no space to move") };
                if let Err(error) = self.space_shift(&id, up) {
                    return self.fail(error);
                }
            }
            "space.fold" | "folder.new" | "folder.rename" | "folder.remove" | "folder.put" | "folder.move" | "folder.shift" => {
                let r = rundr_feature_spaces::run(self, name, a);
                self.answer(r);
            }
            "space.select" => {
                // By id, or by position among the spaces (the rail's numbers).
                let id = owned(a, "id").or_else(|| {
                    let i = a.get("index").and_then(Value::as_u64)? as usize;
                    self.space_order().get(i.checked_sub(1)?).cloned()
                });
                match id.filter(|id| self.model.space(id).is_some()) {
                    Some(id) => self.model.active = Some(id),
                    None => return self.fail("no such space"),
                }
            }
            "space.next" | "space.prev" => {
                let order = self.space_order();
                let n = order.len();
                let at = self.model.active.as_ref().and_then(|id| order.iter().position(|o| o == id));
                if n > 0 {
                    let j = match at {
                        Some(i) if name == "space.next" => (i + 1) % n,
                        Some(i) => (i + n - 1) % n,
                        None => 0,
                    };
                    self.model.active = Some(order[j].clone());
                }
            }
            // ---- tabs
            "tab.new" => {
                let name = arg(a, "name").unwrap_or_default();
                let r = self.new_tab(owned(a, "space"), name, owned(a, "folder"), argv(a), arg(a, "task"), tx);
                self.answer(r);
            }
            "tab.close" => {
                let Some(id) = owned(a, "id").or(active_ctx) else { return self.fail("no tab to close") };
                let Some(p) = self.model.space_of(&id) else { return self.fail(format!("no tab {id:?}")) };
                // The last tab takes its space with it: ask like closing the space.
                if p.tabs.len() == 1 {
                    let mut args = json!({ "id": p.id });
                    args["confirmed"] = a.get("confirmed").cloned().unwrap_or(Value::Null);
                    return self.dispatch("space.close", &args, person, tx);
                }
                self.close_tab(&id, tx);
            }
            "tab.close_others" => {
                let Some(id) = owned(a, "id").or(active_ctx) else { return self.fail("no tab to keep") };
                let Some(p) = self.model.space_of(&id) else { return self.fail(format!("no tab {id:?}")) };
                let others: Vec<(String, usize)> = p.tabs.iter().filter(|t| t.id != id).map(|t| (t.id.clone(), t.root.panes().len())).collect();
                if a.get("confirmed").and_then(Value::as_bool) != Some(true) {
                    if !person { return self.fail("tab.close_others ends their terminals: pass confirmed: true") }
                    let Some((title, detail)) = rundr_ui::menus::close_others_words(others.len(), others.iter().map(|o| o.1).sum()) else { return self.fail("this space has no other tab") };
                    return self.confirm(&title, &detail, "Close tabs", name, json!({ "id": id, "confirmed": true }));
                }
                others.iter().for_each(|(other, _)| self.close_tab(other, tx));
            }
            "tab.rename" => {
                let Some(id) = owned(a, "id").or(active_ctx) else { return self.fail("no tab to rename") };
                let Some(name) = arg(a, "name") else { return self.fail("tab.rename needs name (empty: its number)") };
                let Some(c) = self.model.tab_mut(&id) else { return self.fail(format!("no tab {id:?}")) };
                c.rename(name);
            }
            "tab.move" => {
                let (Some(id), Some(i)) = (arg(a, "id"), a.get("index").and_then(Value::as_u64)) else { return self.fail("tab.move needs id and index") };
                let Some(pid) = self.model.space_of(id).map(|p| p.id.clone()) else { return self.fail(format!("no tab {id:?}")) };
                let p = self.model.space_mut(&pid).unwrap();
                let from = p.tabs.iter().position(|c| c.id == id).unwrap();
                let c = p.tabs.remove(from);
                let to = (i as usize).saturating_sub(1).min(p.tabs.len());
                p.tabs.insert(to, c);
            }
            "tab.settle" | "tab.unsettle" => {
                let Some(id) = owned(a, "id").or(active_ctx) else { return self.fail("no tab") };
                let found = if name == "tab.settle" {
                    self.model.settle(&id, model::now_ms())
                } else {
                    self.model.tab(&id).is_some() && {
                        self.model.unsettle(&id);
                        true
                    }
                };
                if !found {
                    return self.fail(format!("no tab {id:?}"));
                }
            }
            "tab.select" => {
                // By position among the tabs the lists show (settled ones are put away).
                let id = match owned(a, "id") {
                    Some(id) => Some(id),
                    None => a.get("index").and_then(Value::as_u64).and_then(|i| {
                        let k = (i as usize).checked_sub(1)?;
                        self.model.active_space()?.tabs.iter().filter(|c| c.settled.is_none()).nth(k).map(|tab| tab.id.clone())
                    }),
                };
                if !id.is_some_and(|id| self.model.select_tab(&id)) {
                    return self.fail("no such tab");
                }
            }
            "tab.next" | "tab.prev" => {
                // The strip's order: the real tabs it draws; it wraps.
                let Some(space) = self.model.active_space() else { return };
                let shown = space.active_tab().map(|t| t.id.clone());
                let tabs: Vec<String> = space.tabs.iter().filter(|t| t.settled.is_none() || Some(&t.id) == shown.as_ref()).map(|t| t.id.clone()).collect();
                if let Some(i) = tabs.iter().position(|t| Some(t) == shown.as_ref()) {
                    let n = tabs.len();
                    let j = if name == "tab.next" { (i + 1) % n } else { (i + n - 1) % n };
                    if j != i {
                        self.model.select_tab(&tabs[j]);
                    }
                }
            }
            // ---- panes
            "pane.split" => {
                let axis = match arg(a, "direction") {
                    Some("right") => Axis::Row,
                    Some("down") => Axis::Column,
                    other => return self.fail(format!("pane.split direction is \"right\" or \"down\", not {other:?}")),
                };
                let r = self.split(owned(a, "pane"), axis, argv(a), tx);
                self.answer(r);
            }
            "pane.float" | "float.minimise" | "float.dock" => {
                if let Err(e) = self.float_command(name, a, tx) {
                    return self.fail(e);
                }
            }
            "pane.close" => {
                let Some(pane) = owned(a, "pane").or_else(|| self.float_keys().map(str::to_owned)).or_else(|| self.model.focused_pane()) else { return self.fail("no pane to close") };
                let Some(c) = self.model.tab_of(&pane) else { return self.fail(format!("no pane {pane:?}")) };
                if c.root.find(&pane).is_some_and(|n| !n.closable()) {
                    return;
                }
                // A pane that is starting has nothing to lose: it closes without asking (its start is cancelled, `starts`), the tab and the space with it when it was all they had.
                if rundr_core::starts::is_starting(&self.model, &pane) {
                    self.model.remove_pane(&pane);
                    return self.sync(tx);
                }
                if c.root.panes().len() == 1 {
                    let id = c.id.clone();
                    return self.dispatch("tab.close", &json!({ "id": id }), person, tx);
                }
                self.close_pane(&pane, tx);
            }
            "pane.zoom" => {
                let pane = owned(a, "pane").or_else(|| self.model.focused_pane());
                // The card draws the floating pane: zoom is of the panes the tree draws.
                if pane.as_deref().is_some_and(|p| self.float_pane() == Some(p)) {
                    return self.fail("The pane floats: dock it back to zoom it");
                }
                if let Some(pane) = pane
                    && let Some(ctx) = self.model.tab_of(&pane).map(|c| c.id.clone())
                    && let Some(c) = self.model.tab_mut(&ctx)
                    && c.root.panes().len() > 1
                {
                    c.zoomed = if c.zoomed.as_deref() == Some(pane.as_str()) { None } else { Some(pane.clone()) };
                    // The terminals are drawn again where the zoom puts them, and the zoomed pane is the focused one (the others are not shown): a keyboard that was in a terminal follows to it.
                    if self.model.focus_pane(&pane) && tx.focused().is_some_and(|k| k.starts_with("rundr-term")) { self.focus_element(tx) }
                }
            }
            "pane.focus" => {
                let pane = owned(a, "pane").or_else(|| arg(a, "terminal").and_then(|t| self.model.pane_of(t)));
                let Some(p) = pane.filter(|p| self.model.tab_of(p).is_some()) else { return self.fail("no such pane") };
                if self.float_focus(&p, tx) {
                    return;
                }
                self.model.focus_pane(&p);
                self.swapped.remove(&p);
            }
            "pane.go" | "pane.swap" => {
                let dir = arg(a, "direction").unwrap_or_default();
                if !matches!(dir, "left" | "right" | "up" | "down") {
                    return self.fail(format!("{name} direction is left, right, up or down, not {dir:?}"));
                }
                if let Some(from) = self.model.focused_pane()
                    && let Some(to) = self.neighbor(&from, dir)
                {
                    if name == "pane.swap" {
                        if let Some(ctx) = self.model.tab_of(&from).map(|c| c.id.clone())
                            && let Some(c) = self.model.tab_mut(&ctx)
                        {
                            c.root.swap(&from, &to);
                        }
                    } else {
                        self.model.focus_pane(&to);
                    }
                }
            }
            // ---- arranging (what dragging tabs and panes does, from the keyboard) and the history
            "tab.shift" | "tab.to_space" | "tab.merge" | "pane.move" | "pane.to_tab" | "pane.dock" => self.arrange(name, a),
            "nav.back" | "nav.forward" => {
                let r = self.nav_go(name == "nav.forward", tx);
                self.answer(r);
            }
            // ---- terminals
            "terminal.open" => {
                let argv = argv(a);
                let r = match arg(a, "place").unwrap_or("tab") {
                    "right" => self.split(None, Axis::Row, argv, tx),
                    "down" => self.split(None, Axis::Column, argv, tx),
                    _ => {
                        let name = owned(a, "name")
                            .or_else(|| argv.as_ref().and_then(|v| v.first()).map(|p| p.rsplit('/').next().unwrap_or(p).to_owned()))
                            .unwrap_or_else(|| "shell".into());
                        self.new_tab(None, &name, owned(a, "folder"), argv, None, tx)
                    }
                };
                self.answer(r);
            }
            "terminal.keep" => {
                let r = self.keep_terminal(arg(a, "terminal").unwrap_or_default(), arg(a, "place").unwrap_or("tab"));
                self.answer(r);
            }
            "closed.reopen" => self.closed_undo(None, tx),
            "terminal.park" => {
                let r = self.park_terminal(arg(a, "terminal").unwrap_or_default());
                self.answer(r);
            }
            "terminal.right_click" => {
                let to = match arg(a, "to") {
                    Some("program") => "program",
                    Some("menu") => "",
                    other => return self.fail(format!("terminal.right_click to is \"program\" or \"menu\", not {other:?}")),
                };
                let t = owned(a, "terminal").or_else(|| self.focused_address());
                let Some(t) = t.filter(|t| self.live.contains_key(t)) else { return self.fail("no such running terminal") };
                if let Some(core) = self.core.clone() {
                    self.host.spawn("rundr-label", move |_| {
                        if let Err(e) = core.call("terminal.label", json!({ "terminal": t, "labels": { "herdr.right-click": to } })) {
                            tracing::warn!("right-click label: {e:#}");
                        }
                    });
                }
            }
            "terminal.kill" => {
                let t = arg(a, "terminal").unwrap_or_default();
                if !self.live.contains_key(t) {
                    return self.fail(format!("no running terminal {t:?}"));
                }
                self.kill(&[t.to_owned()]);
            }
            "terminal.peek" => {
                let t = arg(a, "terminal").unwrap_or_default();
                if !self.live.contains_key(t) {
                    return self.fail(format!("no running terminal {t:?}"));
                }
                self.open_overlay(Overlay::Peek { address: t.to_owned() });
            }
            "terminal.show" => {
                let pane = owned(a, "pane").or_else(|| self.model.focused_pane());
                let target = arg(a, "terminal").filter(|t| self.live.contains_key(*t)).map(str::to_owned);
                if let Some(p) = pane {
                    match target {
                        // One with a pane of its own is shown there.
                        Some(t) if let Some(own) = self.model.pane_of(&t) => {
                            self.swapped.remove(&p);
                            self.model.focus_pane(&own);
                        }
                        Some(t) => {
                            self.swapped.insert(p.clone(), t);
                            self.model.focus_pane(&p);
                        }
                        None => {
                            self.swapped.remove(&p);
                        }
                    }
                }
            }
            "terminal.copy" => {
                self.copy_selection(tx);
                return;
            }
            "terminal.paste" => {
                self.paste(tx);
                return;
            }
            "terminal.paste_image" => {
                self.paste_image(None, tx);
                return;
            }
            "terminal.find" => {
                rundr_feature_terminal_safety::term_find_open(self, tx);
                return;
            }
            "terminal.prompt-prev" => {
                rundr_feature_terminal_safety::term_prompt_jump(self, -1);
                return;
            }
            "terminal.prompt-next" => {
                rundr_feature_terminal_safety::term_prompt_jump(self, 1);
                return;
            }
            // The terminals' colours (Settings › Terminal › Colours): an import with no path asks for the file first.
            "terminal.colors" | "terminal.colors-import" | "terminal.colors-ghostty" => {
                if name == "terminal.colors-import" && arg(a, "path").is_none() {
                    self.prompt = rune::TextEdit::new("");
                    self.prompt.focused = true;
                    return self.open_overlay(Overlay::Prompt { title: "Import a colour scheme".into(), hint: "The path of a Ghostty theme or config, or an iTerm2 .itermcolors file".into(), command: name.into(), args: json!({}) });
                }
                if let Err(e) = rundr_feature_settings::colours::run(self, name, a) {
                    return self.fail(e);
                }
                return;
            }
            // ---- agents
            "agent.focus" => {
                let t = arg(a, "terminal").unwrap_or_default().to_owned();
                if !self.live.contains_key(&t) {
                    return self.fail(format!("no running terminal {t:?}"));
                }
                self.focus_agent(&t);
            }
            "agent.next" | "agent.prev" => {
                let order = self.agent_order();
                if order.is_empty() {
                    return;
                }
                let current = self.shown_agent().map(|a| self.root_agent(&a));
                let n = order.len();
                let next = match current.and_then(|c| order.iter().position(|a| *a == c)) {
                    Some(i) if name == "agent.next" => (i + 1) % n,
                    Some(i) => (i + n - 1) % n,
                    None if name == "agent.next" => 0,
                    None => n - 1,
                };
                let addr = order[next].clone();
                self.focus_agent(&addr);
            }
            // The tools of the window (`toolbox`): frame rewind, search in files (before the Files pane's own `files.*`), dictation.
            "app.rewind" | "files.search" | "app.dictate" | "terminal.open-port" | "repositories.open" | "app.update" => {
                if let Err(e) = crate::toolbox::run(self, name, tx) {
                    return self.fail(e);
                }
                return;
            }
            // ---- the Change view
            name if name.starts_with("files.") => {
                if let Err(e) = rundr_feature_files::files_command(self, name, a, tx) {
                    return self.fail(e);
                }
                return;
            }
            "change.open" => {
                if let Err(e) = self.open_change(owned(a, "space"), tx) {
                    return self.fail(e);
                }
                return;
            }
            "change.close" => {
                self.close_change(tx);
                return;
            }
            "side.toggle" | "side.focus" | "side.maximize" | "side.close" | "agent.open" | "agent.close" => {
                if let Err(e) = self.side_command(name, a, tx) {
                    return self.fail(e);
                }
                return;
            }
            "change.instructions" => {
                if let Err(e) = self.open_instructions(owned(a, "space"), tx) {
                    return self.fail(e);
                }
                return;
            }
            "change.generate" => {
                if self.change_front().is_none() {
                    return self.fail("no Change view is shown");
                }
                let confirmed = a.get("confirmed").and_then(Value::as_bool) == Some(true);
                if let Err(e) = self.change_generate(confirmed) {
                    return self.fail(e);
                }
                return;
            }
            "change.refresh" => {
                if self.change_front().is_none() {
                    return self.fail("no Change view is shown");
                }
                if let Err(e) = self.change_refresh() {
                    return self.fail(e);
                }
                return;
            }
            // `q` takes off what Escape would and, with none of it left, closes the panel; Escape with none of it left gives the keyboard back to the terminals and keeps the panel.
            "change.back" | "change.peel" => {
                let close = name == "change.back";
                let peeled = if rundr_feature_files::files_front(self).is_some() {
                    rundr_feature_files::files_back(self, close, tx)
                } else if self.change_front().is_some() {
                    if close {
                        self.change_back(tx);
                        true
                    } else {
                        self.change_peel(tx)
                    }
                } else {
                    return self.fail("no Change view is shown");
                };
                if !peeled {
                    self.side_leave(tx);
                }
                return;
            }
            "change.move" | "change.search" | "change.expand" | "change.toggle_file" | "change.mark" | "change.select" | "change.note" | "change.notes" | "change.ask" | "change.files" | "change.grep" | "change.summary" | "change.tree" => {
                let act = match name {
                    "change.move" => arg(a, "to").and_then(Act::motion),
                    "change.search" => arg(a, "to").and_then(Act::search),
                    "change.mark" => arg(a, "scope").and_then(Act::mark),
                    "change.select" => arg(a, "to").and_then(Act::select),
                    "change.note" => arg(a, "scope").and_then(Act::note),
                    "change.notes" => Some(Act::OpenNotes),
                    "change.ask" => Some(Act::Ask),
                    "change.files" => Some(Act::OpenFiles),
                    "change.grep" => Some(Act::OpenGrep),
                    "change.summary" => Some(Act::OpenSummary),
                    "change.tree" => match arg(a, "to") {
                        None | Some("toggle") => Some(Act::TreeToggle),
                        Some("focus") => Some(Act::TreeFocus),
                        _ => None,
                    },
                    "change.expand" => Some(Act::Activate),
                    _ => Some(Act::FoldFile),
                };
                let Some(act) = act else { return self.fail(format!("{name}: no such motion {:?}", arg(a, "to").or_else(|| arg(a, "scope")).unwrap_or_default())) };
                if rundr_feature_files::files_front(self).is_some() {
                    rundr_feature_files::files_act(self, act, tx);
                    return;
                }
                if self.change_front().is_none() {
                    return self.fail("no Change view is shown");
                }
                self.change_act(act, tx);
                return;
            }
            "change.note_delete" => {
                self.change_note_delete_cmd(a, tx);
                return;
            }
            "change.option" => {
                let Some(opt) = arg(a, "name").and_then(rundr_change::options::Opt::parse) else { return self.fail("change.option: name is \"whitespace\", \"tests\", \"wrap\", \"style\", \"layout\" or \"discussion\"") };
                if arg(a, "name") == Some("wrap") && let Some(space) = rundr_feature_files::files_front(self).map(str::to_owned) {
                    rundr_feature_files::files_toggle_wrap(self, &space, tx);
                    return;
                }
                if self.change_front().is_none() {
                    return self.fail("no Change view is shown");
                }
                if let Err(e) = self.change_set_option(opt, arg(a, "value"), tx) {
                    return self.fail(e);
                }
                return;
            }
            "change.commits" => {
                let Some(id) = self.change_front().map(str::to_owned) else { return self.fail("no Change view is shown") };
                self.change_open_commits(&id);
                return;
            }
            "change.reload" => {
                if let Err(e) = self.change_reload_uncommitted() {
                    return self.fail(e);
                }
                return;
            }
            "sends.show_changes" | "sends.show_terminal" => {
                if let Err(e) = self.record_command(name, arg(a, "record"), tx) {
                    return self.fail(e);
                }
                return;
            }
            "sends.queue" => {
                let held = self.focused_address().and_then(|address| self.automations.as_ref()?.client.queued_for(&address)).or_else(|| {
                    let space = self.model.active_space()?;
                    let key = self.auto_workspace(space).key;
                    self.automations.as_ref()?.client.queued_in(&key).into_iter().next()
                });
                match held {
                    Some(held) => self.queue_open(&held.workspace, &held.terminal, tx),
                    None => self.toast("Nothing is queued", "Send a note or a question to an agent that is working and choose Send when it\u{2019}s idle", false, None),
                }
                return;
            }
            "change.tell_notes" => {
                self.change_tell_notes(None, tx);
                return;
            }
            "change.commit" => {
                if let Err(e) = self.change_commit_command(arg(a, "to").unwrap_or_default(), tx) {
                    return self.fail(e);
                }
                return;
            }
            "change.mode" => {
                let Some(mode) = arg(a, "mode").and_then(Mode::parse) else { return self.fail("change.mode is \"overview\", \"walkthrough\" or \"review\"") };
                if self.change_front().is_none() {
                    return self.fail("no Change view is shown");
                }
                self.change_mode(mode, tx);
                return;
            }
            "change.discussion" => {
                if arg(a, "to").is_some_and(|to| to != "unresolved") {
                    return self.fail("change.discussion: to is \"unresolved\"");
                }
                if self.change_front().is_none() {
                    return self.fail("no Change view is shown");
                }
                return self.change_discussion_jump(tx);
            }
            "change.unseen" => return rundr_feature_review::summary::show_unseen(self, tx),
            "change.overview" => {
                let Some(section) = arg(a, "section").and_then(rundr_feature_overview::Section::parse) else { return self.fail("change.overview: section is \"description\", \"discussion\", \"checks\" or \"commits\"") };
                let Some(id) = self.change_front().map(str::to_owned) else { return self.fail("no Change view is shown") };
                // The page is shown first; the jump is made once it has been laid out.
                if self.changes.get(&id).is_none_or(|v| v.mode != Mode::Overview) {
                    self.change_mode(Mode::Overview, tx);
                }
                if let Some(v) = self.changes.get_mut(&id) {
                    v.views.overview.pending = Some(section);
                }
                return;
            }
            "change.walk" => {
                let to = arg(a, "to").unwrap_or_default();
                if rundr_feature_walkthrough::playback::WalkAct::parse(to).is_none() {
                    return self.fail(format!("change.walk: no such action {to:?}: layout, layout-read, layout-play, map, steps, up, down, play, next, previous, replay, faster, slower, speed, mute, open, pan-left, pan-right, pan-up, pan-down, recentre, code-grow, code-shrink, code-auto, here"));
                }
                if self.change_front().is_none() {
                    return self.fail("no Change view is shown");
                }
                self.change_walk(to, tx);
                return;
            }
            // ---- merge requests
            "request.open" => {
                let Some(id) = owned(a, "space").or_else(|| self.model.active.clone()) else { return self.fail("no space to open a request for") };
                if let Err(e) = self.open_request(&id) {
                    return self.fail(e);
                }
                return;
            }
            "requests.refresh" => {
                if let Err(e) = self.refresh_requests() {
                    return self.fail(e);
                }
                return;
            }
            // ---- the app
            "sidebar.toggle" => {
                self.toggle_sidebar();
                self.narrow_effects(tx);
            }
            "focus.next_region" | "focus.prev_region" => self.focus_region(name == "focus.next_region", tx),
            "app.help" => self.open_overlay(Overlay::Help),
            #[cfg(feature = "dev")]
            "app.frame_times" => {
                if let Err(why) = rundr_perf::frames::toggle() {
                    return self.fail(why);
                }
            }
            "app.machines" => self.open_overlay(Overlay::Machines),
            "app.open_in" => {
                if rundr_feature_open_in::menu::open_given(self, a) { return; }
                if let Err(e) = self.open_in_command(arg(a, "with")) {
                    return self.fail(e);
                }
                return;
            }
            "machine.add" => self.open_machine_add(),
            "worktree.new" => {
                if let Err(e) = self.open_worktree(owned(a, "space")) {
                    return self.fail(e);
                }
                return;
            }
            "app.palette" => {
                self.palette = Default::default();
                self.page.shortcuts.rebind = rundr_settings::recorder::State::Idle;
                self.open_overlay(Overlay::Palette);
                return;
            }
            "app.settings" => {
                let section = arg(a, "section");
                // The key and the sidebar's row open the page, and press again to go back; a section asked for opens at it.
                if self.page.open && section.is_none() {
                    rundr_feature_settings::close_settings(self);
                } else {
                    rundr_feature_settings::open_settings(self, section);
                }
                return;
            }
            "automations.open" => {
                let space = arg(a, "space").map(str::to_owned);
                // The key and the sidebar's row open the page, and press again to go back; a space asked for opens on its own layer.
                let activity = arg(a, "tab") == Some("activity");
                if self.autos.is_open() && space.is_none() && !activity {
                    rundr_feature_automations_ui::close_autos(self);
                } else {
                    let workspace = space.as_deref().and_then(|sp| rundr_feature_automations_ui::autos_key_of_space(self, sp));
                    if activity { rundr_feature_automations_ui::trace::autos_activity(self, workspace) } else { rundr_feature_automations_ui::open_autos(self, workspace) }
                }
                return;
            }
            "automations.pause_all" => {
                rundr_feature_automations_ui::autos_run_all(self, false);
                return;
            }
            "automations.resume_all" => {
                rundr_feature_automations_ui::autos_run_all(self, true);
                return;
            }
            "automations.start_engine" => {
                self.engine_ask();
                return;
            }
            "automations.why" => {
                self.why_focused(tx);
                return;
            }
            "automation.ask_done" => {
                self.finish_overlay(crate::overlay::machine::Kind::Palette);
                return;
            }
            "automation.answer" => {
                self.ask_answer();
                return;
            }
            "automation.run" => {
                // The workspace of the space in front, and no event: what the Run now dialog of the page last loaded is for the page's run.
                let id = arg(a, "id").unwrap_or_default().to_owned();
                let workspace = self.model.active_space().and_then(|sp| self.automations.as_ref()?.workspace_key(&sp.id));
                rundr_feature_automations_ui::autos_run_by_hand(self, &id, workspace);
                return;
            }
            "automations.held_send" | "automations.held_edit" | "automations.held_discard" => {
                let focused = self.focused_address();
                let held = match rundr_feature_automations_ui::autos_held_target(self, name, arg(a, "workspace"), arg(a, "terminal"), focused.as_deref()) {
                    Ok(held) => held,
                    Err(why) => return self.fail(why),
                };
                let Some((workspace, terminal)) = held else { return self.toast("Nothing is held for this terminal", "An automation that holds for you keeps its message for the agent; none has one for the terminal that has the keyboard", false, None) };
                // What the person was shown (the strip or the row names it as `held`), else what the window holds now: a message that came after is refused, in words, to the caller.
                let Ok(asked) = rundr_feature_automations_ui::autos_held_asked(self, name, &workspace, &terminal, arg(a, "held")).map_err(|why| self.fail(why)) else { return };
                let asked = asked.as_deref();
                match name {
                    "automations.held_send" => rundr_feature_automations_ui::autos_held_send(self, &workspace, &terminal, asked),
                    "automations.held_edit" => rundr_feature_automations_ui::autos_held_edit(self, &workspace, &terminal, asked, tx),
                    _ if a.get("confirmed").and_then(Value::as_bool) == Some(true) => {
                        rundr_feature_automations_ui::autos_held_discard_confirmed(self, &workspace, &terminal, asked);
                        // The message's strip goes with it. Asked from the strip with a key (the keyboard was on one of its buttons), the question hands the keyboard back to a button that is gone; asked with a press, the keyboard may be nowhere. Either way the strip's own terminal has it (never nothing, never Close pane).
                        let strip = self.model.pane_of(&terminal).is_some_and(|pane| self.overlays.owed_opener().is_some_and(|k| k.starts_with("held-") && k.ends_with(&format!("-{pane}"))));
                        if strip || self.focused_address().as_deref() == Some(terminal.as_str()) { self.model.focus_pane_of(&terminal); self.follow_focus(tx); self.focus_element_ringed(tx, false) } else { self.keyboard_back(tx) }
                    }
                    _ => return self.confirm("Discard the held message?", "It is dropped and never sent; the history says it was discarded.", "Discard", "automations.held_discard", json!({ "workspace": workspace, "terminal": terminal, "held": asked, "confirmed": true })),
                }
                // The engine answers off the UI thread, and may still refuse (what it holds is newer than the window's copy): the caller is told it was asked, not that it was done. A refusal is the strip's words.
                self.answer(Ok(json!({ "pending": true })));
                return;
            }
            "app.reset" if a.get("confirmed").and_then(Value::as_bool) != Some(true) => self.confirm("Reset keys and view?", "keys.json and the saved view are set aside, kept next to the files with the time in their names, and the keys and the view go back to the defaults.", "Reset", "app.reset", json!({ "confirmed": true })),
            "app.reset" => self.reset(),
            "app.theme" => {
                let name = arg(a, "name").unwrap_or_default();
                let Some(theme) = rundr_settings::Theme::parse(name) else { return self.fail(format!("no theme {name:?}: dark, light or system")) };
                self.settings.theme = theme;
                self.write_settings();
            }
            "app.color_theme" => match arg(a, "name") {
                None => {
                    self.open_theme_picker(tx);
                    return;
                }
                Some(id) => {
                    if rundr_ui::theme::known(id) != id {
                        return self.fail(format!("no colour theme {id:?}: see Theme\u{2026} in the palette for the list"));
                    }
                    self.choose_color_theme(id);
                }
            },
            "app.text_rendering" => {
                let (facts, now) = (rundr_settings::rendering::Facts::here(), self.settings.text_renderer);
                let next = arg(a, "name").map_or(Some(now.cycle(facts)), |n| Some(rundr_settings::rendering::TextRenderer::parse(n)).filter(|r| r.name() == n));
                let Some(next) = next else { return self.fail("no such text rendering: see Settings \u{203a} Appearance \u{203a} Text rendering for the list".to_owned()) };
                self.settings.text_renderer = next;
                self.write_settings();
            }
            "app.zoom_in" | "app.zoom_out" | "app.zoom_reset" => {
                let steps = match name {
                    "app.zoom_in" => 1,
                    "app.zoom_out" => -1,
                    _ => 0,
                };
                self.settings.zoom = rundr_settings::next_zoom(self.settings.zoom, steps);
                self.write_settings();
            }
            "app.quit" => {
                // The first time the window is quit with automations running on without it, the person is told so: the quit waits for the dialog's own "Quit".
                if !self.keep_quit(arg(a, "notice").is_some()) {
                    return;
                }
                // The window quits at once: `on_quit` saves what is the window's and leaves the rest to the goodbye (`rundr_core::goodbye`).
                self.change_flush(true);
                tx.quit();
                return;
            }
            "window.close" => {
                tx.close_window();
                return;
            }
            "window.minimize" => {
                tx.minimize();
                return;
            }
            "window.maximize" => {
                tx.toggle_maximized();
                return;
            }
            other => return self.fail(format!("command {other:?} is listed but not handled")),
        }
        self.sync(tx);
    }

    /// The escape hatch: set keys.json and the saved view aside, back to the default screen.
    fn reset(&mut self) {
        for name in ["keys.json", "view.json", "ui.json"] {
            let path = rundr_settings::file(name);
            if path.exists() && !crate::scenes::requested() {
                let aside = path.with_extension(format!("old-{}", model::now_ms()));
                let _ = std::fs::rename(&path, aside);
            }
        }
        let (keymap, problems) = crate::keys::load();
        self.set_keymap(keymap);
        self.keys_problems = problems;
        self.ui = Default::default();
        self.save_ui();
        self.initial_view = None;
        self.written_view.clear();
        self.toast("Reset", "keys.json and the saved view were set aside.", false, None);
    }

    /// The nearest visible pane in a direction, by what's on screen.
    fn neighbor(&self, from: &str, dir: &str) -> Option<String> {
        // A narrow window shows the focused pane alone (`narrow::one_pane`), so what is on screen has no neighbours: they are the panes before and after it.
        if let Some(tab) = self.model.active_tab().filter(|tab| crate::narrow::one_pane(self, tab).is_some()) {
            let panes: Vec<&str> = self.tree_blocks(tab).iter().filter(|n| n.is_pane()).map(|n| n.id.as_str()).collect();
            let at = panes.iter().position(|p| *p == from)?;
            let to = if matches!(dir, "left" | "up") { at.checked_sub(1)? } else { at + 1 };
            return panes.get(to).map(|p| (*p).to_owned());
        }
        let cur = *self.rects.get(from)?;
        let tab = self.model.active_tab()?;
        let candidates: Vec<(String, [f32; 4])> = self
            .tree_blocks(tab)
            .iter()
            .filter(|n| n.is_pane() && n.id != from)
            .filter_map(|n| Some((n.id.clone(), *self.rects.get(&n.id)?)))
            .collect();
        rundr_core::geometry::neighbor(cur, &candidates, dir).map(str::to_owned)
    }

    /// The address of the terminal that has the keyboard: the focused pane's (or what's swapped into it).
    pub fn focused_address(&self) -> Option<String> {
        if let Some(a) = self.is_peeking() {
            return Some(a.to_owned());
        }
        let pane = self.model.focused_pane()?;
        self.swapped.get(&pane).cloned().or_else(|| self.model.address_of(&pane))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A state with no core and its files in a folder of its own, as a headless test needs; the folder goes when the guard does.
    fn state(name: &str) -> (Rundr, rundr_testkit::tmp::Tmp) {
        let home = rundr_testkit::tmp::Tmp::new(&format!("dispatch-{name}"));
        rundr_settings::set_test_home(home.to_path_buf());
        // The handle is only for posting to a window that never opens in a test.
        let app = rune::App::new(rune::AppSpec::new("test", (1.0, 1.0), || unreachable!("tests never open a window"), |_: &Rundr, _: &mut rune::Cx<Rundr>| rune::el()));
        let mut s = Rundr::new(crate::state::Host { handle: app.handle() });
        s.boot.state = rundr_core::boot::State::Live;
        (s, home)
    }

    #[test]
    fn every_command_in_the_table_reaches_its_handler() {
        // A name in the table that `dispatch` doesn't match (a typo, a command added to one and
        // not the other) is answered "not handled"; any other answer, an error about missing
        // arguments or no core included, came from the command's own code.
        let (mut s, _home) = state("table");
        let mut tx = Tx::default();
        for c in commands::all() {
            s.reply = None;
            s.dispatch(c.name, &json!({}), false, &mut tx);
            let answer = s.reply.take().unwrap_or_else(|| json!({ "ok": true }));
            let error = answer["error"].as_str().unwrap_or_default();
            assert!(!error.contains("not handled"), "{}: {error}", c.name);
        }
    }

    #[test]
    fn a_name_the_table_does_not_list_is_refused_before_dispatch() {
        let (mut s, _home) = state("unknown");
        let answer = s.run_as("space.explode", json!({}), false, &mut Tx::default()); // undeclared on purpose: the refusal of an unknown name is the test
        assert!(answer["error"].as_str().unwrap().contains("unknown command"));
        let typo = s.run_as("tab.new", json!({ "nam": "x" }), false, &mut Tx::default()); // undeclared on purpose: the refusal is the test
        assert!(typo["error"].as_str().unwrap().contains("unknown argument(s): nam"));
    }

}
