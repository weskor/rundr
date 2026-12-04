//! The history of places in the window: what the app observes, what it does about Back and Forward (`ctrl-alt-left` and `ctrl-alt-right`; `cmd-ctrl-left` and `cmd-ctrl-right` on a Mac).
//! The machine is `rundr_core::nav` (one enum and one `step`, with its table test); this is its driver.

use rundr_core::nav::{Detail, Effect, Event, Place, Where, step};
use rundr_feature_review::traits::*;
use crate::state::Rundr;
use serde_json::{Value, json};

impl Rundr {
    /// Where the window is now: the selected space's front tab, and where in it. None while the Settings page is open (it is no place of the history) or
    /// before there is a space.
    fn nav_here(&self) -> Option<Place> {
        if self.page_front() {
            return None;
        }
        let space = self.model.active.clone()?;
        // Where the keyboard is: in the panel in front of the region, or in the terminals' tab.
        let (at, detail) = if self.change_front().is_some() && self.side_keys() {
            (Where::Changes, self.nav_change_detail(&space))
        } else if rundr_feature_files::files_front(self).is_some() && self.side_keys() {
            let file = self.files.panes.get(&space).and_then(|p| p.tabs.shown()).map(|t| t.path.clone());
            (Where::Files, file.map_or(Detail::None, Detail::File))
        } else {
            (Where::Tab(self.model.active_tab()?.id.clone()), Detail::None)
        };
        Some(Place { space, at, detail })
    }

    fn nav_change_detail(&self, space: &str) -> Detail {
        use rundr_change::Mode;
        let Some(v) = self.changes.get(space).filter(|v| v.ready_to_read()) else { return Detail::None };
        match v.mode {
            Mode::Overview => Detail::Overview,
            Mode::Walkthrough => Detail::Walkthrough { step: v.lesson.walk.step },
            Mode::Review => v.followed_path().map_or(Detail::None, |file| Detail::Review { ord: v.body.diff.file_index(&file).unwrap_or(0), file }),
        }
    }

    fn nav_alive(&self, place: &Place) -> bool {
        let Some(space) = self.model.space(&place.space) else { return false };
        match &place.at {
            Where::Tab(id) => space.tab(id).is_some(),
            Where::Changes => self.ui.side.get(&place.space).is_some_and(|u| u.state.has(rundr_ui::window::Panel::Changes)),
            Where::Files => self.ui.side.get(&place.space).is_some_and(|u| u.state.has(rundr_ui::window::Panel::Files)),
        }
    }

    fn nav_step(&mut self, event: Event) -> Vec<Effect> {
        let state = std::mem::take(&mut self.nav);
        let alive = |place: &Place| self.nav_alive(place);
        let (state, effects) = step(state, event, &alive);
        self.nav = state;
        effects
    }

    /// Notes where the window is, after a command and at every poll: what moved since the last look is the history's to place.
    pub fn nav_observe(&mut self, now: f64) {
        if let Some(place) = self.nav_here() {
            self.nav_step(Event::Observed { place, now });
        }
    }

    /// `nav.back` and `nav.forward`: show the place before or after this one. Where there is none, nothing happens.
    pub fn nav_go(&mut self, forward: bool, tx: &mut rune::Tx) -> Result<Value, String> {
        // What was seen since the last look is part of the history before it is walked.
        self.nav_observe(tx.clock());
        let effects = self.nav_step(if forward { Event::Forward } else { Event::Back });
        let Some(Effect::Go(place)) = effects.into_iter().next() else { return Ok(json!({ "moved": false })) };
        self.nav_show(&place, tx);
        // The arrival settles the traversal now, not at the next poll.
        self.nav_observe(tx.clock());
        Ok(json!({ "moved": true, "space": place.space }))
    }

    /// Shows `place`: its space and tab, and where in it as far as the view can say (a Changes view that has not loaded keeps the cursor it has).
    fn nav_show(&mut self, place: &Place, tx: &mut rune::Tx) {
        rundr_feature_settings::close_settings(self);
        self.model.active = Some(place.space.clone());
        let shown = match &place.at {
            Where::Tab(id) => self.model.select_tab(id).then(|| self.side_reveal(tx)).is_some(),
            Where::Changes => self.open_change(None, tx).is_ok(),
            Where::Files => rundr_feature_files::open_files(self, None, tx).is_ok(),
        };
        if !shown {
            return;
        }
        match &place.detail {
            Detail::None => {}
            Detail::File(path) => self.run("files.open", json!({ "path": path, "space": place.space }), tx),
            Detail::Overview => self.change_mode(rundr_change::Mode::Overview, tx),
            Detail::Walkthrough { step } => {
                self.change_mode(rundr_change::Mode::Walkthrough, tx);
                self.change_step(*step, tx);
            }
            Detail::Review { ord, .. } => {
                self.change_mode(rundr_change::Mode::Review, tx);
                if let Some(v) = self.changes.get_mut(&place.space).filter(|v| v.ready_to_read()) {
                    v.goto_file(*ord, tx);
                }
            }
        }
        self.narrow_drawer(crate::narrow::Event::Chose, tx);
    }
}
