//! The window's side of a tab's hover preview: the machine is `rundr_ui::tab_preview` (pure); this feeds it the pointer, the keys and the clock, runs what it asks for, and
//! gathers what the card shows (the space, the tab's title and a line per pane with the agent's state) for `rundr_ui::preview`.

use crate::state::Rundr;
use rune::{El, Tx};
use rune_kit::Kit;
use rundr_ui::preview::{self, Line, Preview};
use rundr_ui::rows::Mark;
use rundr_ui::tab_preview::{Effect, Event};

impl Rundr {
    /// Gives the preview machine `event` and does what comes of it: a card coming or going is drawn at once, a count is woken for.
    pub fn preview_step(&mut self, event: Event, tx: &mut Tx) {
        for effect in self.preview.step(event) {
            match effect {
                Effect::Draw => tx.instant(),
                Effect::WakeAt(at) => tx.wake_at(at),
            }
        }
    }

    /// A key, a press, a menu or a window that lost the pointer: the card goes and does not come back for the tab the pointer is on. A key nothing takes
    /// is no frame, so a card that goes asks for the poll that draws it.
    pub fn preview_dismiss(&mut self, tx: &mut Tx) {
        let up = self.preview.state.shown().is_some();
        self.preview_step(Event::Dismiss, tx);
        if up {
            tx.request_poll();
        }
    }

    /// The pointer came onto or left a tab of the strip. The Changes and Files tabs are no tab of the space: they have their tooltips.
    pub fn preview_hover(&mut self, id: &str, inside: bool, tx: &mut Tx) {
        if self.model.space_of(id).is_none() {
            return;
        }
        let (tab, now) = (id.to_owned(), tx.clock());
        self.preview_step(if inside { Event::Enter { tab, now } } else { Event::Leave { tab, now } }, tx);
    }

    /// The count's end, and the change a key made: true when a card came or went since the last poll.
    pub fn poll_preview(&mut self, tx: &mut Tx) -> bool {
        if !self.preview.state.is_quiet() {
            self.preview_step(Event::Tick { now: tx.clock() }, tx);
        }
        self.preview.take_owed()
    }
}

/// The card, while the machine shows one and nothing else has the pointer: not while a tab, a pane or a row is being dragged.
pub fn card(s: &Rundr, k: &Kit) -> Option<El> {
    let id = s.preview.state.shown().filter(|_| matches!(s.drag.state, crate::drag::machine::State::Idle))?;
    let space = s.model.space_of(id)?;
    let info = super::data::tab_infos(&s.model, space, &s.live).into_iter().find(|t| t.id == id)?;
    let tab = space.tabs.iter().find(|t| t.id == id)?;
    let st = rundr_ui::theme::status(k.dark);
    let c = rundr_ui::tokens::colors(k.dark);
    let kids = s.kids();
    let now = rundr_core::model::now_ms();
    let lines = tab
        .root
        .panes()
        .into_iter()
        .filter_map(|n| {
            let address = n.terminal()?;
            let rec = s.live.get(address);
            let agent = rec.is_some_and(|r| r["program"]["agent"] == true);
            let word = s.model.rollup(&[address.to_owned()]).unwrap_or("idle");
            let mark = match word {
                "working" => Mark::Busy,
                "blocked" => Mark::Dot(st.blocked),
                "done" => Mark::Dot(st.done),
                _ if agent => Mark::Ring(c.icon_faint),
                _ => Mark::None,
            };
            let since = s.tracker.since(address);
            let age = (since > 0 && word != "idle").then(|| rundr_core::model::duration(now.saturating_sub(since)));
            let said = match word {
                "blocked" => "needs you",
                "idle" | "" => "",
                other => other,
            };
            let title = super::main_area::pane_face(s, &n.id).0;
            // What the agent is doing, unless that is what its pane is called already.
            let activity = if agent { s.activity(&kids, address).line.map(|l| l.text).filter(|t| *t != title) } else { None };
            let says = [Some(said.to_owned()).filter(|w| !w.is_empty()), age, activity].into_iter().flatten().collect::<Vec<_>>().join(" \u{b7} ");
            Some(Line { mark, title, says })
        })
        .collect();
    Some(preview::card(k, Preview { anchor: format!("t-{id}"), project: s.model.space_name(space, &s.home()), title: info.name, lines }))
}
