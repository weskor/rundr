//! The Change view: what a worktree space has done (`merge-base(target, HEAD)..HEAD`, committed work only), read in
//! the window. It is a tab of the space's tab strip, the last one, drawn by rundr and not part of the layout the core syncs
//! ([`CHANGES_TAB`]); while it is in front it takes the space's pane area and no real tab looks selected, and a real tab pressed
//! puts it behind, still in the strip. The titlebar's Changes button is the way in and the toggle. It is app-local state (`Rundr.changes`, and `Ui.change` in ui.json for whether it is open, in front, its mode and
//! its cursor), never part of the layout the core syncs, so no other client sees it.
//!
//! - [`ChangeView`]: the resolved change, its [`DiffIndex`](rundr_explain::model::DiffIndex) and a kit
//!   [`DiffState`] fed the same patch text, the rows over them ([`rows`]), the cursor, the keys typed so far
//!   ([`keys`]) and the search.
//! - Loading (`for_space` and `diff::load`) runs on a worker thread, only for a space on this computer.
//! - [`view`] draws it; [`fixture`] is the synthetic change of the `change-*` scenes.
//! - The Walkthrough mode is a lesson player over the session's walkthrough: [`walk`] (schedule, clock, arrival and dwell, pure),
//!   [`reveal`] and [`diagram`] (what shows when, the layout and the drawing of the diagram), [`playback`] (keys, the poll, the way
//!   to and from Review) and [`player`] (the view). The one [`walk::Walk`] a view holds is shared with Review's step strip and `w`.
//! - One commit at a time: the view shows All changes or one commit of the range ([`commits`]: the sources, their sessions, the credit that adds up
//!   between them; [`commitpick`]: the picker and the card Walkthrough mode shows in a commit's view).
//!
//! Why the app draws the rows itself: the kit's `DiffView` names a hunk by its `@@` numbers, draws no header at all where
//! no lines are folded above a hunk, folds unchanged lines into a bar that cannot be re-worded, has no cursor and
//! tints no search hits, and its rows are private to it. The kit still holds everything else: the parsed files, which are
//! collapsed, how many lines of each unchanged range are hidden and the expansion of them (`DiffState::expand`).

pub mod commitpick;
pub mod commits;
pub mod discuss;
pub mod ask;
pub mod diagram;
pub mod fence;
pub mod files;
pub mod gate;
pub mod instructions;
pub mod fixture_commits;
pub mod generate;
pub mod layers;
pub mod note;
pub mod pan;
pub mod plan;
pub mod playback;
pub mod read;
pub mod rest;
pub mod refresh;
pub mod stale;
pub mod notices;
pub mod request;
pub mod options;
pub mod buffer;
pub mod cards;
pub mod codeview;
pub mod dialogs;
pub mod diff;
pub mod excerpt;
pub mod filejump;
pub mod find;
pub mod frame;
pub mod grep;
pub mod header;
pub mod host;
pub mod list;
pub mod menu;
pub mod play;
pub mod pop;
pub mod readview;
pub mod review;
pub mod sendview;
pub mod source;
pub mod states;
pub mod stepsview;
pub mod summary;
pub mod tell;
pub mod treeview;
pub mod walkview;
pub use codeview::pal;
pub mod send;
pub mod splitview;
pub mod tree;
pub mod uncommitted;
pub mod kinds;
pub mod seams;
pub mod views;
pub mod since;
pub mod state;
pub mod tellnotes;
pub mod poll;
#[cfg(test)]
mod files_tests;
#[cfg(test)]
mod fixes_tests;
#[cfg(test)]
mod polish_tests;
#[cfg(test)]
mod slice1b_tests;
#[cfg(test)]
mod slice2b_tests;
#[cfg(test)]
mod view_tests;
#[cfg(test)]
mod walk_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tab_tests;
#[cfg(test)]
mod options_tests;
#[cfg(test)]
mod ws_jump_tests;
#[cfg(test)]
mod split_tests;
#[cfg(test)]
pub(crate) mod entry_tests;
#[cfg(test)]
mod rest_tests;
#[cfg(test)]
mod stack_tests;
#[cfg(test)]
mod read_tests;
#[cfg(test)]
mod commits_tests;
#[cfg(test)]
mod ticks_tests;
#[cfg(test)]
mod overview_tests;
#[cfg(test)]
#[cfg(test)]
mod instructions_tests;
#[cfg(test)]
mod uncommitted_tests;
#[cfg(test)]
mod notices_tests;
#[cfg(test)]
mod kinds_tests;
#[cfg(test)]
mod ask_tests;
#[cfg(test)]
mod discuss_tests;
#[cfg(test)]
mod send_tests;
#[cfg(test)]
mod grammar_tests;
#[cfg(test)]
mod gate_tests;
#[cfg(test)]
mod since_tests;
#[cfg(test)]
mod tellnotes_tests;
#[cfg(test)]
mod richview_tests;
#[cfg(test)]
mod scenes_tests;

/// The Change view of a space: the model (`rundr_change::Change`) with what the window keeps beside it (`views::Views`).
pub type ChangeView = rundr_change::Change<views::Views>;

/// The methods of a view that need the window (they scroll it, or touch the code view's state, which only the window has): `rundr_change::Change` is the model's type, so they are traits on it, one per
/// file of this folder that has some. A file that calls one of them imports this module's items.
pub mod ext {
    pub use super::ModExt;
    pub use super::buffer::BufferExt;
    pub use super::codeview::CodeviewExt;
    
    pub use super::excerpt::ExcerptExt;
    
    pub use super::layers::LayersExt;
    pub use super::note::NoteExt;
    pub use super::options::OptionsExt;
    pub use super::playback::PlaybackExt;
    pub use super::read::ReadExt;
    pub use super::rest::RestExt;
    pub use super::since::SinceExt;
    pub use super::tree::TreeExt;
}

use ext::*;
use crate::state::{Host, Rundr};
use rundr_change::{Chip, Entry, Load, Loaded, Mode, Open, Want, place, rows};
use rundr_change::{index_file, load, probe_session};
use rundr_settings::seq::Act;
pub use rundr_change::layers::Panel;
use rows::Row;
use rundr_explain::coverage::{Tally, Tick, is_countable};
use rune::{TextEdit, Tx};
use std::ops::Range;
use std::path::Path;
use std::rc::Rc;
/// What a code character is wide in the code view, and what its gutter (the line number's cell, the bar and the paddings) takes beside the digits: the estimate
/// the scroll margin counts wrapped lines with (see `ChangeView::row_height`).
const CODE_ADV: f32 = 7.8;
const GUTTER: f32 = 56.0;

// ---- the window's side ---------------------------------------------------------------------------

/// The id the Changes tab has in the tab strip: no tab id the core makes has a colon (`tb` and 32 hex digits, a machine's `m/…`, the scenes'
/// `tab1`), so a handler told the id of a tab knows which it was. It is never in the model.
pub const CHANGES_TAB: &str = "rundr:changes";

/// One place in the selected space's tab strip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// A real tab of the space, by id.
    Tab(String),
    /// The Changes tab, which follows the real ones.
    Changes,
    /// The Files tab (`files`), after the Changes one.
    Files,
}

impl Rundr {
    /// The selected space's id, when it has a Change view in front of its panes.
    pub fn change_front(&self) -> Option<&str> {
        let id = self.model.active.as_deref()?;
        self.ui.change.get(id).filter(|c| c.open && c.front).map(|_| id)
    }

    /// Whether the selected space has the view open, in front or behind: its Changes tab is in the strip.
    pub fn change_open(&self) -> bool {
        self.model.active.as_deref().and_then(|id| self.ui.change.get(id)).is_some_and(|c| c.open)
    }

    /// What the selected space's tab strip shows, left to right: the real tabs it draws (the ones put away stay out unless shown), then
    /// the Changes tab while the view is open.
    pub fn strip_places(&self) -> Vec<Place> {
        let Some(space) = self.model.active_space() else { return Vec::new() };
        let shown = space.active_tab().map(|t| t.id.as_str());
        let tabs = space.tabs.iter().filter(|t| t.settled.is_none() || Some(t.id.as_str()) == shown).map(|t| Place::Tab(t.id.clone()));
        tabs.chain(self.change_open().then_some(Place::Changes)).chain(rundr_feature_files::files_open(self).then_some(Place::Files)).collect()
    }

    /// The place the strip shows as selected: the Changes tab while the view is in front, else the space's shown tab.
    pub fn strip_selected(&self) -> Option<Place> {
        if self.change_front().is_some() {
            return Some(Place::Changes);
        }
        if rundr_feature_files::files_front(self).is_some() {
            return Some(Place::Files);
        }
        self.model.active_tab().map(|t| Place::Tab(t.id.clone()))
    }

    /// Shows a place of the strip: a real tab (the view, if it was in front, goes behind it) or the Changes tab (the view comes to the front).
    pub fn show_place(&mut self, place: &Place, tx: &mut Tx) -> bool {
        match place {
            Place::Tab(id) => {
                if !self.model.select_tab(id) {
                    return false;
                }
                self.leave_change(tx);
                rundr_feature_files::leave_files(self, tx);
                true
            }
            Place::Changes => self.open_change(None, tx).is_ok(),
            Place::Files => rundr_feature_files::open_files(self, None, tx).is_ok(),
        }
    }

    /// Whether keys go to the view: it is in front, nothing floats over it, and no input of its own (the search, the composer,
    /// the grep, the file picker) is typing.
    pub fn change_has_keys(&self) -> bool {
        !self.page_front() && self.overlays.is_empty() && !self.changes.picker.is_open() && !self.changes.commits_pick.is_open() && !self.change_menu_open() && !self.change_notices_showing() && self.change_front().is_some_and(|id| self.changes.get(id).is_none_or(ChangeView::keys_free))
    }

    /// Whether the front view's rows in sight are being read: the window is active, nothing floats over the view, it is in
    /// Review with no search field open and nothing over the diff (a composer, a panel, the file buffer), and the person has moved in the diff since
    /// Review was entered (opening, a mode key, a source change, an overlay and a press on a header or a link are not movement: see `gate`).
    pub fn change_reading(&self) -> bool {
        self.window_active
            && !self.page_front()
            && self.overlays.is_empty()
            && !self.changes.picker.is_open()
            && !self.changes.commits_pick.is_open()
            && !self.change_menu_open()
            && !self.change_notices_showing()
            && self.change_front().and_then(|id| self.changes.get(id)).is_some_and(|v| v.reading.moved && v.mode == Mode::Review && !v.nav.search.open && !v.covered())
    }

    /// A space whose Change view cannot load: it is on another machine.
    pub fn change_is_remote(&self, space: &str) -> bool {
        self.machine_of(space).is_some_and(|m| !m.is_empty())
    }

    /// The figure on a space's sidebar chip: its changed lines seen and the lines that count. From its Change view when
    /// that has loaded (so it moves as it is read), else what was read of its session; none where there is nothing to read.
    pub fn change_figure(&self, space: &str) -> Option<Tally> {
        match self.changes.get(space) {
            Some(v) if v.all_ref().ready_to_read() => Some(v.all_ref().total()).filter(|t| t.lines_total > 0),
            _ => self.changes.chips.get(space).and_then(|c| c.figure),
        }
    }

    /// What a space's row has in its chip slot: the figure of its change (see [`Rundr::change_figure`]) or, for a linked worktree that has
    /// commits its target lacks (not the commits ahead of its tracking branch: a pushed branch has none and still has work to review)
    /// and no session yet, the quiet "Review" that opens it. Not for a space with nothing to review, one on another machine, or one
    /// whose view has been made (its session is there then).
    pub fn change_entry(&self, space: &str) -> Option<Entry> {
        if let Some(t) = self.change_figure(space) {
            return Some(Entry::Figure(t));
        }
        if self.change_is_remote(space) || self.changes.contains_key(space) {
            return None;
        }
        let info = self.model.space(space).and_then(|sp| self.model.space_info(sp))?;
        let chip = self.changes.chips.get(space)?;
        (info.linked && chip.session == Some(false)).then_some(Entry::Review)
    }

    /// The spaces on this computer whose chip is to be read: the space, its folder and the look at it the reading is for. Those with no
    /// chip yet, and those whose folder was looked at since their chip was read.
    pub(super) fn chips_to_read(&self) -> Vec<(String, String, u64)> {
        self.model
            .spaces
            .iter()
            .filter(|sp| !self.change_is_remote(&sp.id) && self.model.space_info(sp).is_some())
            .filter_map(|sp| {
                let folder = self.folder_for(&sp.id);
                let look = self.changes.looks.get(&folder).copied().unwrap_or(0);
                let stale = self.changes.chips.get(&sp.id).is_none_or(|c| c.look != look);
                stale.then(|| (sp.id.clone(), folder, look))
            })
            .collect()
    }

    /// Reads the change of each space that [`Rundr::chips_to_read`] names, once, off the UI thread.
    fn probe_chips(&mut self) {
        if crate::scenes::requested() {
            return;
        }
        let wants = self.chips_to_read();
        let root = rundr_settings::home_dir().join("explain");
        let hide_ws = self.settings.change_hide_whitespace;
        for (id, folder, look) in wants {
            // What was read before stays until the new reading lands, so the chip does not blink at each look.
            self.changes.chips.entry(id.clone()).and_modify(|c| c.look = look).or_insert(Chip { look, session: None, figure: None });
            let root = root.clone();
            self.host.spawn("rundr-change-chip", move |host: Host| {
                let probed = probe_session(Path::new(&folder), &root, hide_ws);
                let repo = rundr_explain::change::repo_key_of(Path::new(&folder));
                host.post(move |s: &mut Rundr, _tx: &mut Tx| {
                    if let Some(chip) = s.changes.chips.get_mut(&id).filter(|c| c.look == look) {
                        chip.session = probed.map(|p| p.session);
                        chip.figure = probed.and_then(|p| p.figure);
                        s.instructions_note_repo(&id, repo);
                    }
                });
            });
        }
    }

    /// Opens the Change view of `space` (default: the selected one) and brings it in front.
    pub fn open_change(&mut self, space: Option<String>, tx: &mut Tx) -> Result<(), String> {
        let id = space.or_else(|| self.model.active.clone()).ok_or("no space to show a change for")?;
        if self.model.space(&id).is_none() {
            return Err(format!("no space {id:?}"));
        }
        self.model.active = Some(id.clone());
        let ui = self.ui.change.entry(id.clone()).or_default();
        let was_front = ui.open && ui.front;
        (ui.open, ui.front) = (true, true);
        // One thing is in front: the Files pane goes behind.
        if let Some(f) = self.ui.files.get_mut(&id) {
            f.front = false;
        }
        // Opening it marks nothing until a key is pressed in it.
        if !was_front && let Some(v) = self.changes.get_mut(&id) {
            v.reading.started = false;
            v.reading.moved = false;
            v.unwatch();
        }
        self.ensure_change(&id);
        self.change_state_changed(tx);
        Ok(())
    }

    /// Closes the view: its tab leaves the strip and the real tab that was shown before it (the model's, which the view never changed) is back.
    pub fn close_change(&mut self, tx: &mut Tx) {
        let Some(id) = self.model.active.clone() else { return };
        // A look ends when the view in front is closed: what the tree is now is what "since my last look" is read against.
        if self.ui.change.get(&id).is_some_and(|c| c.front) {
            self.since_looked(&id);
        }
        if let Some(ui) = self.ui.change.get_mut(&id) {
            (ui.open, ui.front) = (false, false);
        }
        self.changes.picker.close();
        self.changes.commits_pick.close();
        self.change_notices_close();
        if let Some(v) = self.changes.get_mut(&id) {
            v.nav.seq.reset();
            v.nav.search.open = false;
            v.reset_layers();
            v.unwatch();
            // The model stops with the view: closing it cancels a run that is going on, and says nothing.
            drop(v.all_mut().lesson.generation.send(rundr_change::generate::machine::Event::Dropped));
        }
        self.change_state_changed(tx);
    }

    /// Shows the space's real tab instead of the view; the view stays open, its tab still in the strip, and pressing that tab brings it back.
    pub fn leave_change(&mut self, tx: &mut Tx) {
        let Some(id) = self.model.active.clone() else { return };
        if self.ui.change.get(&id).is_some_and(|c| c.front) {
            self.since_looked(&id);
            if let Some(ui) = self.ui.change.get_mut(&id) {
                ui.front = false;
            }
            self.changes.picker.close();
            self.changes.commits_pick.close();
            self.change_notices_close();
            if let Some(v) = self.changes.get_mut(&id) {
                v.nav.seq.reset();
                v.nav.search.open = false;
                v.reset_layers();
                v.unwatch();
            }
            self.change_state_changed(tx);
        }
    }

    /// The window changed what it shows: the keyboard goes to the panes or away from them, and ui.json says so.
    fn change_state_changed(&mut self, tx: &mut Tx) {
        self.save_ui();
        self.follow_focus(tx);
    }

    /// A view waiting for the answer to load `load_id`, with the window's settings in it: whitespace hidden or not, wrapped lines, test files hidden or not,
    /// the person's own kind rules and the layout.
    pub(super) fn change_fresh_view(&self, load_id: u64) -> ChangeView {
        let mut view = ChangeView::new(load_id);
        view.body.hide_ws = self.settings.change_hide_whitespace;
        view.body.wrap = self.settings.change_wrap_lines;
        view.kinds.hide_tests = self.settings.change_hide_tests;
        view.discuss.shown = self.settings.change_discussion;
        view.kinds.kind_rules = Rc::new(self.settings.change_kinds.clone());
        view.fit_layout(self.settings.change_layout, 0.0);
        view
    }

    /// Makes sure a view exists for an open space and is loading, when it can: this computer's spaces only.
    pub fn ensure_change(&mut self, id: &str) {
        // One that is loading or ready stays (its range is pinned); one that failed or was empty is read again.
        if self.changes.get(id).is_some_and(|v| matches!(v.subject.load, Load::Loading | Load::Ready)) {
            return;
        }
        if self.change_is_remote(id) || self.model.space(id).is_none() {
            return;
        }
        self.changes.loads += 1;
        let load_id = self.changes.loads;
        let view = self.change_fresh_view(load_id);
        self.changes.insert(id.to_owned(), view);
        let folder = self.folder_for(id);
        let space = id.to_owned();
        let root = rundr_settings::home_dir().join("explain");
        self.host.spawn("rundr-change", move |host: Host| {
            let loaded = load(Path::new(&folder), &root);
            host.post(move |s: &mut Rundr, _tx: &mut Tx| s.change_loaded(&space, load_id, loaded));
        });
    }

    /// The worker's answer: dropped when the view was asked again meanwhile.
    pub fn change_loaded(&mut self, space: &str, load_id: u64, loaded: Result<Loaded, String>) {
        let anchor = self.ui.change.get(space).and_then(|c| c.cursor.clone());
        let mode = self.ui.change.get(space).map(|c| c.mode);
        let Some(v) = self.changes.get_mut(space).filter(|v| v.subject.load_id == load_id) else { return };
        let (mut warning, mut problem) = (None, None);
        let ready = loaded.is_ok();
        match loaded {
            Ok(loaded) => {
                warning = loaded.warning.clone();
                problem = loaded.session.as_ref().and_then(|s| s.walkthrough_problem.clone());
                v.fill(loaded, anchor.as_ref());
            }
            Err(message) => v.fail(message),
        }
        if let Some(mode) = mode {
            v.mode = mode;
        }
        if let Some(message) = warning {
            self.toast("Coverage will not be saved", message, true, None);
        }
        if let Some(message) = problem {
            self.toast("The walkthrough file could not be read", format!("{message}. The change opens without it; remove or fix the file to see it."), true, None);
        }
        // The rule changed: a file read through by dwell alone used to count as viewed. Said once per space, when a session that has one opens.
        if ready && self.changes.get(space).is_some_and(|v| v.unticked_reads() > 0) && self.changes.told_viewed.insert(space.to_owned()) {
            self.toast("Files now count as viewed only when you tick them", "The lines you scrolled over stay seen.", false, None);
        }
        // Every file at the head, for the file jump: read once per change, off the UI thread, so the picker has them when it opens.
        if ready {
            self.change_load_files(space);
            self.change_load_commits(space);
            self.change_probe_uncommitted(space);
            self.since_briefs(space);
            self.instructions_read_for(space);
            self.sync_talks();
        }
    }

    /// A key for the front view: the sequences first, then the keymap. Whether it was used.
    pub fn change_key(&mut self, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
        let used = self.change_key_used(ev, tx);
        // Once the view has used a key, what stays on screen is read.
        if used && let Some(v) = self.change_front().map(str::to_owned).and_then(|id| self.changes.get_mut(&id)) {
            v.reading.started = true;
            v.own_scroll(tx.clock());
        }
        used
    }

    /// The sequencer's share of a key: sequences it completes run, and whether the key was used (held as the start of one, completed
    /// one, or swallowed after `space`). The file tree feeds it too, so `space t` works from inside it.
    pub(super) fn change_sequence(&mut self, id: &str, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
        let read = self.walk_is_read();
        if let Some(token) = rundr_settings::seq::token_of(ev)
            && let Some(v) = self.changes.get_mut(id).filter(|v| {
                let ready = match v.mode {
                    Mode::Review => v.ready_to_read(),
                    Mode::Walkthrough => v.walk_ready(),
                    Mode::Overview => true,
                };
                ready && rundr_settings::grammar::feeds(place::of(v.mode, read), &token, !v.nav.seq.pending().is_empty())
            })
        {
            let fed = v.nav.seq.feed(&token, tx.clock());
            if let Some(due) = v.nav.seq.due() {
                tx.wake_at(due);
            }
            for act in fed.fired {
                self.change_act(act, tx);
            }
            return fed.taken;
        }
        false
    }

    fn change_key_used(&mut self, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
        use rundr_settings::keys::{Action, Focus};
        let Some(id) = self.change_front().map(str::to_owned) else { return false };
        if self.change_sequence(&id, ev, tx) {
            return true;
        }
        // Escape in the rail gives the keys back to the diff before it closes anything.
        if matches!(ev.key, rune::Key::Escape)
            && let Some(v) = self.changes.get_mut(&id).filter(|v| v.lesson.rail.focus)
        {
            v.lesson.rail.focus = false;
            return true;
        }
        // `l` and `h` (or the arrows) open and close a group of the rest while the rail has the keys: elsewhere in Review they are bound to
        // nothing (they are the player's next and previous step).
        if let Some(open) = rundr_settings::seq::rail_expand_key(ev)
            && let Some(v) = self.changes.get_mut(&id).filter(|v| v.lesson.rail.focus && v.mode == Mode::Review)
        {
            v.rail_expand(open, tx);
            return true;
        }
        let Some(binding) = self.keymap.find(ev, tx, Focus::Change).cloned() else { return false };
        match binding.action {
            // The player's keys are the player's: in Review (`w` apart, which is how Review gets back to it) they are not bound, so
            // the arrows and letters they use are left to whoever else wants them.
            Action::Command(name, args) if name == "change.walk" => {
                let to = args.get("to").and_then(|v| v.as_str()).unwrap_or_default().to_owned();
                let Some(mode) = self.changes.get(&id).map(|v| v.mode) else { return false };
                // Each place has the player's keys it has (`rundr_settings::grammar::walk_key`): in the Overview `o` opens the request in the browser, as "Open
                // request in browser" does; in Review only `w` (back to the player) is bound; the rest are the Walkthrough's.
                let place = place::of(mode, self.walk_is_read());
                if rundr_settings::grammar::walk_key(place, &to).is_none() {
                    return false;
                }
                if place == rundr_settings::grammar::Place::Overview {
                    self.run("request.open", serde_json::json!({ "space": id }), tx);
                    return true;
                }
                self.run(&name, args, tx);
                true
            }
            Action::Command(name, args) => {
                self.run(&name, args, tx);
                true
            }
            _ => false,
        }
    }

    /// Runs one motion or action on the front view.
    pub fn change_act(&mut self, act: Act, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        if self.change_ask_act(&id, act, tx) {
            return;
        }
        if act == Act::Notices {
            return self.change_notices_open_act();
        }
        // A key that means nothing in this place does nothing in it (see `rundr_settings::grammar::honours`).
        let Some((place, ready)) = self.changes.get(&id).map(|v| (place::of(v.mode, self.walk_is_read()), v.ready_to_read())) else { return };
        if !rundr_settings::grammar::honours(place, act) {
            return;
        }
        // The toolbar's expand-all and collapse-all pair.
        if matches!(act, Act::ExpandAll | Act::CollapseAll) {
            if ready {
                self.fold_every_range(act == Act::ExpandAll, tx);
            }
            return;
        }
        // The source picker is the header's: `space c` opens it in every mode.
        if act == Act::OpenCommits && place != rundr_settings::grammar::Place::Review {
            if ready {
                self.change_open_commits(&id);
            }
            return;
        }
        match self.changes.get(&id).map(|v| (v.ready_to_read(), v.mode)) {
            Some((true, Mode::Review)) => {}
            // In the player the same keys mean what the player's do (see `playback::WalkAct::of`).
            Some((true, Mode::Walkthrough)) => {
                if self.walk_is_read() {
                    return self.read_key(&id, act, tx);
                }
                if self.walk_rail_key(&id, act, tx) {
                    return;
                }
                if let Some(walk) = playback::WalkAct::of(act) {
                    self.walk_act(&id, walk, tx.clock(), tx);
                }
                return;
            }
            // The page of the request and the commits scrolls, whether or not the change loaded (see `overview`).
            Some((_, Mode::Overview)) => return self.overview_act(&id, act, tx),
            _ => return,
        }
        // The panels, the notes, the file buffer and a selection take their own keys first.
        if self.change_layer_act(&id, act, tx) {
            self.change_remember(tx);
            return;
        }
        // The Changes view's search is the code view's find (`find`).
        if self.search_act(act, tx) {
            return;
        }
        let mut toast: Option<(&str, String)> = None;
        let mut want = None;
        {
            let Some(v) = self.changes.get_mut(&id) else { return };
            v.heard(act, tx.clock());
            match act {
                Act::SearchBegin => {
                    v.search_begin();
                    self.changes.search_edit = TextEdit::new(v.nav.search.query.clone());
                    self.changes.search_edit.anchor = 0;
                    self.changes.search_edit.focused = true;
                }
                Act::SearchNext | Act::SearchPrev => toast = v.search_step(act == Act::SearchNext, tx).map(|m| ("Search", m)),
                Act::FoldFile => v.toggle_file(tx),
                Act::MarkFile => {
                    // `M` ticks the file and folds it, and the cursor goes on to the next file's header, so a pass over the files is `M M M`. A file that is
                    // not counted has nothing to mark: a toast says so.
                    let at = v.row(v.nav.cursor).map(|r| r.file());
                    match v.mark(tx.clock(), tx) {
                        Ok(()) if at.is_some_and(|f| v.tick(f) == Some(Tick::Viewed)) => {
                            let next = rows::next_file(&v.body.rows, v.nav.cursor);
                            v.move_to(next, tx);
                        }
                        Ok(()) => {}
                        Err(message) => toast = Some(("Mark as viewed", message)),
                    }
                }
                Act::Rail => {
                    v.toggle_rail();
                    // The keys of the rail are the window's: the file tree gives its own back.
                    if v.lesson.rail.focus {
                        tx.blur();
                    }
                }
                Act::Down | Act::Up if v.lesson.rail.focus => v.rail_move(act == Act::Down, tx),
                Act::Activate if v.lesson.rail.focus => v.rail_activate(tx),
                Act::NextLook | Act::PrevLook => {
                    if let Err(message) = v.jump_look(act == Act::NextLook, tx) {
                        toast = Some(("Walkthrough", message));
                    }
                }
                Act::Activate if v.discuss_on_thread().is_some() => {
                    if let Some(t) = v.discuss_on_thread() {
                        v.discuss_activate(t);
                    }
                }
                Act::Open | Act::Activate => {
                    let on_file = matches!(v.row(v.nav.cursor), Some(Row::File(f)) if !v.body.diff.collapsed(f as usize));
                    if act == Act::Activate && on_file {
                        v.toggle_file(tx);
                    } else if let Err(w) = v.open_at_cursor(tx) {
                        want = Some(w);
                    }
                }
                Act::OpenUp | Act::OpenDown => {
                    if let Err(w) = v.open_chunk_at_cursor(if act == Act::OpenUp { Open::Up } else { Open::Down }) {
                        want = Some(w);
                    }
                }
                motion => {
                    if let Some(to) = v.motion(motion) {
                        v.move_to(to, tx);
                    }
                }
            }
        }
        if let Some(w) = want {
            self.fetch_texts(&id, w, tx);
        }
        if let Some(v) = self.changes.get_mut(&id) {
            v.watch_offer();
        }
        if let Some((title, message)) = toast {
            self.toast(title, message, false, None);
        }
        self.change_remember(tx);
    }

    /// A press on one of a bar's buttons: the cursor goes to the bar, and a chunk of its lines opens up or down, or all of them.
    pub fn change_open_bar(&mut self, f: usize, gap: usize, how: Open, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let Some(v) = self.changes.get_mut(&id) else { return };
        let Some(i) = v.body.rows.iter().position(|r| *r == (Row::Bar { f: f as u32, gap: gap as u32 })) else { return };
        // The button is under the pointer: the cursor goes to its bar without scrolling to it, since the rows are about to change.
        v.nav.cursor = i;
        v.lesson.rail.focus = false;
        if let Err(w) = v.open(Want { file: f, gap, how }) {
            self.fetch_texts(&id, w, tx);
        }
        self.change_remember(tx);
    }

    /// A press on the bar of a hunk of whitespace-only changes (its button, or the row): the hunk opens, the cursor on its header.
    pub fn change_open_ws(&mut self, f: usize, h: usize, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let Some(v) = self.changes.get_mut(&id) else { return };
        let (fu, hu) = (f as u32, h as u32);
        v.open_quiet(fu, hu);
        v.lesson.rail.focus = false;
        if let Some(i) = v.hunk_row(fu, hu) {
            v.move_to(i, tx);
        }
        self.change_remember(tx);
    }

    /// A press on a file header's box: tick the file (every hunk of it marked, and it folds) or untick it (what was read is taken back, and it unfolds).
    pub fn change_tick(&mut self, f: usize, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let Some(v) = self.changes.get_mut(&id) else { return };
        v.lesson.rail.focus = false;
        let ticked = v.tick_file(f, tx.clock(), tx);
        v.watch_offer();
        if let Err(message) = ticked {
            self.toast("Coverage", message, false, None);
        }
        self.change_remember(tx);
    }

    /// A press on a file header's chevron: fold or unfold that file.
    pub fn change_fold(&mut self, f: usize, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let Some(v) = self.changes.get_mut(&id) else { return };
        if let Some(i) = rows::file_row(&v.body.rows, f) {
            v.move_to(i, tx);
            v.toggle_file(tx);
        }
        self.change_remember(tx);
    }

    /// A press on a step of the rail: the cursor goes to the first line of its excerpt.
    pub fn change_step(&mut self, n: usize, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        if self.changes.get(&id).is_some_and(|v| v.mode == Mode::Walkthrough) {
            return self.walk_goto(n, tx);
        }
        let Some(v) = self.changes.get_mut(&id) else { return };
        let shown = v.show_step(n, tx);
        let step = v.steps().get(n).map(|s| s.title.clone()).unwrap_or_default();
        if !shown {
            self.toast("Step", format!("\u{201c}{step}\u{201d} is not in this diff."), true, None);
        }
        self.change_remember(tx);
    }

    /// Reads the two texts of the file `want` names: at once from a fixture, else off the UI thread.
    fn fetch_texts(&mut self, id: &str, want: Want, tx: &mut Tx) {
        let Some(v) = self.changes.get_mut(id) else { return };
        if v.body.fetching.iter().any(|w| w.file == want.file) {
            return;
        }
        let (Some(blobs), Some(file)) = (v.subject.blobs.clone(), v.body.diff.files().get(want.file)) else { return };
        let (old_path, path) = (file.old_path.clone().or_else(|| file.new_path.clone()).unwrap_or_default(), file.path().to_owned());
        if blobs.instant() {
            let texts = blobs.texts(&old_path, &path);
            self.texts_arrived(id, want, texts, tx);
            return;
        }
        v.body.fetching.push(want);
        let (space, load_id) = (id.to_owned(), v.subject.load_id);
        self.host.spawn("rundr-change-blob", move |host: Host| {
            let texts = blobs.texts(&old_path, &path);
            host.post(move |s: &mut Rundr, tx: &mut Tx| {
                if s.changes.get(&space).is_some_and(|v| v.subject.load_id == load_id) {
                    s.texts_arrived(&space, want, texts, tx);
                }
            });
        });
    }

    fn texts_arrived(&mut self, id: &str, want: Want, texts: Result<(String, String), String>, tx: &mut Tx) {
        let Some(v) = self.changes.get_mut(id) else { return };
        let path = v.body.diff.files().get(want.file).map(|f| f.path().to_owned()).unwrap_or_default();
        match v.texts_arrived(want, texts) {
            Ok(()) => {
                if self.change_front() == Some(id) {
                    self.change_remember(tx);
                }
            }
            Err(message) => {
                v.body.fetching.retain(|w| w.file != want.file);
                self.toast(format!("Could not open {path}"), message, true, None);
            }
        }
    }

    /// `change.mode`: Walkthrough or Review.
    pub fn change_mode(&mut self, mode: Mode, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        self.changes.picker.close();
        self.changes.commits_pick.close();
        self.change_notices_close();
        if let Some(v) = self.changes.get_mut(&id) {
            v.mode = mode;
            v.forget_movement();
            v.lesson.back = None;
            v.nav.seq.reset();
            v.nav.search.open = false;
            v.reset_layers();
            v.unwatch();
            v.lesson.walk.pause(tx.clock());
            v.lesson.walk.unwatch();
            v.views.pan.forget();
        }
        // The Overview is read when it is first shown (and again by its Refresh): a request's description and checks are not asked for before.
        if mode == Mode::Overview {
            self.requests.want_details(&id, false);
            self.poll_request_details();
        }
        // The request's threads are read when Review or the Overview is first shown (see `requests::discussion`).
        if matches!(mode, Mode::Review | Mode::Overview) {
            self.requests.want_talk(&id, false);
            self.poll_request_discussions();
        }
        self.change_remember(tx);
    }

    /// Escape in the search input.
    pub fn change_search_cancel(&mut self, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        self.find_bar_close(&id, tx);
    }

    /// The scroll viewport's rows, as the list reports them.
    pub fn change_visible(&mut self, space: &str, rows: Range<usize>) -> bool {
        match self.changes.get_mut(space) {
            // The sticky file header and the dwell both read it: the view runs again when it moves.
            Some(v) if v.nav.visible != rows => {
                v.nav.visible = rows;
                true
            }
            _ => false,
        }
    }
}

/// The methods of the view the window keeps (they scroll it or touch the state only it has); the model's are `rundr_change::Change`'s.
pub trait ModExt {
    /// How tall row `i` is, estimated: a file's header, a bar and a note are what the code view draws them as, a line of code takes as many lines as its
    /// text wraps to in the text column (see [`rows::wrapped_lines`], the column an estimate of the code view's: its gutter and padding are [`GUTTER`] and a
    /// code character is [`CODE_ADV`] wide). What is not laid out yet is only known this way.
    fn row_height(&self, i: usize) -> f32;

    /// `M`: ticks the file under the cursor (see [`ChangeView::tick_file`]). A file that is not counted says so instead.
    fn mark(&mut self, now: f64, tx: &mut Tx) -> Result<(), String>;
    /// The box of a file's header, or `M`: a file that is not viewed gets every hunk marked and is collapsed to its header (what is viewed is out of the
    /// way). A file that is viewed is unticked: the marks come off, the lines that were seen stay seen, and it is expanded. Not for a file that is
    /// not counted.
    fn tick_file(&mut self, f: usize, now: f64, tx: &mut Tx) -> Result<(), String>;
    /// Moves the cursor to the row of the first line of step `n`'s excerpt (see [`ChangeView::reveal`]: its file unfolded, and, under "hide
    /// whitespace changes", the bar of a hunk of whitespace-only changes opened, so the excerpt is on screen: the person asked to see that code),
    /// the hunk's own row where the line has none. The keyboard goes back to the diff. False when the step's hunk is not in this diff.
    fn show_step(&mut self, n: usize, tx: &mut Tx) -> bool;
    /// `j` and `k` while the rail has the keys.
    fn rail_move(&mut self, down: bool, tx: &mut Tx);
    /// Puts the cursor on row `to` and keeps it in view with the margin.
    fn move_to(&mut self, to: usize, tx: &mut Tx);
    /// Scrolls so the cursor has [`rows::SCROLL_MARGIN`] rows to spare in the direction it moved from `from`.
    fn show(&self, from: usize, tx: &mut Tx);
    /// `z a`, and `Enter` on a file's header: fold the cursor's file, or unfold it. The cursor stays on the file's
    /// header when it folds.
    fn toggle_file(&mut self, tx: &mut Tx);
    /// What `z o` and `Enter` open under the cursor: the bar's lines, the code around a hunk, a folded file. `Err` has
    /// what has to be fetched first.
    fn open_at_cursor(&mut self, tx: &mut Tx) -> Result<bool, Want>;
    /// `n` and `N`: the next or previous match, wrapping round. A message when there is none.
    fn search_step(&mut self, forward: bool, tx: &mut Tx) -> Option<String>;
    fn land(&mut self, m: rows::Match, tx: &mut Tx);
}

impl ModExt for ChangeView {
    /// How tall row `i` is, estimated: a file's header, a bar and a note are what the code view draws them as, a line of code takes as many lines as its
    /// text wraps to in the text column (see [`rows::wrapped_lines`], the column an estimate of the code view's: its gutter and padding are [`GUTTER`] and a
    /// code character is [`CODE_ADV`] wide). What is not laid out yet is only known this way.
    fn row_height(&self, i: usize) -> f32 {
        use opencode_code_view::{GAP_H, HEADER_H, LINE_H, NOTE_H};
        let Some(&row) = self.body.rows.get(i) else { return LINE_H };
        match row {
            Row::File(_) => HEADER_H,
            Row::Bar { .. } | Row::Ws { .. } => GAP_H,
            Row::Note(_) => NOTE_H,
            Row::Saved { .. } | Row::Compose { .. } | Row::Thread { .. } => 3.0 * LINE_H,
            Row::Line { .. } | Row::Ctx { .. } | Row::Code { .. } => {
                let [width, _] = self.nav.scroll_box.get();
                let gutter = GUTTER + self.gutter_digits() as f32 * CODE_ADV;
                // A split row is as tall as the taller of its two halves, each wrapped in its own column.
                if self.drawn_split() && self.split_file(row.file()) {
                    let cols = ((width / 2.0 - gutter) / CODE_ADV).floor().max(1.0) as usize;
                    let text = self.text_of(row);
                    return text.split('\n').map(|half| rows::wrapped_lines(half, cols)).max().unwrap_or(1) as f32 * LINE_H;
                }
                let cols = ((width - gutter) / CODE_ADV).floor().max(1.0) as usize;
                rows::wrapped_lines(&self.text_of(row), cols) as f32 * LINE_H
            }
        }
    }

    /// `M`: ticks the file under the cursor (see [`ChangeView::tick_file`]). A file that is not counted says so instead.
    fn mark(&mut self, now: f64, tx: &mut Tx) -> Result<(), String> {
        let Some(row) = self.row(self.nav.cursor) else { return Ok(()) };
        self.tick_file(row.file(), now, tx)
    }

    /// The box of a file's header, or `M`: a file that is not viewed gets every hunk marked and is collapsed to its header (what is viewed is out of the
    /// way). A file that is viewed is unticked: the marks come off, the lines that were seen stay seen, and it is expanded. Not for a file that is
    /// not counted.
    fn tick_file(&mut self, f: usize, now: f64, tx: &mut Tx) -> Result<(), String> {
        let Some(file) = index_file(&self.subject.index, &self.body.file_map, f) else { return Ok(()) };
        if !is_countable(file) {
            return Err(format!("{} is not counted toward coverage", file.path));
        }
        let untick = self.tick(f) == Some(Tick::Viewed);
        if let Some(index) = self.subject.index.as_ref() {
            self.reading.cover.set_file_viewed(index, file, !untick, now);
        }
        self.body.diff.set_collapsed(f, !untick);
        self.rebuild_rows();
        if let Some(i) = rows::file_row(&self.body.rows, f) {
            self.move_to(i, tx);
        }
        Ok(())
    }

    /// Moves the cursor to the row of the first line of step `n`'s excerpt (see [`ChangeView::reveal`]: its file unfolded, and, under "hide
    /// whitespace changes", the bar of a hunk of whitespace-only changes opened, so the excerpt is on screen: the person asked to see that code),
    /// the hunk's own row where the line has none. The keyboard goes back to the diff. False when the step's hunk is not in this diff.
    fn show_step(&mut self, n: usize, tx: &mut Tx) -> bool {
        let Some(step) = self.steps().get(n).cloned() else { return false };
        // The first excerpt that is still in the change: a stale one has no place in the diff.
        let Some(first) = step.live_excerpts().next().map(|e| (e.path.to_owned(), e.hunk_id.to_owned(), e.line_start)) else { return false };
        let Some(f) = self.body.diff.file_index(&first.0) else { return false };
        let Some(h) = index_file(&self.subject.index, &self.body.file_map, f).and_then(|file| file.hunks.iter().position(|h| h.id == first.1)) else { return false };
        let Some(at) = self.reveal(f, h, Some(first.2)) else { return false };
        self.lesson.rail.focus = false;
        self.lesson.rail.cursor = n;
        self.move_to(at, tx);
        true
    }

    /// `j` and `k` while the rail has the keys.
    fn rail_move(&mut self, down: bool, tx: &mut Tx) {
        let items = self.rail_items();
        let last = items.len().saturating_sub(1);
        self.lesson.rail.cursor = if down { (self.lesson.rail.cursor + 1).min(last) } else { self.lesson.rail.cursor.saturating_sub(1) };
        if let Some(item) = items.get(self.lesson.rail.cursor) {
            tx.scroll_into_view(rundr_change::rest::rail_key(*item));
        }
    }

    /// Puts the cursor on row `to` and keeps it in view with the margin.
    fn move_to(&mut self, to: usize, tx: &mut Tx) {
        let to = to.min(self.body.rows.len().saturating_sub(1));
        let from = self.nav.cursor;
        self.nav.cursor = to;
        self.prune_visit();
        self.show(from, tx);
    }

    /// Scrolls so the cursor has [`rows::SCROLL_MARGIN`] rows to spare in the direction it moved from `from`.
    fn show(&self, from: usize, tx: &mut Tx) {
        if self.body.rows.is_empty() {
            return;
        }
        let (n, viewport) = (self.body.rows.len(), self.nav.scroll_box.get()[1]);
        // Wrapped lines make tall rows: the margin gives way before the cursor's own row would scroll out of view.
        let at = if self.body.wrap && viewport > 0.0 { rows::margin_row_tall(n, from, self.nav.cursor, viewport, |i| self.row_height(i)) } else { rows::margin_row(n, from, self.nav.cursor) };
        // The scroll that follows is this view's own, not the wheel's (see `gate`).
        self.own_scroll(tx.clock());
        if let Some(key) = self.code_key_of(at) {
            tx.scroll_into_view(key);
        }
    }

    /// `z a`, and `Enter` on a file's header: fold the cursor's file, or unfold it. The cursor stays on the file's
    /// header when it folds.
    fn toggle_file(&mut self, tx: &mut Tx) {
        let Some(row) = self.row(self.nav.cursor) else { return };
        let f = row.file();
        if self.body.diff.files().get(f).is_none_or(|file| file.hunks.is_empty()) {
            return;
        }
        let folded = self.body.diff.collapsed(f);
        self.body.diff.set_collapsed(f, !folded);
        self.rebuild_rows();
        if let Some(i) = rows::file_row(&self.body.rows, f) {
            self.move_to(i, tx);
        }
    }

    /// What `z o` and `Enter` open under the cursor: the bar's lines, the code around a hunk, a folded file. `Err` has
    /// what has to be fetched first.
    fn open_at_cursor(&mut self, tx: &mut Tx) -> Result<bool, Want> {
        let Some(row) = self.row(self.nav.cursor) else { return Ok(false) };
        let want = match row {
            Row::Bar { f, gap } => Want { file: f as usize, gap: gap as usize, how: Open::All },
            Row::Ws { f, h } => {
                self.open_quiet(f, h);
                return Ok(true);
            }
            Row::File(f) if self.body.diff.collapsed(f as usize) => {
                self.body.diff.set_collapsed(f as usize, false);
                self.rebuild_rows();
                if let Some(i) = rows::file_row(&self.body.rows, f as usize) {
                    self.move_to(i, tx);
                }
                return Ok(true);
            }
            _ => return Ok(false),
        };
        self.open(want).map(|_| true)
    }

    /// `n` and `N`: the next or previous match, wrapping round. A message when there is none.
    fn search_step(&mut self, forward: bool, tx: &mut Tx) -> Option<String> {
        if self.nav.search.query.is_empty() {
            return Some("Nothing to repeat yet. Press / to search.".into());
        }
        let found = self.matches();
        let here = self.nav.search.at.filter(|(row, _)| *row == self.nav.cursor);
        let from = here.map_or((self.nav.cursor, None), |(row, col)| (row, Some(col)));
        match rows::next_match(&found, from, forward) {
            Some(i) => {
                self.land(found[i], tx);
                None
            }
            None => Some(format!("No match for \u{201c}{}\u{201d}", self.nav.search.query)),
        }
    }

    fn land(&mut self, m: rows::Match, tx: &mut Tx) {
        self.nav.search.at = Some((m.row, m.col));
        self.move_to(m.row, tx);
    }
}
