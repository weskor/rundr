//! The Read layout of Walkthrough mode (`settings.json`'s `walk_layout`, `read` by default): one step per page, a reading page that scrolls
//! vertically, instead of the player. This file is what it does (its rules, its state, its keys, what a press on a question or an also-file
//! does); what it looks like is [`crate::readview`].
//!
//! - **Pages.** The steps in order, then, where the walkthrough has a rest, the page of the rest (the player's closing card, `Walk::closing`). The
//!   one button that goes on is the footer's: "Next: <the next step's title>", "Next: the rest" on the last step of a walkthrough that has one, and
//!   "Finish review" on the last page, which opens Review with the closing summary on top.
//! - **Coverage.** The same honesty as the player: a page counts only for a manual arrival ([`Arrival::Manual`]), and an excerpt's changed lines are
//!   marked seen (`via.walkthrough`) once that excerpt has been in the viewport for the step dwell with the window active. Scrolling past faster
//!   marks nothing, and nothing is marked by the clock: Read has no auto-advance. The rows of an also-file unfolded in place are read by the
//!   ordinary Review dwell rule, for the rows in view.
//! - **Keys.** `]c` and `[c` move between the page's blocks (the excerpts, the also-files, the questions), the arrows move inside one (the lines of an
//!   excerpt, the rows of a list), `Enter` and `o` act on what has the cursor, `c` writes a note on a focused line. Nothing here starts a generation.

use crate::prelude::*;
use rundr_settings::seq::Act;
use rundr_change::steps;
use rundr_automations::ask::question_text;
use rundr_explain::model::ExcerptRef;
use rundr_change::walk::Arrival;
use rundr_change::Mode;
use rundr_settings::WalkLayout;
use rune::{Live, Tx};
use rundr_explain::model::Step;
use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;

/// The Change card's width under which the steps' rail folds into a dropdown of the strip's "Step n of m".
pub use crate::layout::RAIL_FOLDS_BELOW;
/// How far `j` and `k` scroll the page.
pub const STEP: f32 = 48.0;
/// The most excerpts a step has.
pub const MAX_BLOCKS: usize = 4;
/// The key of the page's scroll viewport for `page` (a page starts at the top of its own).
pub fn scroll_key(page: usize) -> String {
    format!("read-scroll-{page}")
}

// ---- the rules ------------------------------------------------------------------------------------------------------------------------

/// Whether the steps' rail is folded into a dropdown, for a Change card `card_w` points wide (not before the first layout).
pub fn rail_folded(card_w: f32) -> bool {
    card_w > 0.0 && card_w < RAIL_FOLDS_BELOW
}

/// What the footer's one button says and does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next<'a> {
    /// "Next: <title>".
    Step(&'a str),
    /// "Next: the rest".
    Rest,
    /// "Finish review".
    Finish,
}

/// The footer's button for the page of step `step` (or of the rest, when `closing`).
pub fn next_of<'a>(step: usize, steps: &'a [Step], has_rest: bool, closing: bool) -> Next<'a> {
    if closing {
        return Next::Finish;
    }
    // A step that is outdated (every excerpt stale) is skipped: the button goes to the next one that is not.
    match steps.get(step + 1..).and_then(|after| after.iter().find(|s| !s.is_outdated())) {
        Some(next) => Next::Step(&next.title),
        None if has_rest => Next::Rest,
        None => Next::Finish,
    }
}

/// The reference a question carries, in the words of the feature it is typed by (`requests::tell`): the step's number, its title and where its first
/// excerpt is, each cleaned like everything that is typed.
pub fn reference(number: usize, title: &str, place: &str) -> String {
    format!("[rundr] step {number} \"{}\" ({})", rundr_automations::text::clean(title, 60), rundr_automations::text::clean(place, 100))
}

/// Whether a block `block` (x, y, width, height) has been in a viewport `view` enough to count as read: at least half of it, or half of the viewport
/// where it is taller than that.
pub fn in_view(block: [f32; 4], view: [f32; 4]) -> bool {
    if block[3] <= 0.0 || view[3] <= 0.0 {
        return false;
    }
    let top = block[1].max(view[1]);
    let bottom = (block[1] + block[3]).min(view[1] + view[3]);
    (bottom - top) >= 0.5 * block[3].min(view[3])
}

// ---- where the keys are ---------------------------------------------------------------------------------------------------------------

/// What has the page's cursor: the header of an excerpt, a line of one (counted from the excerpt's first), a row of the also-files, a question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    Excerpt(usize),
    Line(usize, u32),
    Also(usize),
    Question(usize),
}

/// How many things each list of the page holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lists {
    /// The lines of each excerpt.
    pub lines: Vec<u32>,
    pub also: usize,
    pub questions: usize,
}

impl Lists {
    /// The page's blocks, in order: each excerpt, the also-files, the questions. What `]c` and `[c` go between.
    pub fn blocks(&self) -> Vec<Stop> {
        let mut out: Vec<Stop> = (0..self.lines.len()).map(Stop::Excerpt).collect();
        if self.also > 0 {
            out.push(Stop::Also(0));
        }
        if self.questions > 0 {
            out.push(Stop::Question(0));
        }
        out
    }
}

/// The block a stop is in, as the block's first stop.
fn block_of(stop: Stop) -> Stop {
    match stop {
        Stop::Excerpt(i) | Stop::Line(i, _) => Stop::Excerpt(i),
        Stop::Also(_) => Stop::Also(0),
        Stop::Question(_) => Stop::Question(0),
    }
}

/// `]c` and `[c`: the next or the previous block from `from` (none: the first, from the top; nothing before the first), staying where it is at
/// the ends.
pub fn block_step(lists: &Lists, from: Option<Stop>, forward: bool) -> Option<Stop> {
    let blocks = lists.blocks();
    let at = from.map(block_of).and_then(|b| blocks.iter().position(|s| *s == b));
    match (at, forward) {
        (None, true) => blocks.first().copied(),
        (None, false) => from,
        (Some(i), true) => blocks.get(i + 1).or(blocks.get(i)).copied(),
        (Some(i), false) => blocks.get(i.saturating_sub(1)).copied(),
    }
}

/// The arrows: a step inside a block, never out of it. On an excerpt's header down goes to its first line, and from its first line up goes back to it.
pub fn list_step(lists: &Lists, from: Option<Stop>, down: bool) -> Option<Stop> {
    match from {
        None => lists.blocks().first().copied().filter(|_| down),
        Some(Stop::Excerpt(i)) => {
            let first = lists.lines.get(i).copied().filter(|n| *n > 0);
            if down && first.is_some() { Some(Stop::Line(i, 0)) } else { from }
        }
        Some(Stop::Line(i, k)) => {
            let last = lists.lines.get(i).copied().unwrap_or(0).saturating_sub(1);
            if down {
                Some(Stop::Line(i, (k + 1).min(last)))
            } else if k == 0 {
                Some(Stop::Excerpt(i))
            } else {
                Some(Stop::Line(i, k - 1))
            }
        }
        Some(Stop::Also(j)) => Some(Stop::Also(if down { (j + 1).min(lists.also.saturating_sub(1)) } else { j.saturating_sub(1) })),
        Some(Stop::Question(q)) => Some(Stop::Question(if down { (q + 1).min(lists.questions.saturating_sub(1)) } else { q.saturating_sub(1) })),
    }
}

pub fn head_key(i: usize) -> String {
    format!("read-head-{i}")
}

pub fn also_key(j: usize) -> String {
    format!("read-also-{j}")
}

pub fn question_key(q: usize) -> String {
    format!("read-question-{q}")
}

/// The note that lights with a stop: the letter of the note on the line the cursor is on.
pub fn letter_of(step: &Step, stop: Stop) -> Option<char> {
    let Stop::Line(i, k) = stop else { return None };
    step.lettered_notes().into_iter().find(|(_, at, n)| *at == i && n.line == k).map(|(c, ..)| c)
}

// ---- the page's state -----------------------------------------------------------------------------------------------------------------

/// Where the last frame drew the page: its scroll (offset, the end, the viewport's height), the viewport and each excerpt's block.
#[derive(Clone)]
pub struct Frame {
    pub scroll: Rc<Cell<[f32; 3]>>,
    pub view: Live<[f32; 4]>,
    pub blocks: [Live<[f32; 4]>; MAX_BLOCKS],
}

impl Default for Frame {
    fn default() -> Frame {
        Frame { scroll: Rc::new(Cell::new([0.0; 3])), view: Live::new([0.0; 4]), blocks: std::array::from_fn(|_| Live::new([0.0; 4])) }
    }
}

/// What a view keeps of its Read layout.
#[derive(Default)]
pub struct State {
    /// The page the rest of this is about: another page starts it afresh.
    page: Option<(usize, u64)>,
    /// The cursor.
    pub cursor: Option<Stop>,
    /// The note whose letter is lit (the pointer is on it or on its line).
    pub hot: Option<char>,
    /// The also-files of the page that are unfolded, by their place in the step's list.
    pub also: BTreeSet<usize>,
    /// The rows of `ChangeView::rows` of the unfolded also-files that are in the viewport.
    pub visible: BTreeSet<usize>,
    pub frame: Frame,
    /// The Map is open in a narrow panel (where it is folded until the person opens it; elsewhere `settings.walk_map` says).
    pub map_narrow: bool,
    /// Since when each excerpt has been in the viewport, and whether its lines were marked for this arrival.
    since: [Option<f64>; MAX_BLOCKS],
    done: [bool; MAX_BLOCKS],
}

impl State {
    /// Forgets everything about the page (another page, or another layout, is shown).
    pub fn reset(&mut self) {
        self.page = None;
        self.cursor = None;
        self.hot = None;
        self.also.clear();
        self.visible.clear();
        self.since = [None; MAX_BLOCKS];
        self.done = [false; MAX_BLOCKS];
    }

    /// Takes the page `page` reached by arrival number `epoch`: another one starts the state afresh.
    fn enter(&mut self, page: usize, epoch: u64) {
        if self.page != Some((page, epoch)) {
            let keep = self.page.is_some_and(|(p, _)| p == page);
            self.since = [None; MAX_BLOCKS];
            self.done = [false; MAX_BLOCKS];
            if !keep {
                self.cursor = None;
                self.hot = None;
                self.also.clear();
                self.visible.clear();
            }
            self.page = Some((page, epoch));
        }
    }

    /// The scroll's offset, its end and the viewport's height.
    pub fn scroll(&self) -> [f32; 3] {
        self.frame.scroll.get()
    }
}

// ---- the view's side ------------------------------------------------------------------------------------------------------------------
// ---- the window's side ----------------------------------------------------------------------------------------------------------------

pub trait ReadActs: WalkHost {
    /// Whether Walkthrough mode shows the Read layout.
    fn walk_is_read(&self) -> bool {
        self.settings().walk_layout == WalkLayout::Read
    }

    /// A press outside the steps' dropdown: it closes.
    fn change_close_steps(&mut self) {
        if let Some(v) = self.change_front().map(str::to_owned).and_then(|id| self.view_mut(&id)) {
            v.lesson.rail.focus = false;
        }
    }

    /// A key's act in the Walkthrough (both layouts): while the steps' dropdown is open it has the keys that move and pick; `true` when it took the act.
    fn walk_rail_key(&mut self, id: &str, act: Act, tx: &mut Tx) -> bool {
        if !self.view(id).is_some_and(|v| v.lesson.rail.focus && (rail_folded(v.browse.tree.card_w) || !self.walk_is_read())) {
            return false;
        }
        match act {
            Act::Down | Act::Up => {
                if let Some(v) = self.view_mut(id) {
                    v.rail_move(act == Act::Down, tx);
                }
                true
            }
            Act::Activate => {
                let item = self.view(id).and_then(|v| v.rail_items().get(v.lesson.rail.cursor).copied());
                match item {
                    Some(rundr_change::rest::RailItem::Step(n)) => self.walk_goto(n, tx),
                    Some(rundr_change::rest::RailItem::Group(_)) => self.walk_rest_page(tx),
                    _ => {}
                }
                true
            }
            _ => false,
        }
    }

    /// The steps' dropdown (the strip's "Step n of m" where the rail is folded) opens or closes, the cursor on the page's own step. In Review it is
    /// the rail's own focus (`space s`); in Walkthrough mode it is `s`.
    fn change_steps_dropdown(&mut self) {
        let Some(v) = self.change_front().map(str::to_owned).and_then(|id| self.view_mut(&id)) else { return };
        if v.mode == Mode::Walkthrough {
            v.lesson.rail.cursor = if v.lesson.walk.closing { v.steps().len() } else { v.lesson.walk.step };
            v.lesson.rail.focus = !v.lesson.rail.focus;
        } else {
            v.toggle_rail();
        }
    }

    /// The page of the rest, from wherever the walkthrough is (the dropdown's row for it): the last step is the one it came from.
    fn walk_rest_page(&mut self, tx: &mut Tx) {
        let now = tx.clock();
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let Some(v) = self.view_mut(&id).filter(|v| v.walk_ready() && !v.rest().is_empty()) else { return };
        v.lesson.walk.update(now);
        v.lesson.walk.goto(v.steps().len() - 1, Arrival::Manual, now);
        v.lesson.walk.close();
        v.lesson.rail.focus = false;
        self.speech_sync(tx);
    }

    /// A key's act in the Read layout: the steps' dropdown first, then the note on a line (`c`) and its deletion (`d d`), the page's motions and `Enter`, and
    /// what the player's keys mean here (`space u` mutes the narration, `space m` is the Map; `n` is nothing here: the page has no search).
    fn read_key(&mut self, id: &str, act: Act, tx: &mut Tx) {
        if self.walk_rail_key(id, act, tx) {
            return;
        }
        match act {
            Act::NoteLine => self.read_note(id, tx),
            Act::NoteDelete => self.read_note_delete(id, tx),
            Act::Down | Act::Up | Act::HalfDown | Act::HalfUp | Act::Top | Act::Bottom | Act::NextHunk | Act::PrevHunk | Act::Activate => self.read_act(id, act, tx),
            other => {
                if let Some(walk) = crate::playback::WalkAct::of(other) {
                    self.walk_act(id, walk, tx.clock(), tx);
                }
            }
        }
    }

    /// Whether the window may take the viewport's rows as read (an also-file unfolded in place): active, nothing floating over the view, the
    /// view's keys started, as Review's own rule has it.
    fn change_reading_read(&self) -> bool {
        self.view_is_free()
            && self.change_front().and_then(|id| self.view(id)).is_some_and(|v| v.reading.started && v.mode == Mode::Walkthrough && v.walk_ready() && !v.lesson.walk.closing && v.writing.compose.is_none())
    }

    /// `change.walk` with `layout`, `layout-read` or `layout-play`: the layout of Walkthrough mode, remembered in settings.json. The step stays.
    fn change_set_walk_layout(&mut self, to: Option<WalkLayout>, tx: &mut Tx) {
        let layout = to.unwrap_or_else(|| self.settings().walk_layout.other());
        if layout == self.settings().walk_layout {
            return;
        }
        self.settings_mut().walk_layout = layout;
        self.write_settings();
        let now = tx.clock();
        for (_, v) in self.views_mut() {
            v.views.walk_mut().read.reset();
            v.lesson.walk.pause(now);
            v.lesson.walk.unwatch();
            v.unwatch();
            v.views.walk_mut().pan.forget();
        }
        self.speech_sync(tx);
        self.change_remember(tx);
    }

    /// `d`: the Read layout's Map section (the diagram) opens or folds, remembered.
    fn change_toggle_map(&mut self) {
        let front = self.change_front().map(str::to_owned);
        let narrow = front.as_deref().and_then(|id| self.view(id)).is_some_and(|v| crate::layout::plan(v.browse.tree.card_w, v.views.walk().main_w).narrow);
        if narrow {
            if let Some(v) = front.as_deref().and_then(|id| self.view_mut(id)) {
                let open = &mut v.views.walk_mut().read.map_narrow;
                *open = !*open;
            }
            return;
        }
        self.settings_mut().walk_map = !self.settings().walk_map;
        self.write_settings();
    }

    /// Scrolls the page by `by` points or to `to`, and keeps what the frame knows of it.
    fn read_scroll(&mut self, id: &str, by: Option<f32>, to: Option<f32>, tx: &mut Tx) {
        let Some(v) = self.view_mut(id) else { return };
        let [offset, max, view] = v.views.walk_mut().read.frame.scroll.get();
        let y = to.unwrap_or(offset + by.unwrap_or(0.0)).clamp(0.0, max.max(0.0));
        v.views.walk_mut().read.frame.scroll.set([y, max, view]);
        tx.scroll_to_y(scroll_key(v.read_page()), y);
    }

    /// The motions the sequencer and the keymap give in the Read layout (`j` and `k` scroll the page, `ctrl-d` and `ctrl-u` half of it, `gg` and `G`
    /// its ends, `]c` and `[c` the blocks, `Enter` acts on the cursor).
    fn read_act(&mut self, id: &str, act: Act, tx: &mut Tx) {
        match act {
            Act::Down | Act::Up => self.read_scroll(id, Some(if act == Act::Down { STEP } else { -STEP }), None, tx),
            Act::HalfDown | Act::HalfUp => {
                let half = self.view(id).map_or(0.0, |v| v.views.walk().read.scroll()[2] / 2.0);
                self.read_scroll(id, Some(if act == Act::HalfDown { half } else { -half }), None, tx);
            }
            Act::Top | Act::Bottom => {
                let end = self.view(id).map_or(0.0, |v| v.views.walk().read.scroll()[1]);
                self.read_scroll(id, None, Some(if act == Act::Top { 0.0 } else { end }), tx);
            }
            Act::NextHunk | Act::PrevHunk => self.read_move(id, act == Act::NextHunk, true, tx),
            Act::Activate => self.read_activate(id, false, tx),
            _ => {}
        }
    }

    /// The cursor goes to the next or previous block (`blocks`), or one step inside its block (the arrows), and the page scrolls it into view.
    fn read_move(&mut self, id: &str, forward: bool, blocks: bool, tx: &mut Tx) {
        let Some(v) = self.view_mut(id).filter(|v| v.walk_ready()) else { return };
        let lists = v.read_lists();
        let page = v.read_page();
        v.views.walk_mut().read.enter(page, v.lesson.walk.epoch);
        let from = v.read_cursor();
        let to = if blocks { block_step(&lists, from, forward) } else { list_step(&lists, from, forward) };
        let Some(to) = to else { return };
        v.views.walk_mut().read.cursor = Some(to);
        v.views.walk_mut().read.hot = v.steps().get(v.lesson.walk.step).and_then(|s| letter_of(s, to));
        tx.scroll_into_view(v.stop_key(to));
    }

    /// A press or `Enter` (`open`: the Open in Review button) on what has the cursor: an excerpt (or one of its lines) opens in Review, an also-file unfolds (`open`: opens in
    /// Review), a question is asked.
    fn read_activate(&mut self, id: &str, open: bool, tx: &mut Tx) {
        let Some(v) = self.view(id).filter(|v| v.walk_ready()) else { return };
        match v.read_cursor() {
            Some(Stop::Excerpt(i) | Stop::Line(i, _)) => self.read_open_excerpt(id, i, tx),
            // An also-file opens in Review (the page has no place to unfold it).
            Some(Stop::Also(j)) => self.read_open_also(id, j, tx),
            Some(Stop::Question(q)) if !open => self.read_ask(id, Some(q), tx),
            Some(Stop::Question(_)) => {}
            // Nothing has the cursor: the step's first excerpt, or the first file of the rest, in Review (what "Open in Review" does in the player).
            None => {
                let now = tx.clock();
                let Some(closing) = self.view(id).map(|v| v.lesson.walk.closing) else { return };
                match if closing { self.open_rest_in_review(id, now, tx) } else { self.open_in_review(id, now, tx) } {
                    Ok(()) => self.change_remember(tx),
                    Err(message) => self.toast(if closing { "The rest" } else { "Step" }, &message, true),
                }
                self.speech_sync(tx);
            }
        }
    }

    /// Pressing an excerpt's header: that excerpt in Review.
    fn read_open_excerpt(&mut self, id: &str, i: usize, tx: &mut Tx) {
        let now = tx.clock();
        let Some(n) = self.view(id).map(|v| v.lesson.walk.step) else { return };
        match self.open_excerpt_in_review(id, n, i, now, tx) {
            Ok(()) => self.change_remember(tx),
            Err(message) => self.toast("Step", &message, true),
        }
        self.speech_sync(tx);
    }

    /// An also-file's header in Review.
    fn read_open_also(&mut self, id: &str, j: usize, tx: &mut Tx) {
        let now = tx.clock();
        let Some(v) = self.view(id) else { return };
        let path = v.steps().get(v.lesson.walk.step).and_then(|s| s.also.get(j)).map(|a| a.path.clone()).unwrap_or_default();
        let file = v.also_file(j);
        let went = file.is_some_and(|f| self.open_file_in_review(id, f, now, tx));
        if went {
            self.change_remember(tx);
        } else {
            self.toast("Step", &format!("{path} is not in this diff."), true);
        }
    }

    /// A press on a question (`Some`), or on "Ask about this step" (`None`): the question goes to the space's agent by the one rule that asking about
    /// lines has too (`ask_the_agent`, `requests::ask`): it is the person's own press, so it needs no automation, and it is typed into the
    /// agent's terminal (the person picks where there are several) with the same cleaning and no Enter, else it is put on the clipboard. Never starts a generation.
    fn read_ask(&mut self, id: &str, question: Option<usize>, tx: &mut Tx) {
        let Some(v) = self.view(id).filter(|v| v.walk_ready() && !v.lesson.walk.closing) else { return };
        let n = v.lesson.walk.step;
        let Some(reference) = v.read_reference(n) else { return };
        let words = question.and_then(|q| v.steps().get(n).and_then(|s| s.questions.get(q))).cloned().unwrap_or_default();
        let text = question_text(&reference, &words);
        self.ask_the_agent(id, text, !rundr_automations::text::clean(&words, 160).is_empty(), tx);
    }

    /// "Finish review": Review, with the closing summary over it.
    fn read_finish(&mut self, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        self.change_mode(Mode::Review, tx);
        self.open_summary(tx);
        let _ = id;
    }

    /// A press on a line of an excerpt, or on a question, an also-file or a header: the cursor goes there.
    fn read_cursor_to(&mut self, stop: Stop) {
        if let Some(v) = self.change_front().map(str::to_owned).and_then(|id| self.view_mut(&id)) {
            let page = v.read_page();
            v.views.walk_mut().read.enter(page, v.lesson.walk.epoch);
            v.views.walk_mut().read.cursor = Some(stop);
            v.views.walk_mut().read.hot = v.steps().get(v.lesson.walk.step).and_then(|s| letter_of(s, stop));
        }
    }

    /// `c` on a focused line: the composer opens under it (Review's own, in the same store of notes), the note shows in Review too. Says why when
    /// there is no line to write on.
    fn read_note(&mut self, id: &str, tx: &mut Tx) {
        let Some(v) = self.view_mut(id).filter(|v| v.walk_ready()) else { return };
        let Some(Stop::Line(i, k)) = v.read_cursor() else {
            return self.toast("Notes", "Move to a line of an excerpt (the arrows) to write a note on it.", false);
        };
        let Some(e) = v.steps().get(v.lesson.walk.step).and_then(|s| s.excerpt_at(i)) else { return };
        let line = e.line_start + k;
        let Some((f, h)) = v.excerpt_place(&e) else {
            return self.toast("Notes", "This excerpt is not in this diff, so a note cannot be written on it.", false);
        };
        let target = rundr_change::note::Target::Lines { f, h, start: line, end: line };
        let existing = rundr_change::index_hunk(&v.subject.index, &v.body.file_map, f as usize, h as usize).and_then(|(_, hunk)| v.writing.notes.find(hunk, rundr_change::notes::Scope::Lines { start: line, end: line }));
        let seed = v.compose_open(target, existing);
        tx.scroll_into_view(READ_COMPOSE);
        *self.note_edit_mut() = rune::TextEdit::new(seed);
        self.note_edit_mut().focused = true;
        tx.focus(rundr_change::ids::COMPOSE_INPUT, false);
    }

    /// The note `d d` deletes on a focused line (the same notes as Review's; one that was written in a commit's view is not deleted from here): its number,
    /// or the words that say why there is none.
    fn read_note_to_delete(&self, id: &str) -> Result<usize, String> {
        let v = self.view(id).filter(|v| v.walk_ready()).ok_or("No walkthrough is shown.")?;
        let Some(Stop::Line(i, k)) = v.read_cursor() else {
            return Err("Move to a line of an excerpt (the arrows) with a note on it to delete the note.".to_owned());
        };
        let e = v.steps().get(v.lesson.walk.step).and_then(|s| s.excerpt_at(i)).ok_or("No excerpt under the cursor.")?;
        let line = e.line_start + k;
        let (f, h) = v.excerpt_place(&e).ok_or("No note under the cursor to delete.")?;
        let found = rundr_change::index_hunk(&v.subject.index, &v.body.file_map, f as usize, h as usize).and_then(|(_, hunk)| v.writing.notes.find(hunk, rundr_change::notes::Scope::Lines { start: line, end: line }));
        let n = found.ok_or("No note under the cursor to delete.")?;
        match v.writing.notes.foreign_of(n) {
            Some((sha, _)) => Err(format!("Written in commit {}: delete it there.", rundr_change::commits::short(&sha))),
            None => Ok(n),
        }
    }

    /// The id of the note Delete would remove now (see `NoteActs::note_delete_target`).
    fn read_note_delete_target(&self, id: &str) -> Result<String, String> {
        let n = self.read_note_to_delete(id)?;
        self.view(id).and_then(|v| v.writing.notes.get(n)).map(|note| note.id.clone()).ok_or_else(|| "No note under the cursor to delete.".to_owned())
    }

    /// Deletes that note (the question was asked: see `change.note_delete`).
    fn read_note_delete(&mut self, id: &str, tx: &mut Tx) {
        let now = tx.clock();
        let n = match self.read_note_to_delete(id) {
            Ok(n) => n,
            Err(why) => return self.toast("Notes", &why, false),
        };
        if let Some(v) = self.view_mut(id) {
            v.note_delete(n, now);
        }
    }
}
impl<H: WalkHost> ReadActs for H {}

/// The key of the composer in the page.
pub const READ_COMPOSE: &str = "read-compose";
/// How many lines of `excerpt` the page's code has: those of its hunk when the hunk is in the diff (the range held to it), else those of its own text.
fn line_count<V: WalkViews>(v: &Change<V>, excerpt: &ExcerptRef) -> usize {
    // A stale excerpt has no lines of the change to move over: its old text is shown folded, dimmed, and the cursor never goes into it.
    if excerpt.stale {
        return 0;
    }
    match steps::hunk_len(&v.subject.index, excerpt.hunk_id) {
        Some(len) => steps::span(excerpt, len).map_or(0, |(a, b)| (b - a) as usize + 1),
        None => excerpt.excerpt.split('\n').count(),
    }
}

/// The methods of the view the window keeps (they scroll it or touch the state only it has); the model's are `rundr_change::Change`'s.
pub trait ReadExt {
    /// What the footer's button does on this page.
    fn read_next(&self) -> Next<'_>;
    /// The things each list of this page's step holds (nothing on the rest page).
    fn read_lists(&self) -> Lists;
    /// The reference of step `n`: its number, title and first excerpt's place.
    fn read_reference(&self, n: usize) -> Option<String>;

    /// The cursor, where this page has one.
    fn read_cursor(&self) -> Option<Stop>;
    /// Looks at the excerpts in view at `now` (`active`: the window is active and nothing floats over the view) and marks the changed lines of each
    /// one that has been in the viewport for `dwell` seconds, once for an arrival. Only a manual arrival counts, and never the rest page. True when
    /// coverage changed.
    fn read_watch(&mut self, active: bool, now: f64, dwell: f64) -> bool;
    /// When the first excerpt in view is due to be marked, on the window's clock.
    fn read_next_due(&self, dwell: f64) -> Option<f64>;
    /// The rows of the unfolded also-files that are in view, as Review's own dwell reads rows.
    fn read_rows_in_view(&self) -> Vec<rundr_change::rows::Row>;
}

impl<V: WalkViews> ReadExt for Change<V> {
    /// What the footer's button does on this page.
    fn read_next(&self) -> Next<'_> {
        next_of(self.lesson.walk.step, self.steps(), !self.rest().is_empty(), self.lesson.walk.closing)
    }

    /// The things each list of this page's step holds (nothing on the rest page).
    fn read_lists(&self) -> Lists {
        let Some(step) = self.steps().get(self.lesson.walk.step).filter(|_| !self.lesson.walk.closing) else { return Lists::default() };
        Lists { lines: step.excerpts().map(|e| line_count(self, &e) as u32).collect(), also: step.also.len(), questions: step.questions.len() }
    }

    /// The reference of step `n`: its number, title and first excerpt's place.
    fn read_reference(&self, n: usize) -> Option<String> {
        let step = self.steps().get(n)?;
        let place = step.excerpt_at(0).map(|e| self.place_of(&e)).unwrap_or_default();
        Some(reference(n + 1, &step.title, &place))
    }

    /// The cursor, where this page has one.
    fn read_cursor(&self) -> Option<Stop> {
        let (page, _) = self.views.walk().read.page?;
        (page == self.read_page()).then_some(self.views.walk().read.cursor).flatten()
    }

    /// Looks at the excerpts in view at `now` (`active`: the window is active and nothing floats over the view) and marks the changed lines of each
    /// one that has been in the viewport for `dwell` seconds, once for an arrival. Only a manual arrival counts, and never the rest page. True when
    /// coverage changed.
    fn read_watch(&mut self, active: bool, now: f64, dwell: f64) -> bool {
        let page = self.read_page();
        self.views.walk_mut().read.enter(page, self.lesson.walk.epoch);
        let step = self.lesson.walk.step;
        if !active || self.lesson.walk.arrival != Arrival::Manual || self.lesson.walk.closing || self.steps().get(step).is_none() {
            self.views.walk_mut().read.since = [None; MAX_BLOCKS];
            return false;
        }
        let view = self.views.walk_mut().read.frame.view.get();
        let count = self.steps()[step].excerpt_count().min(MAX_BLOCKS);
        let mut changed = false;
        for i in 0..count {
            if self.views.walk_mut().read.done[i] {
                continue;
            }
            if !in_view(self.views.walk_mut().read.frame.blocks[i].get(), view) {
                self.views.walk_mut().read.since[i] = None;
                continue;
            }
            let since = *self.views.walk_mut().read.since[i].get_or_insert(now);
            if now >= since + dwell {
                self.views.walk_mut().read.done[i] = true;
                self.views.walk_mut().read.since[i] = None;
                changed |= self.mark_excerpt(step, i, now);
            }
        }
        changed
    }

    /// When the first excerpt in view is due to be marked, on the window's clock.
    fn read_next_due(&self, dwell: f64) -> Option<f64> {
        self.views.walk().read.since.iter().flatten().map(|since| *since + dwell).min_by(f64::total_cmp)
    }

    /// The rows of the unfolded also-files that are in view, as Review's own dwell reads rows.
    fn read_rows_in_view(&self) -> Vec<rundr_change::rows::Row> {
        self.views.walk().read.visible.iter().filter_map(|i| self.body.rows.get(*i).copied()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::reference;
    use rundr_automations::ask::{place_text, question_text};

    #[test]
    fn a_question_is_one_line_of_plain_text_with_the_steps_number_title_and_place() {
        let reference = reference(4, "Two small follow-ups", "src/review/parse.rs:41");
        assert_eq!(reference, "[rundr] step 4 \"Two small follow-ups\" (src/review/parse.rs:41)");
        assert_eq!(question_text(&reference, "Does anything else print a tilde in a patch?"), "[rundr] step 4 \"Two small follow-ups\" (src/review/parse.rs:41): Does anything else print a tilde in a patch?");
        // No question: it ends where the person goes on.
        assert_eq!(question_text(&reference, ""), "[rundr] step 4 \"Two small follow-ups\" (src/review/parse.rs:41): ");
        assert_eq!(question_text(&reference, "  \u{1b}[31m "), "[rundr] step 4 \"Two small follow-ups\" (src/review/parse.rs:41): ", "nothing left of a question that was only an escape");
        // What a model wrote is cleaned like everything that is typed: escapes, control characters, line breaks, invisible marks.
        let hostile = reference_of("evil\u{1b}[2J\u{7}\ntitle\u{202e}", "p\u{0}ath\n:1");
        assert!(!hostile.chars().any(|c| c.is_control()), "{hostile:?}");
        assert!(!hostile.contains('\u{202e}') && !hostile.contains("[2J"), "{hostile:?}");
        let asked = question_text(&hostile, "ask\r\nme\u{1b}]0;x\u{7} \u{200b}now");
        assert!(!asked.chars().any(|c| c.is_control()) && asked.ends_with("ask me now"), "{asked:?}");
        // One line of at most the feature's own length, cut with an ellipsis.
        let long = question_text(&reference, &"why ".repeat(200));
        assert!(long.chars().count() <= rundr_automations::text::MESSAGE_MAX && long.ends_with('\u{2026}'), "{}", long.chars().count());
        assert!(!long.contains('\n'));
        assert_eq!(place_text("a.rs", Some((3, 9))), "a.rs:3-9");
        assert_eq!(place_text("a.rs", Some((3, 3))), "a.rs:3");
        assert_eq!(place_text("a.rs", None), "a.rs");
    }

    fn reference_of(title: &str, place: &str) -> String {
        reference(2, title, place)
    }
}
