//! The window's side of the Walkthrough (`rundr-feature-walkthrough`): the window-level state beside the Change views, the keyboard's and the overlay stack's rules, the speech, and what Review shows for the
//! Walkthrough (a step's first line, a file's header, an excerpt, the cards under a line). What the Walkthrough shares with the other features (the views, the facts, the effects) is `hosts/change.rs`.
//! Thin verbs on the state that keep the call sites of the command table, the poll and the scenes as they were.

use rundr_feature_review::traits::{AskActs, CommitsActs, CursorActs};
use rundr_feature_review::traits::*;
use crate::overlay::machine::Kind;
use crate::state::{Overlay, Rundr};
use opencode_ui::palette::Pal;
use rundr_change::rows::Row;
use rundr_feature_walkthrough::scenes::Scene;
use rundr_feature_walkthrough::{State, Voice, WalkDialogs, WalkHost, WalkReview, WalkScenes, WalkSpeech};
use rundr_settings::seq::Act;
use rune::{El, Tx};

impl WalkHost for Rundr {
    fn walk(&self) -> &State {
        &self.changes.walk
    }

    fn walk_mut(&mut self) -> &mut State {
        &mut self.changes.walk
    }

    fn view_is_free(&self) -> bool {
        self.window_active && self.overlays.is_empty() && !self.changes.review.picker.is_open() && !self.changes.review.commits_pick.is_open()
    }

    fn set_walk_split(&mut self, share: Option<f32>) {
        self.ui.walk_split = share;
    }

    fn note_edit(&self) -> &rune::TextEdit {
        &self.changes.review.note_edit
    }

    fn note_edit_mut(&mut self) -> &mut rune::TextEdit {
        &mut self.changes.review.note_edit
    }
}

impl WalkSpeech for Rundr {
    fn speech_sync(&mut self, tx: &mut Tx) {
        Rundr::speech_sync(self, tx);
    }

    fn voice(&self) -> Voice {
        Voice { supported: crate::speech::supported(), available: self.speech.available() }
    }
}

impl WalkDialogs for Rundr {
    fn open_replace_confirm(&mut self) {
        self.open_overlay(Overlay::Confirm {
            title: "Regenerate walkthrough?".into(),
            detail: "The current walkthrough is replaced only if the new one passes its checks. If it does not, or the model fails, the current one stays as it is.".into(),
            action: "Regenerate".into(),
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
}

impl WalkReview for Rundr {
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

    fn open_summary(&mut self, tx: &mut Tx) {
        self.change_act(Act::OpenSummary, tx);
    }

    fn ask_the_agent(&mut self, space: &str, text: String, with_words: bool, tx: &mut Tx) {
        AskActs::ask_the_agent(self, space, text, with_words, tx);
    }

    fn line_card(&self, p: &Pal, space: &str, at: Row) -> El {
        match self.changes.views.get(space) {
            Some(v) => rundr_feature_review::cards::card(self, v, p, at),
            None => rune::col(),
        }
    }
}

impl WalkScenes for Rundr {
    fn scene(&mut self, scene: Scene) {
        crate::scenes::walkthrough(self, scene);
    }
}
