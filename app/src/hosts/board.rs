//! The Board page, in the window: the feature's host (`rundr_feature_board::BoardHost`) on the state. The page, its groups and its views are the feature's (`crates/features/board`); the engine's
//! client (`automations`, which reads the board's two files with its other files), the spaces and the commands are the window's.

use crate::state::Rundr;
use rundr_automations::boardfiles::BoardFiles;
use rundr_automations::client::Client;
use rundr_automations::model::Ms;
use rundr_feature_board::{BoardHost, BoardScenes, Page, Seat};
use rune::{Color, El, el};

static CLOSED: Page = Page::closed();

impl BoardHost for Rundr {
    fn board(&self) -> &Page {
        self.automations.as_ref().map_or(&CLOSED, |a| &a.board)
    }

    fn board_mut(&mut self) -> Option<&mut Page> {
        self.automations.as_mut().map(|a| &mut a.board)
    }

    fn engine(&self) -> Option<&Client> {
        self.automations.as_ref().map(|a| &a.client)
    }

    fn now_ms(&self) -> Ms {
        self.activity_clock.now() as Ms
    }

    fn terminal_seat(&self, address: &str) -> Option<Seat> {
        let space = self.model.space_of(&self.model.pane_of(address)?)?;
        let record = self.live.get(address);
        let label = rundr_core::titles::terminal_label(&self.model, record, address, rundr_core::titles::ROW).unwrap_or_default();
        // An actor's terminal is a core address of this machine: what a terminal of another machine (qualified) says is never an actor's.
        let program = record.filter(|_| space.machine.is_none()).and_then(|r| r["program"]["name"].as_str()).map(str::to_owned);
        Some(Seat { space: self.model.space_name(space, &self.home()), label, program, remote: space.machine.is_some(), created: record.and_then(|r| r["created_ms"].as_i64()) })
    }

    fn program_mark(&self, profile: &str, size: f32, color: Color) -> Option<El> {
        crate::icons::source(profile)?;
        let frame = el().size(size, size);
        Some(match self.icons.get(profile, true, color, size, self.pixel_scale.get()) {
            Some(image) => frame.pixels(image.pixels()),
            None => frame,
        })
    }

    fn leave_other_pages(&mut self) {
        self.show_page(super::Front::Board);
    }
}

impl BoardScenes for Rundr {
    fn scene_board(&mut self, files: BoardFiles, engine_down: bool) {
        crate::scenes::board::adopt(self, files, engine_down);
    }
}
