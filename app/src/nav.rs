//! The history of places in the window: what the app observes, what it does about Back and Forward (`ctrl-alt-left` and `ctrl-alt-right`; `cmd-ctrl-left` and `cmd-ctrl-right` on a Mac).
//! The machine is `rundr_core::nav` (one enum and one `step`, with its table test); this is its driver.

use rundr_core::nav::{Detail, Effect, Event, Place, Where, step};
use rundr_core::regions::{At, Effect as RegionEffect, Event as RegionEvent, Region, step as region_step};
use rundr_feature_review::traits::*;
use crate::state::Rundr;
use rune::Tx;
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
        self.show_page(crate::hosts::Front::Panes);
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

// ---- the regions: where F6 goes (`rundr_core::regions`) ----------------------------------------------------------------------------------------------------

impl Rundr {
    /// The regions on screen: what `focus.next_region` walks. A dialog, the palette or a menu holds the keyboard until it closes, so with one open there are none.
    fn regions_present(&self) -> Vec<Region> {
        if !self.overlays.is_empty() || self.change_menu_open() {
            return Vec::new();
        }
        let page = crate::views::page_open(self);
        let sidebar = !crate::narrow::is(self) || self.narrow.drawer_open();
        [(Region::Sidebar, sidebar), (Region::Titlebar, true), (Region::Headers, !page && self.model.active_tab().is_some() && !self.side_state().is_maximised()), (Region::Side, !page && self.side_state() != rundr_feature_side::machine::State::Closed), (Region::Page, page), (Region::Tips, self.tip_card_in_front())]
            .into_iter()
            .filter_map(|(r, on)| on.then_some(r))
            .collect()
    }

    /// Whether the front toast is the tip card (its buttons are keyed `toast-tip-do` and `toast-tip-off`).
    fn tip_card_in_front(&self) -> bool {
        self.tip_button_in_front("toast-tip-off")
    }

    fn tip_button_in_front(&self, key: &str) -> bool {
        self.oc.toast.current().is_some_and(|e| e.buttons.iter().any(|b| b.key == Some(key)))
    }

    /// The region the keyboard is in, and the stop that has it: none while a terminal has it. It is where rune's focus IS (the region whose wrapper holds it), not what the side machine says: Tab does
    /// not stop at a region's end, so the ring can be on a sidebar row while the machine still has the panel owning the keys.
    fn region_here(&self, tx: &Tx) -> Option<At> {
        let key = tx.focused()?.to_owned();
        if key.starts_with("toast-tip-") {
            return Some((Region::Tips, key));
        }
        [Region::Sidebar, Region::Titlebar, Region::Headers, Region::Side, Region::Page].into_iter().find(|r| tx.focus_within(&rundr_ui::region::key(r.word()))).map(|r| (r, key))
    }

    /// Where F6 lands in the side region: the tree of the panel in front where one is drawn (Files', or Review's when the card has room for it), else the region's first stop.
    fn side_entry(&self) -> String {
        let review_tree = || self.change_front().is_some_and(|id| self.changes.get(id).is_some_and(|v| self.change_tree_width(v, id).is_some()));
        match self.side_state().front() {
            Some(rundr_ui::window::Panel::Files) => rundr_feature_files::tree::KEY.to_owned(),
            Some(rundr_ui::window::Panel::Changes) if review_tree() => rundr_change::tree::KEY.to_owned(),
            _ => rundr_ui::region::key(Region::Side.word()),
        }
    }

    /// The ring is in another region of the window while the side machine still has the panel owning the keys: the panel's views get none of them (Escape there is the region's).
    pub fn side_keys_elsewhere(&self, tx: &Tx) -> bool {
        self.side_keys() && self.region_here(tx).is_some_and(|(r, _)| r != Region::Side)
    }

    /// The keyboard goes where the region machine says. Leaving the side region gives its keyboard back to the terminals first, so the window's owner of the keyboard is never behind rune's focus.
    fn regions_do(&mut self, effects: Vec<RegionEffect>, from: Option<Region>, tx: &mut Tx) {
        for effect in effects {
            if from == Some(Region::Side) && !matches!(effect, RegionEffect::Enter(Region::Side) | RegionEffect::Stop(Region::Side, _)) {
                self.side_leave(tx);
            }
            match effect {
                RegionEffect::Enter(Region::Side) | RegionEffect::Stop(Region::Side, _) => {
                    if from != Some(Region::Side) {
                        self.side_event(rundr_feature_side::machine::Event::FocusPanel, tx);
                    }
                    // The machine's own focus is the card; the keyboard lands on the stop it left, else on what the panel is for: the tree's cursor row where the panel in front draws one, else the region's first stop.
                    let key = if let RegionEffect::Stop(_, key) = effect { key } else { self.side_entry() };
                    tx.focus(key, true);
                }
                RegionEffect::Enter(Region::Tips) => tx.focus(if self.tip_button_in_front("toast-tip-do") { "toast-tip-do" } else { "toast-tip-off" }, true),
                // The stop a region is entered on is never a control that ends something (`rundr_core::regions::entry_key`). A header's buttons are built while the keyboard or pointer is in it.
                RegionEffect::Enter(r) => {
                    let pane = self.model.focused_pane();
                    if let (Region::Headers, Some(p)) = (r, &pane) {
                        rundr_ui::pane_lit::step(&mut self.drag.lit, rundr_ui::pane_lit::Event::Keys { pane: p.clone(), inside: true });
                    }
                    let at = rundr_core::regions::Entry { space: self.model.active_space().map(|s| s.id.as_str()), tab: self.model.active_tab().map(|t| t.id.as_str()), pane: pane.as_deref() };
                    tx.focus(rundr_core::regions::entry_key(r, at).unwrap_or_else(|| rundr_ui::region::key(r.word())), true)
                }
                RegionEffect::Stop(_, key) => tx.focus(key, true),
                RegionEffect::Terminal => {
                    // The side machine may still have the panel owning the keys (Tab walked out of it): the terminals get them back.
                    if self.side_keys() {
                        self.side_leave(tx);
                    }
                    self.focus_element_ringed(tx, false);
                }
            }
        }
    }

    /// `focus.next_region` and `focus.prev_region`.
    pub fn focus_region(&mut self, forward: bool, tx: &mut Tx) {
        let (present, at) = (self.regions_present(), self.region_here(tx));
        let from = at.as_ref().map(|(r, _)| *r);
        let event = if forward { RegionEvent::Next { present, at } } else { RegionEvent::Prev { present, at } };
        let effects = region_step(&mut self.narrow.regions, event);
        self.regions_do(effects, from, tx);
    }

    /// Escape in a region (not the side region, which has its own Escape): the keyboard goes back to the terminal it came from. False where no region has it.
    pub fn leave_region(&mut self, tx: &mut Tx) -> bool {
        let at = self.region_here(tx).filter(|(r, _)| *r != Region::Side);
        let from = at.as_ref().map(|(r, _)| *r);
        if from.is_none() {
            return false;
        }
        let effects = region_step(&mut self.narrow.regions, RegionEvent::Leave { at });
        self.regions_do(effects, from, tx);
        true
    }
}
