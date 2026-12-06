//! The window's side of Review (`rundr-feature-review`): the window-level state and the Change views' map, the load counter and the sidebar's chips, the folders of spaces, the request watcher's
//! reads, the agents a question reaches, the overlay stack's dialogs, and what Review asks of the other two modes (a step of the player, the Overview's discussion). What Review shares with the other
//! features (the views, the facts, the effects) is `hosts/change.rs`. Thin verbs on the state that keep the call sites of the command table, the poll and the scenes as they were.

use crate::change::ChangeView;
use rundr_feature_walkthrough::traits::*;
use crate::overlay::machine::{How, Kind, TellNotes as _};
use crate::state::{Overlay, Rundr};
use rundr_automations::ask::{Agent, Choice, Payload};
use rundr_change::tellnotes::Preview;
use rundr_feature_review::scenes::Scene;
use rundr_feature_review::{OpenSpot, ReviewAgents, ReviewDialogs, ReviewHost, ReviewModes, ReviewRequests, ReviewScenes, State, WalkRead};
use rune::{El, Tx};
use std::collections::HashMap;

impl ReviewHost for Rundr {
    fn review(&self) -> &State {
        &self.changes.review
    }

    fn review_mut(&mut self) -> &mut State {
        &mut self.changes.review
    }

    fn views_map(&mut self) -> &mut HashMap<String, ChangeView> {
        &mut self.changes.views
    }

    fn change_fresh_view(&self, load_id: u64) -> ChangeView {
        Rundr::change_fresh_view(self, load_id)
    }

    fn next_load(&mut self) -> u64 {
        self.changes.loads += 1;
        self.changes.loads
    }

    fn forget_chips(&mut self) {
        for chip in self.changes.chips.values_mut() {
            chip.look = u64::MAX;
        }
    }

    fn folder_for(&self, space: &str) -> String {
        Rundr::folder_for(self, space)
    }

    fn window_floats(&self) -> bool {
        !self.overlays.is_empty() || self.change_menu_open() || self.change_notices_showing()
    }

    fn open_in_menu(&mut self, spot: OpenSpot, at: [f32; 2], tx: &mut Tx) {
        let spot = match spot {
            OpenSpot::File(f) => super::open_in::Spot::File(f),
            OpenSpot::Path(path) => super::open_in::Spot::Path(path),
            OpenSpot::Pointer => return super::open_in::at_pointer(at, tx),
        };
        super::open_in::changes(self, spot, at, tx);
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
}

impl ReviewRequests for Rundr {
    fn read_request_details(&mut self, space: &str, unread: bool) {
        self.requests.want_details(space, unread);
        Rundr::poll_request_details(self);
    }

    fn refresh_requests(&mut self) -> Result<(), String> {
        Rundr::refresh_requests(self)
    }

    fn request_viewer(&self, host: &str) -> Option<String> {
        self.requests.viewer_of(host).map(str::to_owned)
    }
}

impl rundr_feature_review::ReviewSends for Rundr {
    fn send_show_terminal(&mut self, address: &str, tx: &mut Tx) {
        self.run("agent.focus", serde_json::json!({ "terminal": address }), tx);
    }

    fn send_seen(&mut self, space: &str, id: &str) {
        self.record_seen(space, id);
    }

    fn send_queue_open(&mut self, space: &str, terminal: &str, tx: &mut Tx) {
        let key = self.model.space(space).map(|sp| self.auto_workspace(sp).key).unwrap_or_default();
        self.queue_open(&key, terminal, tx);
    }
}

impl ReviewAgents for Rundr {
    fn ask_agents(&self, space: &str) -> Vec<Agent> {
        Rundr::ask_agents(self, space)
    }

    fn ask_deliver(&mut self, space: &str, agent: &Agent, text: String, payload: Payload, tx: &mut Tx) {
        Rundr::ask_deliver(self, space, agent, text, payload, tx);
    }

    fn ask_deliver_as(&mut self, space: &str, agent: &Agent, text: String, payload: Payload, copied: &str, tx: &mut Tx) {
        Rundr::ask_deliver_as(self, space, agent, text, payload, copied, tx);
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
}

impl ReviewDialogs for Rundr {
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
}

impl ReviewModes for Rundr {
    fn walk_goto(&mut self, n: usize, tx: &mut Tx) {
        PlaybackActs::walk_goto(self, n, tx);
    }

    fn walk_read(&self) -> WalkRead {
        let line = match Rundr::change_front(self).and_then(|id| self.changes.views.get(id)).and_then(|v| v.read_cursor()) {
            Some(rundr_feature_walkthrough::read::Stop::Line(i, k)) => Some((i, k)),
            _ => None,
        };
        WalkRead { reading: ReadActs::walk_is_read(self), line }
    }

    fn change_jump_step(&mut self, n: usize, tx: &mut Tx) {
        RestActs2::change_jump_step(self, n, tx);
    }

    fn goto_discussion(&mut self, space: &str, tx: &mut Tx) {
        self.overview_goto(space, rundr_feature_overview::Section::Discussion, tx);
    }

    fn change_open_link(&mut self, url: &str, host: &str) {
        Rundr::change_open_link(self, url, host);
    }
}

impl ReviewScenes for Rundr {
    fn scene(&mut self, scene: Scene) {
        crate::scenes::review(self, scene);
    }
}
