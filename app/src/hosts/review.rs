//! The window's side of Review (`rundr-feature-review`): the Change view of a space and the window-level state beside it, the load counter and the sidebar's chips, the folders of spaces, the request watcher's facts, the
//! agents a question reaches, the overlay stack's dialogs, the menus, the thread the git and forge CLIs are started on, and what Review asks of the other features (a step of the player, the Overview's cursor, Open in).
//! Thin verbs on the state that keep the call sites of the command table, the poll and the scenes as they were.

use crate::change::ChangeView;
use rundr_feature_walkthrough::traits::*;
use crate::overlay::machine::{How, Kind};
use crate::state::{Overlay, Rundr};
use opencode_code_view::diff::DiffDocState;
use opencode_code_view::file::CodeDocState;
use opencode_ui::popup::Menu;
use rundr_automations::ask::{Agent, Choice, Told};
use rundr_change::tellnotes::Preview;
use rundr_change::{ChangeUi, Mode};
use rundr_feature_review::scenes::Scene;
use rundr_feature_review::{OpenSpot, ReviewHost, State};
use rundr_ui::post::Work;
use rune::{El, Tx};
use std::collections::HashMap;
use std::sync::Arc;

impl ReviewHost for Rundr {
    type Views = crate::change::views::Views;

    fn review(&self) -> &State {
        &self.changes.review
    }

    fn review_mut(&mut self) -> &mut State {
        &mut self.changes.review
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

    fn views_map(&mut self) -> &mut HashMap<String, ChangeView> {
        &mut self.changes.views
    }

    fn change_fresh_view(&self, load_id: u64) -> ChangeView {
        Rundr::change_fresh_view(self, load_id)
    }

    fn loads_mut(&mut self) -> &mut u64 {
        &mut self.changes.loads
    }

    fn chips_mut(&mut self) -> &mut HashMap<String, rundr_change::Chip> {
        &mut self.changes.chips
    }

    fn change_front(&self) -> Option<&str> {
        Rundr::change_front(self)
    }

    fn change_is_remote(&self, space: &str) -> bool {
        Rundr::change_is_remote(self, space)
    }

    fn folder_for(&self, space: &str) -> String {
        Rundr::folder_for(self, space)
    }

    fn request_top(&self, space: &str) -> Option<std::path::PathBuf> {
        Rundr::request_top(self, space)
    }

    fn space_exists(&self, space: &str) -> bool {
        self.model.space(space).is_some()
    }

    fn window_active(&self) -> bool {
        self.window_active
    }

    fn scene_run(&self) -> bool {
        crate::scenes::requested()
    }

    fn window_floats(&self) -> bool {
        !self.overlays.is_empty() || self.change_menu_open() || self.change_notices_showing()
    }

    fn run(&mut self, command: &str, args: serde_json::Value, tx: &mut Tx) {
        Rundr::run(self, command, args, tx);
    }

    fn change_remember(&mut self, tx: &mut Tx) {
        Rundr::change_remember(self, tx);
    }

    fn open_in_menu(&mut self, spot: OpenSpot, at: [f32; 2], tx: &mut Tx) {
        let spot = match spot {
            OpenSpot::File(f) => super::open_in::Spot::File(f),
            OpenSpot::Path(path) => super::open_in::Spot::Path(path),
        };
        super::open_in::changes(self, spot, at, tx);
    }

    fn open_in_menu_at_pointer(&mut self, at: [f32; 2], tx: &mut Tx) {
        super::open_in::at_pointer(at, tx);
    }

    fn open_url(&mut self, url: &str) {
        super::overview::open_url(url);
    }

    fn save_ui(&mut self) {
        Rundr::save_ui(self);
    }

    fn write_settings(&mut self) {
        Rundr::write_settings(self);
    }

    fn change_ui(&self, space: &str) -> Option<&ChangeUi> {
        self.ui.change.get(space)
    }

    fn change_ui_mut(&mut self, space: &str) -> &mut ChangeUi {
        self.ui.change.entry(space.to_owned()).or_default()
    }

    fn tree_width(&self) -> f32 {
        self.ui.tree_width
    }

    fn sidebar_taken(&self) -> f32 {
        Rundr::sidebar_taken(self)
    }

    fn change_mode(&mut self, mode: Mode, tx: &mut Tx) {
        Rundr::change_mode(self, mode, tx);
    }

    fn close_change(&mut self, tx: &mut Tx) {
        Rundr::close_change(self, tx);
    }

    fn change_key(&mut self, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
        Rundr::change_key(self, ev, tx)
    }

    fn change_sequence(&mut self, space: &str, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
        Rundr::change_sequence(self, space, ev, tx)
    }

    fn walk_goto(&mut self, n: usize, tx: &mut Tx) {
        PlaybackActs::walk_goto(self, n, tx);
    }

    fn walk_is_read(&self) -> bool {
        ReadActs::walk_is_read(self)
    }

    fn read_cursor_line(&self) -> Option<(usize, u32)> {
        match self.changes.views.get(Rundr::change_front(self)?)?.read_cursor() {
            Some(rundr_feature_walkthrough::read::Stop::Line(i, k)) => Some((i, k)),
            _ => None,
        }
    }

    fn change_jump_step(&mut self, n: usize, tx: &mut Tx) {
        RestActs2::change_jump_step(self, n, tx);
    }

    fn goto_discussion(&mut self, space: &str, tx: &mut Tx) {
        self.overview_goto(space, rundr_feature_overview::Section::Discussion, tx);
    }

    fn overview_has_cursor(&self, space: &str) -> bool {
        self.changes.views.get(space).is_some_and(|v| v.views.overview.cursor.is_some())
    }

    fn clear_overview_cursor(&mut self, space: &str) {
        if let Some(v) = self.changes.views.get_mut(space) {
            v.views.overview.cursor = None;
        }
    }

    fn change_open_link(&mut self, url: &str, host: &str) {
        Rundr::change_open_link(self, url, host);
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

    fn request_details_of(&self, space: &str) -> Option<&rundr_explain::forge::RequestDetails> {
        Rundr::request_details_of(self, space)
    }

    fn request_info(&self, space: &str) -> Option<&rundr_explain::forge::RequestInfo> {
        Rundr::request_info(self, space)
    }

    fn request_fetch(&self, space: &str) -> Option<&rundr_change::request::Fetch> {
        Rundr::request_detail(self, space).map(|d| &d.fetch)
    }

    fn want_request_details(&mut self, space: &str, unread: bool) {
        self.requests.want_details(space, unread);
    }

    fn poll_request_details(&mut self) {
        Rundr::poll_request_details(self);
    }

    fn refresh_requests(&mut self) -> Result<(), String> {
        Rundr::refresh_requests(self)
    }

    fn request_viewer(&self, host: &str) -> Option<String> {
        self.requests.viewer_of(host).map(str::to_owned)
    }

    fn request_origin(&self, space: &str) -> Option<rundr_explain::change::Origin> {
        self.requests.known_of(space).map(|k| k.origin.clone())
    }

    fn ask_agents(&self, space: &str) -> Vec<Agent> {
        Rundr::ask_agents(self, space)
    }

    fn ask_deliver(&mut self, space: &str, agent: &Agent, text: String, question: bool, tx: &mut Tx) {
        Rundr::ask_deliver(self, space, agent, text, question, tx);
    }

    fn ask_deliver_as(&mut self, space: &str, agent: &Agent, text: String, told: Vec<Told>, copied: &str, tx: &mut Tx) {
        Rundr::ask_deliver_as(self, space, agent, text, told, copied, tx);
    }

    fn ask_unreachable(&mut self, choice: &Choice, text: String, tx: &mut Tx) {
        Rundr::ask_unreachable(self, choice, text, tx);
    }

    fn ask_unreachable_as(&mut self, choice: &Choice, text: String, copied: &str, tx: &mut Tx) {
        Rundr::ask_unreachable_as(self, choice, text, copied, tx);
    }

    fn set_main_agent(&mut self, space: &str, agent: &Agent) {
        Rundr::set_main_agent(self, space, agent);
    }

    fn toast_open(&mut self, title: &str, body: &str, address: Option<String>) {
        Rundr::toast_open(self, title, body, address);
    }

    fn agent_icon(&self, nk: &rune_kit::Kit, name: &str, tint: bool, size: f32, color: rune::Color) -> El {
        crate::views::program_icon(self, nk, name, tint, size, color)
    }

    fn open_tell_notes(&mut self, preview: Box<Preview>) {
        self.open_overlay(Overlay::TellNotes(preview));
    }

    fn tell_notes(&self) -> Option<&Preview> {
        self.overlays.iter().rev().find_map(|o| match o {
            Overlay::TellNotes(p) => Some(&**p),
            _ => None,
        })
    }

    fn tell_notes_mut(&mut self) -> Option<&mut Preview> {
        self.overlays.tell_notes_mut()
    }

    fn finish_tell_notes(&mut self) {
        self.finish_overlay(Kind::TellNotes);
    }

    fn cancel_tell_notes(&mut self) {
        self.cancel_overlay(Kind::TellNotes);
    }

    fn open_send_dialog(&mut self) {
        self.open_overlay(Overlay::SendReview);
    }

    fn finish_send_dialog(&mut self) {
        self.close_overlay_as(Kind::SendReview, How::Done);
    }

    fn cancel_send_dialog(&mut self) {
        self.close_overlay_as(Kind::SendReview, How::Cancelled);
    }

    fn code_doc_mut(&mut self, space: &str) -> &mut DiffDocState {
        match self.changes.views.get_mut(space) {
            Some(v) => &mut v.views.review.doc,
            None => &mut self.changes.review.code_none,
        }
    }

    fn file_doc_mut(&mut self, space: &str) -> &mut CodeDocState {
        match self.changes.views.get_mut(space) {
            Some(v) => &mut v.views.review.file,
            None => &mut self.changes.review.file_jump.none,
        }
    }

    fn tree_model_mut(&mut self) -> &mut rundr_change::tree::Model {
        let id = Rundr::change_front(self).map(str::to_owned);
        match id.as_deref().and_then(|id| self.changes.views.get_mut(id)) {
            Some(v) => &mut v.browse.tree.model,
            None => &mut self.changes.review.tree_none,
        }
    }

    fn scene(&mut self, scene: Scene) {
        crate::scenes::review(self, scene);
    }
}
