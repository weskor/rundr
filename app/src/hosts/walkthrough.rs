//! The window's side of the Walkthrough (`rundr-feature-walkthrough`): the Change view of a space and the window-level state beside it, the keyboard's and the overlay stack's rules, the speech, the menus,
//! the thread the model CLI is started on, and what Review shows for the Walkthrough (a step's first line, a file's header, an excerpt, the cards under a line). Thin verbs on the state that keep the call
//! sites of the command table, the poll and the scenes as they were.

use rundr_feature_review::traits::{AskActs, CommitsActs, CursorActs};
use crate::change::ChangeView;
use rundr_feature_review::traits::*;
use crate::overlay::machine::Kind;
use crate::state::{Overlay, Rundr};
use opencode_code_view::diff::DiffDocState;
use opencode_ui::palette::Pal;
use opencode_ui::popup::Menu;
use rundr_change::Mode;
use rundr_change::rows::Row;
use rundr_feature_walkthrough::scenes::Scene;
use rundr_feature_walkthrough::{State, WalkHost};
use rundr_settings::seq::Act;
use rundr_ui::post::Work;
use rune::{El, Tx};
use std::sync::Arc;

impl WalkHost for Rundr {
    type Views = crate::change::views::Views;

    fn walk(&self) -> &State {
        &self.changes.walk
    }

    fn walk_mut(&mut self) -> &mut State {
        &mut self.changes.walk
    }

    fn view(&self, space: &str) -> Option<&ChangeView> {
        self.changes.views.get(space)
    }

    fn view_mut(&mut self, space: &str) -> Option<&mut ChangeView> {
        self.changes.views.get_mut(space)
    }

    fn views(&self) -> impl Iterator<Item = (&String, &ChangeView)> {
        self.changes.views.iter()
    }

    fn views_mut(&mut self) -> impl Iterator<Item = (&String, &mut ChangeView)> {
        self.changes.views.iter_mut()
    }

    fn change_front(&self) -> Option<&str> {
        Rundr::change_front(self)
    }

    fn change_is_remote(&self, space: &str) -> bool {
        Rundr::change_is_remote(self, space)
    }

    fn scene_run(&self) -> bool {
        crate::scenes::requested()
    }

    fn view_is_free(&self) -> bool {
        self.window_active && self.overlays.is_empty() && !self.changes.review.picker.is_open() && !self.changes.review.commits_pick.is_open()
    }

    fn active_space(&self) -> Option<String> {
        self.model.active.clone()
    }

    fn space_exists(&self, space: &str) -> bool {
        self.model.space(space).is_some()
    }

    fn run(&mut self, command: &str, args: serde_json::Value, tx: &mut Tx) {
        Rundr::run(self, command, args, tx);
    }

    fn change_remember(&mut self, tx: &mut Tx) {
        Rundr::change_remember(self, tx);
    }

    fn walk_split(&self) -> Option<f32> {
        self.ui.walk_split
    }

    fn set_walk_split(&mut self, share: Option<f32>) {
        self.ui.walk_split = share;
    }

    fn save_ui(&mut self) {
        Rundr::save_ui(self);
    }

    fn remember_mode(&mut self, space: &str, mode: Mode) {
        if let Some(ui) = self.ui.change.get_mut(space) {
            ui.mode = mode;
        }
        Rundr::save_ui(self);
    }

    fn write_settings(&mut self) {
        Rundr::write_settings(self);
    }

    fn note_edit(&self) -> &rune::TextEdit {
        &self.changes.review.note_edit
    }

    fn note_edit_mut(&mut self) -> &mut rune::TextEdit {
        &mut self.changes.review.note_edit
    }

    fn speech_sync(&mut self, tx: &mut Tx) {
        Rundr::speech_sync(self, tx);
    }

    fn speech_available(&self) -> bool {
        self.speech.available()
    }

    fn speech_supported(&self) -> bool {
        crate::speech::supported()
    }

    fn show_menu(&mut self, menu: Menu, anchor: &str, tx: &mut Tx, pick: impl FnOnce(&mut Rundr, Option<&str>, &mut Tx) + 'static) {
        Rundr::show_menu(self, menu, anchor, tx, pick);
    }

    fn spawn(&self, name: &str, work: Work<Rundr>) {
        self.host.spawn(name, move |host| {
            work(Arc::new(move |then| {
                host.post(move |s: &mut Rundr, tx: &mut Tx| then(s, tx));
            }));
        });
    }

    fn open_replace_confirm(&mut self) {
        self.open_overlay(Overlay::Confirm {
            title: "Replace walkthrough?".into(),
            detail: "The current walkthrough is replaced only if the new one passes its checks. If it does not, or the model fails, the current one stays as it is.".into(),
            action: "Replace".into(),
            command: "change.generate".into(),
            args: serde_json::json!({ "confirmed": true }),
        });
    }

    fn open_instructions_dialog(&mut self, name: String, repo_key: String) {
        self.open_overlay(Overlay::Instructions { name, repo_key });
    }

    fn finish_instructions_dialog(&mut self) {
        self.finish_overlay(Kind::Instructions);
    }

    fn cancel_instructions_dialog(&mut self) {
        self.cancel_overlay(Kind::Instructions);
    }

    fn excerpt_doc(&self, space: &str, i: usize) -> &DiffDocState {
        self.changes.views.get(space).and_then(|v| v.views.walk.ex.list.get(i)).map_or(&self.changes.walk.doc_none, |ex| &ex.doc)
    }

    fn excerpt_doc_mut(&mut self, space: &str, i: usize) -> &mut DiffDocState {
        match self.changes.views.get_mut(space).and_then(|v| v.views.walk.ex.list.get_mut(i)) {
            Some(ex) => &mut ex.doc,
            None => &mut self.changes.walk.doc_none,
        }
    }

    fn line_card(&self, p: &Pal, space: &str, at: Row) -> El {
        match self.changes.views.get(space) {
            Some(v) => rundr_feature_review::cards::card(self, v, p, at),
            None => rune::col(),
        }
    }

    fn show_step(&mut self, space: &str, n: usize, tx: &mut Tx) -> bool {
        self.changes.views.get_mut(space).is_some_and(|v| ModExt::show_step(v, n, tx))
    }

    fn open_file_in_review(&mut self, space: &str, f: usize, now: f64, tx: &mut Tx) -> bool {
        self.changes.views.get_mut(space).is_some_and(|v| v.open_file_in_review(f, now, tx))
    }

    fn open_rest_in_review(&mut self, space: &str, now: f64, tx: &mut Tx) -> Result<(), String> {
        self.changes.views.get_mut(space).ok_or_else(|| "the change is not loaded".to_owned())?.open_rest_in_review(now, tx)
    }

    fn open_in_review(&mut self, space: &str, now: f64, tx: &mut Tx) -> Result<(), String> {
        self.changes.views.get_mut(space).ok_or_else(|| "the change is not loaded".to_owned())?.open_in_review(now, tx)
    }

    fn open_excerpt_in_review(&mut self, space: &str, n: usize, i: usize, now: f64, tx: &mut Tx) -> Result<(), String> {
        self.changes.views.get_mut(space).ok_or_else(|| "the change is not loaded".to_owned())?.open_excerpt_in_review(n, i, now, tx)
    }

    fn change_step(&mut self, n: usize, tx: &mut Tx) {
        CursorActs::change_step(self, n, tx);
    }

    fn change_commit_step(&mut self, n: usize, tx: &mut Tx) {
        CommitsActs::change_commit_step(self, n, tx);
    }

    fn change_mode(&mut self, mode: Mode, tx: &mut Tx) {
        Rundr::change_mode(self, mode, tx);
    }

    fn open_summary(&mut self, tx: &mut Tx) {
        self.change_act(Act::OpenSummary, tx);
    }

    fn ask_the_agent(&mut self, space: &str, text: String, with_words: bool, tx: &mut Tx) {
        AskActs::ask_the_agent(self, space, text, with_words, tx);
    }

    fn scene(&mut self, scene: Scene) {
        crate::scenes::walkthrough(self, scene);
    }
}
