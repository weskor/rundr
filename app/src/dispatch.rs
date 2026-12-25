//! Commands: the one way to change anything. Keys, the palette, clicks and menus all run
//! them (`run`), each producing what it made or why not. Ported from herdr-app's `window.rs`
//! (`run_as`, `dispatch`, the creating helpers) without the mod and layout commands.

mod features;
mod window;

use crate::state::{Overlay, Rundr};
use crate::starts::New;
use rundr_core::{launch, layout::{Axis, Edge}};
use rundr_kernel::command::{arg, owned};
use rundr_kernel::window_command::{self, NewSpace, NewTab, WindowCommand};
use crate::{agents, commands, titles};
use rundr_shell::starts::Place;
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
        if !self.boot_live() && !rundr_shell::boot::allowed(name) {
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
        match WindowCommand::read(name, &args) {
            Some(Ok(command)) => self.dispatch(command, person, tx),
            Some(Err(why)) => self.fail(why),
            None => self.dispatch_feature(name, &args, tx),
        }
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
        self.over.prompt = rune::TextEdit::new(current.unwrap_or_default());
        self.over.prompt.anchor = 0;
        self.over.prompt.focused = true;
        self.open_overlay(Overlay::Prompt { title: title.into(), hint: hint.into(), command: name.into(), args });
    }

    fn confirm(&mut self, title: &str, detail: &str, action: &str, command: &str, args: Value) {
        self.open_overlay(Overlay::Confirm { title: title.into(), detail: detail.into(), action: action.into(), command: command.into(), args });
    }

    // ---- creating terminals -------------------------------------------------

    /// A space with its first tab and terminal, shown at once: the pane is a placeholder (`starts`) while herdr-core is asked, off the UI thread, for its terminal.
    /// `machine`: another machine (`hc machine ls`); its space starts in that machine's home.
    fn new_space(&mut self, new: NewSpace, tx: &mut Tx) -> Result<Value, String> {
        let NewSpace { name, folder, tab, argv, task, machine } = new;
        let on = machine.as_deref();
        // The focused pane's folder only means something on its own machine.
        let here = || {
            self.model
                .focused_pane()
                .and_then(|p| self.model.address_of(&p))
                .filter(|a| a.split_once('/').map(|(m, _)| m) == on)
                .and_then(|a| self.known.cwds.get(&a).cloned())
        };
        let folder = folder.or_else(here).unwrap_or_else(|| if on.is_some() { String::new() } else { self.home() });
        let (space, ctx, pane) = (self.model.fresh_id_on("sp", on), self.model.fresh_id_on("tb", on), self.model.fresh_id_on("p", on));
        let ctx_name = tab.as_deref().map(str::trim).unwrap_or_default();
        let place = Place::Space { space: space.clone(), tab: ctx.clone(), name: name.as_deref().unwrap_or_default().trim().to_owned(), folder: folder.clone(), machine: machine.clone(), tab_name: ctx_name.to_owned() };
        let run = launch::agent_argv(self.taught(&argv, on), task.as_deref(), on).or(argv.clone());
        self.start_terminal(New { pane: &pane, place, asked: argv, run, name: ctx_name, cwd: folder, space: &space, ctx: &ctx, on }, json!({}), tx)?;
        Ok(json!({ "space": space, "tab": ctx, "pane": pane, "pending": true }))
    }

    /// A tab in a space (default: the shown one), shown at once.
    fn new_tab(&mut self, new: NewTab, tx: &mut Tx) -> Result<Value, String> {
        let NewTab { name, space, folder, argv, task } = new;
        let name = name.as_deref().unwrap_or_default().trim();
        let space = space.or_else(|| self.model.active_space().map(|p| p.id.clone())).ok_or("no space yet: make one first (space.new)")?;
        if self.model.space(&space).is_none() {
            return Err(format!("no space {space:?}"));
        }
        let folder = folder.unwrap_or_else(|| self.folder_for(&space));
        let on = self.machine_of(&space);
        let (ctx, pane) = (self.model.fresh_id_on("tb", on.as_deref()), self.model.fresh_id_on("p", on.as_deref()));
        let place = Place::Tab { space: space.clone(), tab: ctx.clone(), tab_name: name.to_owned() };
        let run = launch::agent_argv(self.taught(&argv, on.as_deref()), task.as_deref(), on.as_deref()).or(argv.clone());
        self.start_terminal(New { pane: &pane, place, asked: argv, run, name, cwd: folder, space: &space, ctx: &ctx, on: on.as_deref() }, json!({}), tx)?;
        Ok(json!({ "space": space, "tab": ctx, "pane": pane, "pending": true }))
    }

    fn split(&mut self, pane: Option<String>, axis: Axis, argv: Option<Vec<String>>, tx: &mut Tx) -> Result<Value, String> {
        let target = pane.or_else(|| self.model.focused_pane()).ok_or("no pane to split")?;
        let (Some(p), Some(c)) = (self.model.space_of(&target), self.model.tab_of(&target)) else { return Err(format!("no pane {target:?}")) };
        let (space, ctx, folder) = (p.id.clone(), c.id.clone(), p.folder.clone());
        let target_addr = self.model.address_of(&target);
        let cwd = target_addr.as_ref().and_then(|a| self.known.cwds.get(a).cloned()).unwrap_or(folder);
        // A split stays on the machine of the pane it splits (else its space's).
        let on = target_addr.and_then(|a| a.split_once('/').map(|(m, _)| m.to_owned())).or_else(|| self.machine_of(&space));
        let new = self.model.fresh_id_on("p", on.as_deref());
        let place = Place::Split { target, axis };
        self.start_terminal(New { pane: &new, place, asked: argv.clone(), run: argv, name: "", cwd, space: &space, ctx: &ctx, on: on.as_deref() }, json!({}), tx)?;
        Ok(json!({ "pane": new, "pending": true }))
    }

    /// Gives a running terminal without a pane (a sub-agent, say) one in the shown space and
    /// focuses it; already in a pane: focuses that.
    fn keep_terminal(&mut self, addr: &str, place: window_command::Place) -> Result<Value, String> {
        if let Some(p) = self.model.pane_of(addr) {
            self.model.focus_pane(&p);
            return Ok(json!({ "pane": p }));
        }
        if !self.known.live.contains_key(addr) {
            return Err(format!("no running terminal {addr:?}"));
        }
        if self.known.changing.contains(addr) {
            return Err("This terminal already has a pane change in progress.".into());
        }
        let space = self.model.active_space().map(|p| p.id.clone()).ok_or("no space to keep it in")?;
        let machine = self.machine_of(&space);
        if addr.split_once('/').map(|(m, _)| m) != machine.as_deref() {
            return Err("A terminal's pane must stay on its own machine.".into());
        }
        self.require_document(machine.as_deref())?;
        let target = matches!(place, window_command::Place::Beside(_)).then(|| self.model.focused_pane()).flatten();
        let ctx = target.as_deref().and_then(|p| self.model.tab_of(p)).map(|t| t.id.clone()).unwrap_or_else(|| self.model.fresh_id_on("tb", machine.as_deref()));
        let pane = self.model.fresh_id_on("p", machine.as_deref());
        let name = self
            .known.live
            .get(addr)
            .map(|r| r.name.clone())
            .filter(|s| !s.is_empty())
            .or_else(|| self.model.agents.get(addr).and_then(|a| a.app.as_deref()).map(titles::agent_name))
            .unwrap_or_else(|| addr.to_owned());
        let reply = json!({"pending":true,"terminal":addr,"pane":pane,"tab":ctx});
        self.start_terminal_change(addr.to_owned(), TerminalChange::Keep { space, tab: ctx, pane, name, target, axis: if let window_command::Place::Beside(axis) = place { axis } else { Axis::Column } });
        Ok(reply)
    }

    /// Parking changes labels/keep in the background; only a successful reply removes the pane.
    fn park_terminal(&mut self, addr: &str) -> Result<Value, String> {
        self.require_document(addr.split_once('/').map(|(m, _)| m))?;
        if self.known.changing.contains(addr) {
            return Err("This terminal already has a pane change in progress.".into());
        }
        self.start_terminal_change(addr.to_owned(), TerminalChange::Park);
        Ok(json!({"pending":true,"terminal":addr}))
    }

    fn start_terminal_change(&mut self, address: String, change: TerminalChange) {
        let core = self.link.core.clone();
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
        self.known.changing.insert(address.clone());
        if let TerminalChange::Keep { tab, target: None, .. } = &change {
            self.known.keeping.insert(address.clone(), tab.clone());
        }
        let generation = self.link.generation;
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
                if generation == s.link.generation {
                    s.apply_terminal_change(address, change, result, tx);
                }
            });
        });
    }

    fn apply_terminal_change(&mut self, address: String, change: TerminalChange, result: Result<(), String>, tx: &mut Tx) {
        self.known.changing.remove(&address);
        self.known.keeping.remove(&address);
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
                if !self.known.live.contains_key(&address) {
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
        let Some(core) = self.link.core.clone() else { return };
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
        agents::doomed(&self.known.live, addresses)
    }

    // ---- the agent list's order ---------------------------------------------

    /// What the agents list shows: terminals with a status that sit in a pane.
    pub fn agent_rows(&self) -> Vec<agents::Agent> {
        agents::rows(&self.model, &self.home())
    }

    /// Every terminal core lists, for the sub-agent trees.
    pub fn kids(&self) -> Vec<agents::Kid> {
        agents::kids(&self.known.live)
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
            self.panes.swapped.remove(&p);
        } else {
            self.open_overlay(Overlay::Peek { address: addr.to_owned() });
        }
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
        self.keys.problems = problems;
        self.ui = Default::default();
        self.save_ui();
        self.link.forget_view();
        self.toast("Reset", "keys.json and the saved view were set aside.", false, None);
    }

    /// The nearest visible pane in a direction, by what's on screen.
    fn neighbor(&self, from: &str, dir: Edge) -> Option<String> {
        // A narrow window shows the focused pane alone (`narrow::one_pane`), so what is on screen has no neighbours: they are the panes before and after it.
        if let Some(tab) = self.model.active_tab().filter(|tab| crate::narrow::one_pane(self, tab).is_some()) {
            let panes: Vec<&str> = self.tree_blocks(tab).iter().filter(|n| n.is_pane()).map(|n| n.id.as_str()).collect();
            let at = panes.iter().position(|p| *p == from)?;
            let to = if matches!(dir, Edge::Left | Edge::Top) { at.checked_sub(1)? } else { at + 1 };
            return panes.get(to).map(|p| (*p).to_owned());
        }
        let cur = *self.panes.rects.get(from)?;
        let tab = self.model.active_tab()?;
        let candidates: Vec<(String, [f32; 4])> = self
            .tree_blocks(tab)
            .iter()
            .filter(|n| n.is_pane() && n.id != from)
            .filter_map(|n| Some((n.id.clone(), *self.panes.rects.get(&n.id)?)))
            .collect();
        rundr_shell::geometry::neighbor(cur, &candidates, dir).map(str::to_owned)
    }

    /// The address of the terminal that has the keyboard: the focused pane's (or what's swapped into it).
    pub fn focused_address(&self) -> Option<String> {
        if let Some(a) = self.is_peeking() {
            return Some(a.to_owned());
        }
        let pane = self.model.focused_pane()?;
        self.panes.swapped.get(&pane).cloned().or_else(|| self.model.address_of(&pane))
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
        s.boot.state = rundr_shell::boot::State::Live;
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
            match WindowCommand::read(c.name, &json!({})) {
                Some(read) => drop(read.map(|command| s.dispatch(command, false, &mut tx))),
                None => s.dispatch_feature(c.name, &json!({}), &mut tx),
            }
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
