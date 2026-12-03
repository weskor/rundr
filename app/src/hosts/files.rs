//! The Files pane, in the window: the feature's host (`rundr_feature_files::FilesHost`) on the state. The pane, its tree, tabs, views, reads and menus are the feature's
//! (`crates/features/files`); what the window owns is here: where a space's folder is, what is in front, the overlay stack, the drawn menus, the open-in rows, the agent prompt's
//! shared field and the worker threads.

use crate::state::{Overlay, Rundr};
use rundr_feature_terminal_safety::PendingLink;
use opencode_ui::popup::Menu;
use rundr_automations::ask::{Agent, Choice};
use rundr_feature_files::{Files, FilesHost, FilesUi, Location, OpenTarget, Pick};
use rundr_feature_open_in::menu::{Place, add, pick};
use rundr_term::links::{Doubt, Target};
use rundr_ui::post::{Work, WorkIf};
use rune::{El, TextEdit, Tx};
use std::collections::BTreeMap;
use std::sync::Arc;

fn place(target: &OpenTarget) -> Place {
    match target {
        OpenTarget::File { path, line } => Place::file(path, *line, None),
        OpenTarget::Folder { path } => Place::folder(path),
    }
}

impl FilesHost for Rundr {
    fn files(&self) -> &Files {
        &self.files
    }

    fn files_mut(&mut self) -> &mut Files {
        &mut self.files
    }

    fn ui_files(&self) -> &BTreeMap<String, FilesUi> {
        &self.ui.files
    }

    fn ui_files_mut(&mut self) -> &mut BTreeMap<String, FilesUi> {
        &mut self.ui.files
    }

    fn save_ui(&mut self) {
        Rundr::save_ui(self);
    }

    fn follow_focus(&mut self, tx: &mut Tx) {
        Rundr::follow_focus(self, tx);
    }

    fn active_space(&self) -> Option<&str> {
        self.model.active.as_deref()
    }

    fn set_active_space(&mut self, id: &str) {
        self.model.active = Some(id.to_owned());
    }

    fn location(&self, space: &str) -> Option<Location> {
        let sp = self.model.space(space)?;
        let folder = if sp.folder.is_empty() { self.folder_for(space) } else { sp.folder.clone() };
        Some(Location { remote: self.change_is_remote(space), folder })
    }

    fn put_changes_behind(&mut self, space: &str) {
        if let Some(c) = self.ui.change.get_mut(space) {
            c.front = false;
        }
    }

    fn floating_over_panes(&self) -> bool {
        self.page_front() || !self.overlays.is_empty() || self.change_menu_open()
    }

    fn window_active(&self) -> bool {
        self.window_active
    }

    fn is_narrow(&self) -> bool {
        crate::narrow::is(self)
    }

    fn headless(&self) -> bool {
        crate::scenes::requested()
    }

    fn confirm(&mut self, title: &str, detail: String, action: &str, command: &str, args: serde_json::Value) {
        self.open_overlay(Overlay::Confirm { title: title.into(), detail, action: action.into(), command: command.into(), args });
    }

    fn run_command(&mut self, command: &str, args: serde_json::Value, tx: &mut Tx) {
        self.run(command, args, tx);
    }

    fn ask_edit(&self) -> &TextEdit {
        &self.changes.review.ask_edit
    }

    fn ask_edit_mut(&mut self) -> &mut TextEdit {
        &mut self.changes.review.ask_edit
    }

    fn ask_agents(&self, space: &str) -> Vec<Agent> {
        Rundr::ask_agents(self, space)
    }

    fn ask_always(&mut self, space: &str, agent: &Agent) {
        Rundr::set_main_agent(self, space, agent);
    }

    fn ask_deliver(&mut self, space: &str, agent: &Agent, text: String, question: bool, tx: &mut Tx) {
        Rundr::ask_deliver(self, space, agent, text, question, tx);
    }

    fn ask_unreachable(&mut self, choice: &Choice, text: String, tx: &mut Tx) {
        Rundr::ask_unreachable(self, choice, text, tx);
    }

    fn program_icon(&self, name: &str, tint: bool, size: f32, color: rune::Color) -> El {
        crate::views::program_icon(self, rundr_ui::theme::kit(true), name, tint, size, color)
    }

    fn confirm_link(&mut self, url: &str, from: &str, odd_scheme: bool) {
        self.safety.link = Some(PendingLink { target: Target::Url(url.to_owned()), shown: None, doubt: Doubt { text_differs: false, odd_scheme }, file: Some(from.to_owned()) });
        self.open_overlay(Overlay::LinkConfirm);
    }

    fn context_menu(&mut self, menu: Menu, at: [f32; 2], tx: &mut Tx, pick: Pick) {
        Rundr::context_menu(self, menu, at, tx, move |s: &mut Rundr, id, tx| pick(s, id, tx));
    }

    fn show_menu(&mut self, menu: Menu, anchor: &str, tx: &mut Tx, pick: Pick) {
        Rundr::show_menu(self, menu, anchor, tx, move |s: &mut Rundr, id, tx| pick(s, id, tx));
    }

    fn menu_open_at(&self, anchor: &str) -> bool {
        self.oc.popup.open_at(anchor)
    }

    fn open_in_rows(&mut self, menu: Menu, target: &OpenTarget) -> Menu {
        add(self, menu, &place(target))
    }

    fn open_in_pick(&mut self, id: &str, target: &OpenTarget, tx: &mut Tx) -> bool {
        pick(self, id, &place(target), tx)
    }

    fn open_in_editor(&mut self, target: &OpenTarget) {
        let place = place(target);
        if let Some(why) = &place.off {
            self.toast("Open in editor", why.clone(), false, None);
            return;
        }
        let (_, choice, _) = rundr_feature_open_in::menu::state(self);
        self.open_in_run(choice, &place.target);
    }

    fn spawn(&self, name: &str, work: Work<dyn FilesHost>) {
        self.host.spawn(name, move |host| {
            work(Arc::new(move |then| {
                host.post(move |s: &mut Rundr, tx: &mut Tx| then(s, tx));
            }));
        });
    }

    fn spawn_check(&self, name: &str, work: WorkIf<dyn FilesHost>) {
        self.host.spawn(name, move |host| {
            work(Arc::new(move |then| {
                host.handle.update_if(move |s: &mut Rundr, tx: &mut Tx| {
                    tx.animated();
                    then(s, tx)
                });
            }));
        });
    }
}
