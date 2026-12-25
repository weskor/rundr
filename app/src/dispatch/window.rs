//! What each of the window's own commands does. A command arrives read (`WindowCommand`), so this is a match with an arm for every one: one that nothing carries out does not compile. An arm that ends in
//! `return` changed nothing the shared layout has; the others are followed by `sync`.

use super::Rundr;
use crate::state::Overlay;
use rundr_change::Mode;
use rundr_core::model;
use rundr_kernel::window_command::{Held, HeldAct, NewTab, Place, Step, WindowCommand};
use rune::Tx;
use serde_json::json;

impl Rundr {
    pub(super) fn dispatch(&mut self, command: WindowCommand, person: bool, tx: &mut Tx) {
        use WindowCommand as C;
        let active_ctx = self.model.active_tab().map(|c| c.id.clone());
        match command {
            // ---- spaces
            C::SpaceNew(new) => {
                let r = self.new_space(new, tx);
                self.answer(r);
            }
            C::SpaceClose { id, confirmed } => {
                let Some(id) = id.or_else(|| self.model.active.clone()) else { return self.fail("no space to close") };
                let Some(p) = self.model.space(&id) else { return self.fail(format!("no space {id:?}")) };
                if !confirmed {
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
            C::SpaceRename { id, name } => {
                let Some(id) = id.or_else(|| self.model.active.clone()) else { return self.fail("no space to rename") };
                let Some(p) = self.model.space_mut(&id) else { return self.fail(format!("no space {id:?}")) };
                p.rename(&name);
            }
            C::SpaceMove { id, target, before } => {
                if let Err(error) = self.space_move(&id, &target, before) {
                    return self.fail(error);
                }
            }
            C::SpaceShift { id, up } => {
                let Some(id) = id.or_else(|| self.model.active.clone()) else { return self.fail("no space to move") };
                if let Err(error) = self.space_shift(&id, up) {
                    return self.fail(error);
                }
            }
            C::SpaceSelect { id, index } => {
                // By id, or by position among the spaces (the rail's numbers).
                let id = id.or_else(|| self.space_order().get(index?.checked_sub(1)?).cloned());
                match id.filter(|id| self.model.space(id).is_some()) {
                    Some(id) => self.model.active = Some(id),
                    None => return self.fail("no such space"),
                }
            }
            C::SpaceStep(step) => {
                let order = self.space_order();
                let n = order.len();
                let at = self.model.active.as_ref().and_then(|id| order.iter().position(|o| o == id));
                if n > 0 {
                    let j = match at {
                        Some(i) if step == Step::Next => (i + 1) % n,
                        Some(i) => (i + n - 1) % n,
                        None => 0,
                    };
                    self.model.active = Some(order[j].clone());
                }
            }
            // ---- tabs
            C::TabNew(new) => {
                let r = self.new_tab(new, tx);
                self.answer(r);
            }
            C::TabClose { id, confirmed } => {
                let Some(id) = id.or(active_ctx) else { return self.fail("no tab to close") };
                let Some(p) = self.model.space_of(&id) else { return self.fail(format!("no tab {id:?}")) };
                // The last tab takes its space with it: ask like closing the space.
                if p.tabs.len() == 1 {
                    let id = Some(p.id.clone());
                    return self.dispatch(C::SpaceClose { id, confirmed }, person, tx);
                }
                self.close_tab(&id, tx);
            }
            C::TabCloseOthers { id, confirmed } => {
                let Some(id) = id.or(active_ctx) else { return self.fail("no tab to keep") };
                let Some(p) = self.model.space_of(&id) else { return self.fail(format!("no tab {id:?}")) };
                let others: Vec<(String, usize)> = p.tabs.iter().filter(|t| t.id != id).map(|t| (t.id.clone(), t.root.panes().len())).collect();
                if !confirmed {
                    if !person { return self.fail("tab.close_others ends their terminals: pass confirmed: true") }
                    let Some((title, detail)) = rundr_ui::menus::close_others_words(others.len(), others.iter().map(|o| o.1).sum()) else { return self.fail("this space has no other tab") };
                    return self.confirm(&title, &detail, "Close tabs", "tab.close_others", json!({ "id": id, "confirmed": true }));
                }
                others.iter().for_each(|(other, _)| self.close_tab(other, tx));
            }
            C::TabRename { id, name } => {
                let Some(id) = id.or(active_ctx) else { return self.fail("no tab to rename") };
                let Some(c) = self.model.tab_mut(&id) else { return self.fail(format!("no tab {id:?}")) };
                c.rename(&name);
            }
            C::TabMove { id, index } => {
                let Some(pid) = self.model.space_of(&id).map(|p| p.id.clone()) else { return self.fail(format!("no tab {id:?}")) };
                let p = self.model.space_mut(&pid).unwrap();
                let from = p.tabs.iter().position(|c| c.id == id).unwrap();
                let c = p.tabs.remove(from);
                let to = index.saturating_sub(1).min(p.tabs.len());
                p.tabs.insert(to, c);
            }
            C::TabSettle { id } => {
                let Some(id) = id.or(active_ctx) else { return self.fail("no tab") };
                if !self.model.settle(&id, model::now_ms()) {
                    return self.fail(format!("no tab {id:?}"));
                }
            }
            C::TabUnsettle { id } => {
                let Some(id) = id.or(active_ctx) else { return self.fail("no tab") };
                if self.model.tab(&id).is_none() {
                    return self.fail(format!("no tab {id:?}"));
                }
                self.model.unsettle(&id);
            }
            C::TabSelect { id, index } => {
                // By position among the tabs the lists show (settled ones are put away).
                let id = id.or_else(|| self.model.active_space()?.tabs.iter().filter(|c| c.settled.is_none()).nth(index?.checked_sub(1)?).map(|tab| tab.id.clone()));
                if !id.is_some_and(|id| self.model.select_tab(&id)) {
                    return self.fail("no such tab");
                }
            }
            C::TabStep(step) => {
                // The strip's order: the real tabs it draws; it wraps.
                let Some(space) = self.model.active_space() else { return };
                let shown = space.active_tab().map(|t| t.id.clone());
                let tabs: Vec<String> = space.tabs.iter().filter(|t| t.settled.is_none() || Some(&t.id) == shown.as_ref()).map(|t| t.id.clone()).collect();
                if let Some(i) = tabs.iter().position(|t| Some(t) == shown.as_ref()) {
                    let n = tabs.len();
                    let j = if step == Step::Next { (i + 1) % n } else { (i + n - 1) % n };
                    if j != i {
                        self.model.select_tab(&tabs[j]);
                    }
                }
            }
            // ---- panes
            C::PaneSplit { pane, axis, argv } => {
                let r = self.split(pane, axis, argv, tx);
                self.answer(r);
            }
            C::PaneFloat { pane } => {
                if let Err(e) = self.float_pane_command(pane, tx) {
                    return self.fail(e);
                }
            }
            C::FloatMinimise => {
                if let Err(e) = self.float_minimise_command(tx) {
                    return self.fail(e);
                }
            }
            C::FloatDock => {
                if let Err(e) = self.float_dock_command(tx) {
                    return self.fail(e);
                }
            }
            C::PaneClose { pane } => {
                let Some(pane) = pane.or_else(|| self.float_keys().map(str::to_owned)).or_else(|| self.model.focused_pane()) else { return self.fail("no pane to close") };
                let Some(c) = self.model.tab_of(&pane) else { return self.fail(format!("no pane {pane:?}")) };
                if c.root.find(&pane).is_some_and(|n| !n.closable()) {
                    return;
                }
                // A pane that is starting has nothing to lose: it closes without asking (its start is cancelled, `starts`), the tab and the space with it when it was all they had.
                if rundr_shell::starts::is_starting(&self.model, &pane) {
                    self.model.remove_pane(&pane);
                    return self.sync(tx);
                }
                if c.root.panes().len() == 1 {
                    let id = Some(c.id.clone());
                    return self.dispatch(C::TabClose { id, confirmed: false }, person, tx);
                }
                self.close_pane(&pane, tx);
            }
            C::PaneZoom { pane } => {
                let pane = pane.or_else(|| self.model.focused_pane());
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
            C::PaneFocus { pane, terminal } => {
                let pane = pane.or_else(|| self.model.pane_of(&terminal?));
                let Some(p) = pane.filter(|p| self.model.tab_of(p).is_some()) else { return self.fail("no such pane") };
                if self.float_focus(&p, tx) {
                    return;
                }
                self.model.focus_pane(&p);
                self.panes.swapped.remove(&p);
            }
            C::PaneGo(to) => {
                if let Some(to) = self.model.focused_pane().and_then(|from| self.neighbor(&from, to)) {
                    self.model.focus_pane(&to);
                }
            }
            C::PaneSwap(to) => {
                if let Some(from) = self.model.focused_pane()
                    && let Some(to) = self.neighbor(&from, to)
                    && let Some(ctx) = self.model.tab_of(&from).map(|c| c.id.clone())
                    && let Some(c) = self.model.tab_mut(&ctx)
                {
                    c.root.swap(&from, &to);
                }
            }
            // ---- arranging (what dragging tabs and panes does, from the keyboard) and the history
            C::Arrange(arrange) => self.arrange(arrange),
            C::Nav { forward } => {
                let r = self.nav_go(forward, tx);
                self.answer(r);
            }
            // ---- terminals
            C::TerminalOpen { argv, folder, place, name } => {
                let r = match place {
                    Place::Beside(axis) => self.split(None, axis, argv, tx),
                    Place::Tab => {
                        let name = name
                            .or_else(|| argv.as_ref().and_then(|v| v.first()).map(|p| p.rsplit('/').next().unwrap_or(p).to_owned()))
                            .unwrap_or_else(|| "shell".into());
                        self.new_tab(NewTab { name: Some(name), folder, argv, ..Default::default() }, tx)
                    }
                };
                self.answer(r);
            }
            C::TerminalKeep { terminal, place } => {
                let r = self.keep_terminal(&terminal, place);
                self.answer(r);
            }
            C::ClosedReopen => self.closed_undo(None, tx),
            C::TerminalPark { terminal } => {
                let r = self.park_terminal(&terminal);
                self.answer(r);
            }
            C::TerminalRightClick { to_program, terminal } => {
                let to = if to_program { "program" } else { "" };
                let t = terminal.or_else(|| self.focused_address());
                let Some(t) = t.filter(|t| self.known.live.contains_key(t)) else { return self.fail("no such running terminal") };
                if let Some(core) = self.link.core.clone() {
                    self.host.spawn("rundr-label", move |_| {
                        if let Err(e) = core.call("terminal.label", json!({ "terminal": t, "labels": { "herdr.right-click": to } })) {
                            tracing::warn!("right-click label: {e:#}");
                        }
                    });
                }
            }
            C::TerminalKill { terminal } => {
                if !self.known.live.contains_key(&terminal) {
                    return self.fail(format!("no running terminal {terminal:?}"));
                }
                self.kill(&[terminal]);
            }
            C::TerminalPeek { terminal } => {
                if !self.known.live.contains_key(&terminal) {
                    return self.fail(format!("no running terminal {terminal:?}"));
                }
                self.open_overlay(Overlay::Peek { address: terminal });
            }
            C::TerminalShow { terminal, pane } => {
                let pane = pane.or_else(|| self.model.focused_pane());
                let target = terminal.filter(|t| self.known.live.contains_key(t));
                if let Some(p) = pane {
                    match target {
                        // One with a pane of its own is shown there.
                        Some(t) if let Some(own) = self.model.pane_of(&t) => {
                            self.panes.swapped.remove(&p);
                            self.model.focus_pane(&own);
                        }
                        Some(t) => {
                            self.panes.swapped.insert(p.clone(), t);
                            self.model.focus_pane(&p);
                        }
                        None => {
                            self.panes.swapped.remove(&p);
                        }
                    }
                }
            }
            C::TerminalCopy => {
                self.copy_selection(tx);
                return;
            }
            C::TerminalPaste => {
                self.paste(tx);
                return;
            }
            C::TerminalPasteImage => {
                self.paste_image(None, tx);
                return;
            }
            C::TerminalFind => {
                rundr_feature_terminal_safety::term_find_open(self, tx);
                return;
            }
            C::TerminalPrompt(step) => {
                rundr_feature_terminal_safety::term_prompt_jump(self, if step == Step::Next { 1 } else { -1 });
                return;
            }
            // ---- agents
            C::AgentFocus { terminal } => {
                if !self.known.live.contains_key(&terminal) {
                    return self.fail(format!("no running terminal {terminal:?}"));
                }
                self.focus_agent(&terminal);
            }
            C::AgentStep(step) => {
                let order = self.agent_order();
                if order.is_empty() {
                    return;
                }
                let current = self.shown_agent().map(|a| self.root_agent(&a));
                let n = order.len();
                let next = match current.and_then(|c| order.iter().position(|a| *a == c)) {
                    Some(i) if step == Step::Next => (i + 1) % n,
                    Some(i) => (i + n - 1) % n,
                    None if step == Step::Next => 0,
                    None => n - 1,
                };
                let addr = order[next].clone();
                self.focus_agent(&addr);
            }
            C::ChangeOpen { space } => {
                if let Err(e) = self.open_change(space, tx) {
                    return self.fail(e);
                }
                return;
            }
            C::ChangeClose => {
                self.close_change(tx);
                return;
            }
            C::ChangeMode { mode } => {
                let Some(mode) = Mode::parse(&mode) else { return self.fail("change.mode is \"overview\", \"walkthrough\" or \"review\"") };
                if self.change_front().is_none() {
                    return self.fail("no Change view is shown");
                }
                self.change_mode(mode, tx);
                return;
            }
            // ---- merge requests
            C::RequestOpen { space } => {
                let Some(id) = space.or_else(|| self.model.active.clone()) else { return self.fail("no space to open a request for") };
                if let Err(e) = self.open_request(&id) {
                    return self.fail(e);
                }
                return;
            }
            C::RequestsRefresh => {
                if let Err(e) = self.refresh_requests() {
                    return self.fail(e);
                }
                return;
            }
            // ---- the side region
            C::SideToggle { panel } => {
                if let Err(e) = self.side_toggle(panel.as_deref(), tx) {
                    return self.fail(e);
                }
                return;
            }
            C::SideFocus => {
                if let Err(e) = self.side_focus_command(tx) {
                    return self.fail(e);
                }
                return;
            }
            C::SideMaximize => {
                if let Err(e) = self.side_maximize_command(tx) {
                    return self.fail(e);
                }
                return;
            }
            C::SideClose => {
                if let Err(e) = self.side_close_command(tx) {
                    return self.fail(e);
                }
                return;
            }
            // ---- the app
            C::SidebarToggle => {
                self.toggle_sidebar();
                self.narrow_effects(tx);
            }
            C::FocusRegion(step) => self.focus_region(step == Step::Next, tx),
            C::Help => self.open_overlay(Overlay::Help),
            #[cfg(feature = "dev")]
            C::FrameTimes => {
                if let Err(why) = rundr_perf::frames::toggle() {
                    return self.fail(why);
                }
            }
            C::Machines => self.open_overlay(Overlay::Machines),
            C::MachineAdd => self.open_machine_add(),
            C::Palette => {
                self.over.palette = Default::default();
                self.page.shortcuts.rebind = rundr_settings::recorder::State::Idle;
                self.open_overlay(Overlay::Palette);
                return;
            }
            C::Settings { section } => {
                // The key and the sidebar's row open the page, and press again to go back; a section asked for opens at it.
                if self.page.open && section.is_none() {
                    rundr_feature_settings::close_settings(self);
                } else {
                    rundr_feature_settings::open_settings(self, section.as_deref());
                }
                return;
            }
            C::AutomationsOpen { space, activity } => {
                // The key and the sidebar's row open the page, and press again to go back; a space asked for opens on its own layer.
                if self.autos.is_open() && space.is_none() && !activity {
                    rundr_feature_automations_ui::close_autos(self);
                } else {
                    let workspace = space.as_deref().and_then(|sp| rundr_feature_automations_ui::autos_key_of_space(self, sp));
                    if activity { rundr_feature_automations_ui::trace::autos_activity(self, workspace) } else { rundr_feature_automations_ui::open_autos(self, workspace) }
                }
                return;
            }
            C::AutomationsAll { run } => {
                rundr_feature_automations_ui::autos_run_all(self, run);
                return;
            }
            C::AutomationsStartEngine => {
                self.engine_ask();
                return;
            }
            C::AutomationsWhy => {
                self.why_focused(tx);
                return;
            }
            C::AutomationAskDone => {
                self.finish_overlay(crate::overlay::machine::Kind::Palette);
                return;
            }
            C::AutomationAnswer => {
                self.ask_answer();
                return;
            }
            C::AutomationRun { id } => {
                // The workspace of the space in front, and no event: what the Run now dialog of the page last loaded is for the page's run.
                let workspace = self.model.active_space().and_then(|sp| self.automations.as_ref()?.workspace_key(&sp.id));
                rundr_feature_automations_ui::autos_run_by_hand(self, &id, workspace);
                return;
            }
            C::AutomationsHeld { act, held: Held { workspace, terminal, held: shown } } => {
                let name = act.command();
                let focused = self.focused_address();
                let held = match rundr_feature_automations_ui::autos_held_target(self, name, workspace.as_deref(), terminal.as_deref(), focused.as_deref()) {
                    Ok(held) => held,
                    Err(why) => return self.fail(why),
                };
                let Some((workspace, terminal)) = held else { return self.toast("Nothing is held for this terminal", "An automation that holds for you keeps its message for the agent; none has one for the terminal that has the keyboard", false, None) };
                // What the person was shown (the strip or the row names it as `held`), else what the window holds now: a message that came after is refused, in words, to the caller.
                let Ok(asked) = rundr_feature_automations_ui::autos_held_asked(self, name, &workspace, &terminal, shown.as_deref()).map_err(|why| self.fail(why)) else { return };
                let asked = asked.as_deref();
                match act {
                    HeldAct::Send => rundr_feature_automations_ui::autos_held_send(self, &workspace, &terminal, asked),
                    HeldAct::Edit => rundr_feature_automations_ui::autos_held_edit(self, &workspace, &terminal, asked, tx),
                    HeldAct::Discard { confirmed: true } => {
                        rundr_feature_automations_ui::autos_held_discard_confirmed(self, &workspace, &terminal, asked);
                        // The message's strip goes with it. Asked from the strip with a key (the keyboard was on one of its buttons), the question hands the keyboard back to a button that is gone; asked with a press, the keyboard may be nowhere. Either way the strip's own terminal has it (never nothing, never Close pane).
                        let strip = self.model.pane_of(&terminal).is_some_and(|pane| self.over.overlays.owed_opener().is_some_and(|k| k.starts_with("held-") && k.ends_with(&format!("-{pane}"))));
                        if strip || self.focused_address().as_deref() == Some(terminal.as_str()) { self.model.focus_pane_of(&terminal); self.follow_focus(tx); self.focus_element_ringed(tx, false) } else { self.keyboard_back(tx) }
                    }
                    HeldAct::Discard { .. } => return self.confirm("Discard the held message?", "It is dropped and never sent; the history says it was discarded.", "Discard", "automations.held_discard", json!({ "workspace": workspace, "terminal": terminal, "held": asked, "confirmed": true })),
                }
                // The engine answers off the UI thread, and may still refuse (what it holds is newer than the window's copy): the caller is told it was asked, not that it was done. A refusal is the strip's words.
                self.answer(Ok(json!({ "pending": true })));
                return;
            }
            C::Reset { confirmed: false } => self.confirm("Reset keys and view?", "keys.json and the saved view are set aside, kept next to the files with the time in their names, and the keys and the view go back to the defaults.", "Reset", "app.reset", json!({ "confirmed": true })),
            C::Reset { confirmed: true } => self.reset(),
            C::Theme { name } => {
                let Some(theme) = rundr_settings::Theme::parse(&name) else { return self.fail(format!("no theme {name:?}: dark, light or system")) };
                self.settings.theme = theme;
                self.write_settings();
            }
            C::ColorTheme { name } => match name {
                None => {
                    self.open_theme_picker(tx);
                    return;
                }
                Some(id) => {
                    if rundr_ui::theme::known(&id) != id {
                        return self.fail(format!("no colour theme {id:?}: see Theme\u{2026} in the palette for the list"));
                    }
                    self.choose_color_theme(&id);
                }
            },
            C::TextRendering { name } => {
                let (facts, now) = (rundr_settings::rendering::Facts::here(), self.settings.text_renderer);
                let next = name.map_or(Some(now.cycle(facts)), |n| Some(rundr_settings::rendering::TextRenderer::parse(&n)).filter(|r| r.name() == n));
                let Some(next) = next else { return self.fail("no such text rendering: see Settings \u{203a} Appearance \u{203a} Text rendering for the list".to_owned()) };
                self.settings.text_renderer = next;
                self.write_settings();
            }
            C::Zoom(steps) => {
                self.settings.zoom = rundr_settings::next_zoom(self.settings.zoom, steps);
                self.write_settings();
            }
            C::Quit { noticed } => {
                // The first time the window is quit with automations running on without it, the person is told so: the quit waits for the dialog's own "Quit".
                if !self.keep_quit(noticed) {
                    return;
                }
                // The window quits at once: `on_quit` saves what is the window's and leaves the rest to the goodbye (`rundr_shell::goodbye`).
                self.change_flush(true);
                tx.quit();
                return;
            }
            C::WindowClose => {
                tx.close_window();
                return;
            }
            C::WindowMinimize => {
                tx.minimize();
                return;
            }
            C::WindowMaximize => {
                tx.toggle_maximized();
                return;
            }
        }
        self.sync(tx);
    }
}
