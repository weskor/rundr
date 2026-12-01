//! The Read layout of Walkthrough mode (`settings.json`'s `walk_layout`, `read` by default): one step per page, a reading page that scrolls
//! vertically, instead of the player. This file is what it does (its rules, its state, its keys, what a press on a question or an also-file
//! does); what it looks like is [`super::readview`].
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

use super::keys::Act;
use super::stack;
use super::walk::Arrival;
use super::{ChangeView, Mode};
use crate::requests::tell;
use crate::settings::WalkLayout;
use crate::state::Rundr;
use rune::{Live, Tx};
use rundr_explain::model::{ExcerptRef, Step};
use std::cell::Cell;
use std::collections::BTreeSet;
use std::ops::Range;
use std::rc::Rc;

/// The Change card's width from which the notes of an excerpt stand in a column to the right of it (the page is about a column's width less than
/// this: the rail, when it is there, takes 280); under it they are listed under the excerpt.
pub const NOTES_RIGHT_AT: f32 = 1100.0;
/// The Change card's width under which the steps' rail folds into a dropdown of the strip's "Step n of m".
pub const RAIL_FOLDS_BELOW: f32 = 900.0;
/// The longest a line of prose is, in characters.
pub const MEASURE_CHARS: usize = 72;
/// The most rows of an also-file the page unfolds in place; the rest is for Review.
pub const ALSO_CAP: usize = 400;
/// How far `j` and `k` scroll the page.
pub const STEP: f32 = 48.0;
/// The most excerpts a step has.
pub const MAX_BLOCKS: usize = 4;
/// The key of the page's scroll viewport for `page` (a page starts at the top of its own).
pub fn scroll_key(page: usize) -> String {
    format!("read-scroll-{page}")
}

// ---- the rules ------------------------------------------------------------------------------------------------------------------------

/// Whether the notes of an excerpt stand to the right of it, for a Change card `card_w` points wide (0, before the first layout, is not wide).
pub fn notes_right(card_w: f32) -> bool {
    card_w >= NOTES_RIGHT_AT
}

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
    format!("[rundr] step {number} \"{}\" ({})", tell::clean(title, 60), tell::clean(place, 100))
}

/// What is typed (or copied) for `question` of the step `reference` names: `[rundr] step 3 "<title>" (<path>:<lines>): <question>`, one line of plain
/// text, cut at the feature's [`tell::MESSAGE_MAX`]. With no question it ends in `: ` for the person to go on from.
pub fn question_text(reference: &str, question: &str) -> String {
    let question = tell::clean(question, 160);
    if question.is_empty() {
        return format!("{}: ", tell::clean(reference, tell::MESSAGE_MAX - 2));
    }
    tell::clean(&format!("{reference}: {question}"), tell::MESSAGE_MAX)
}

/// `path:12-18`, `path:12` or the path alone.
pub fn place_text(path: &str, lines: Option<(u32, u32)>) -> String {
    match lines {
        Some((a, b)) if a != b => format!("{path}:{a}-{b}"),
        Some((a, _)) => format!("{path}:{a}"),
        None => path.to_owned(),
    }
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

/// The key of the element a stop is, for scrolling it into view: `step`'s excerpts start at the line `starts` give.
pub fn stop_key(stop: Stop, starts: &[u32]) -> String {
    match stop {
        Stop::Excerpt(i) => head_key(i),
        Stop::Line(i, k) => stack::line_key(i, (starts.get(i).copied().unwrap_or(0) + k) as usize),
        Stop::Also(j) => also_key(j),
        Stop::Question(q) => question_key(q),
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

impl ChangeView {
    /// The page the walkthrough is on: the step's number, or one past the last for the rest.
    pub fn read_page(&self) -> usize {
        if self.walk.closing { self.steps().len() } else { self.walk.step.min(self.steps().len().saturating_sub(1)) }
    }

    /// What the footer's button does on this page.
    pub fn read_next(&self) -> Next<'_> {
        next_of(self.walk.step, self.steps(), !self.rest().is_empty(), self.walk.closing)
    }

    /// The things each list of this page's step holds (nothing on the rest page).
    pub fn read_lists(&self) -> Lists {
        let Some(step) = self.steps().get(self.walk.step).filter(|_| !self.walk.closing) else { return Lists::default() };
        Lists { lines: step.excerpts().map(|e| stack::line_count(self, &e) as u32).collect(), also: step.also.len(), questions: step.questions.len() }
    }

    /// The line of the hunk each excerpt of the step starts at, for the keys of its lines.
    pub fn read_starts(&self) -> Vec<u32> {
        self.steps().get(self.walk.step).map(|s| s.excerpts().map(|e| e.line_start).collect()).unwrap_or_default()
    }

    /// The cursor, where this page has one.
    pub fn read_cursor(&self) -> Option<Stop> {
        let (page, _) = self.read.page?;
        (page == self.read_page()).then_some(self.read.cursor).flatten()
    }

    /// Where an excerpt of the step starts and ends in its file, for the reference a question carries: the numbers of the first and the last line
    /// of it that have one (the new side's where there is one), none where the hunk is not in this diff.
    pub fn place_of(&self, e: &ExcerptRef) -> String {
        let lines = self.excerpt_place(e).and_then(|(f, h)| {
            let hunk = self.diff.files().get(f as usize)?.hunks.get(h as usize)?;
            let (from, to) = super::steps::span(e, hunk.lines.len())?;
            let numbers = |range: Range<u32>| -> Vec<u32> { range.filter_map(|at| hunk.lines.get(at as usize).and_then(|l| l.new.or(l.old))).collect() };
            let all = numbers(from..to + 1);
            Some((*all.first()?, *all.last()?))
        });
        place_text(e.path, lines)
    }

    /// The reference of step `n`: its number, title and first excerpt's place.
    pub fn read_reference(&self, n: usize) -> Option<String> {
        let step = self.steps().get(n)?;
        let place = step.excerpt_at(0).map(|e| self.place_of(&e)).unwrap_or_default();
        Some(reference(n + 1, &step.title, &place))
    }

    /// Looks at the excerpts in view at `now` (`active`: the window is active and nothing floats over the view) and marks the changed lines of each
    /// one that has been in the viewport for `dwell` seconds, once for an arrival. Only a manual arrival counts, and never the rest page. True when
    /// coverage changed.
    pub fn read_watch(&mut self, active: bool, now: f64, dwell: f64) -> bool {
        let page = self.read_page();
        self.read.enter(page, self.walk.epoch);
        let step = self.walk.step;
        if !active || self.walk.arrival != Arrival::Manual || self.walk.closing || self.steps().get(step).is_none() {
            self.read.since = [None; MAX_BLOCKS];
            return false;
        }
        let view = self.read.frame.view.get();
        let count = self.steps()[step].excerpt_count().min(MAX_BLOCKS);
        let mut changed = false;
        for i in 0..count {
            if self.read.done[i] {
                continue;
            }
            if !in_view(self.read.frame.blocks[i].get(), view) {
                self.read.since[i] = None;
                continue;
            }
            let since = *self.read.since[i].get_or_insert(now);
            if now >= since + dwell {
                self.read.done[i] = true;
                self.read.since[i] = None;
                changed |= self.mark_excerpt(step, i, now);
            }
        }
        changed
    }

    /// When the first excerpt in view is due to be marked, on the window's clock.
    pub fn read_next_due(&self, dwell: f64) -> Option<f64> {
        self.read.since.iter().flatten().map(|since| *since + dwell).min_by(f64::total_cmp)
    }

    /// The rows of the unfolded also-files that are in view, as Review's own dwell reads rows.
    pub fn read_rows_in_view(&self) -> Vec<super::rows::Row> {
        self.read.visible.iter().filter_map(|i| self.rows.get(*i).copied()).collect()
    }

    /// The kit's file of also-file `j` of the step on this page.
    pub fn also_file(&self, j: usize) -> Option<usize> {
        let step = self.steps().get(self.walk.step)?;
        self.diff.file_index(&step.also.get(j)?.path)
    }

    /// The rows of kit file `f` that the page unfolds in place: its hunks, bars and lines (not its header, which is the also-file's own row), at most
    /// [`ALSO_CAP`], and how many there are in all.
    pub fn also_rows(&self, f: usize) -> (Range<usize>, usize) {
        let start = self.rows.iter().position(|r| r.file() == f && !matches!(r, super::rows::Row::File(_)));
        let Some(start) = start else { return (0..0, 0) };
        let len = self.rows[start..].iter().take_while(|r| r.file() == f).count();
        (start..start + len.min(ALSO_CAP), len)
    }
}

// ---- the window's side ----------------------------------------------------------------------------------------------------------------

impl Rundr {
    /// Whether Walkthrough mode shows the Read layout.
    pub fn walk_is_read(&self) -> bool {
        self.settings.walk_layout == WalkLayout::Read
    }

    /// A press outside the steps' dropdown: it closes.
    pub fn change_close_steps(&mut self) {
        if let Some(v) = self.change_front().map(str::to_owned).and_then(|id| self.changes.get_mut(&id)) {
            v.rail.focus = false;
        }
    }

    /// A key's act in the Walkthrough (both layouts): while the steps' dropdown is open it has the keys that move and pick; `true` when it took the act.
    pub(super) fn walk_rail_key(&mut self, id: &str, act: Act, tx: &mut Tx) -> bool {
        if !self.changes.get(id).is_some_and(|v| v.rail.focus && (rail_folded(v.tree.card_w) || (v.next.on && !self.walk_is_read()))) {
            return false;
        }
        match act {
            Act::Down | Act::Up => {
                if let Some(v) = self.changes.get_mut(id) {
                    v.rail_move(act == Act::Down, tx);
                }
                true
            }
            Act::Activate => {
                let item = self.changes.get(id).and_then(|v| v.rail_items().get(v.rail.cursor).copied());
                match item {
                    Some(super::rest::RailItem::Step(n)) => self.walk_goto(n, tx),
                    Some(super::rest::RailItem::Group(_)) => self.walk_rest_page(tx),
                    _ => {}
                }
                true
            }
            _ => false,
        }
    }

    /// The steps' dropdown (the strip's "Step n of m" where the rail is folded) opens or closes, the cursor on the page's own step. In Review it is
    /// the rail's own focus (`space s`); in Walkthrough mode it is `s`.
    pub fn change_steps_dropdown(&mut self) {
        let Some(v) = self.change_front().map(str::to_owned).and_then(|id| self.changes.get_mut(&id)) else { return };
        if v.mode == Mode::Walkthrough {
            v.rail.cursor = if v.walk.closing { v.steps().len() } else { v.walk.step };
            v.rail.focus = !v.rail.focus;
        } else {
            v.toggle_rail();
        }
    }

    /// The page of the rest, from wherever the walkthrough is (the dropdown's row for it): the last step is the one it came from.
    pub fn walk_rest_page(&mut self, tx: &mut Tx) {
        let now = tx.clock();
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let Some(v) = self.changes.get_mut(&id).filter(|v| v.walk_ready() && !v.rest().is_empty()) else { return };
        v.walk.update(now);
        v.walk.goto(v.steps().len() - 1, Arrival::Manual, now);
        v.walk.close();
        v.rail.focus = false;
        self.speech_sync(tx);
    }

    /// A key's act in the Read layout: the steps' dropdown first, then the note on a line (`c`) and its deletion (`d d`), the page's motions and `Enter`, and
    /// what the player's keys mean here (`space u` mutes the narration, `space m` is the Map; `n` is nothing here: the page has no search).
    pub(super) fn read_key(&mut self, id: &str, act: Act, tx: &mut Tx) {
        if self.walk_rail_key(id, act, tx) {
            return;
        }
        match act {
            Act::NoteLine => self.read_note(id, tx),
            Act::NoteDelete => self.read_note_delete(id, tx),
            Act::Down | Act::Up | Act::HalfDown | Act::HalfUp | Act::Top | Act::Bottom | Act::NextHunk | Act::PrevHunk | Act::Activate => self.read_act(id, act, tx),
            other => {
                if let Some(walk) = super::playback::WalkAct::of(other) {
                    self.walk_act(id, walk, tx.clock(), tx);
                }
            }
        }
    }

    /// Whether the window may take the viewport's rows as read (an also-file unfolded in place): active, nothing floating over the view, the
    /// view's keys started, as Review's own rule has it.
    pub fn change_reading_read(&self) -> bool {
        self.window_active
            && self.overlays.is_empty()
            && !self.change_picker.is_open()
            && !self.change_commits.is_open()
            && !self.change_options_open
            && self.change_front().and_then(|id| self.changes.get(id)).is_some_and(|v| v.started && v.mode == Mode::Walkthrough && v.walk_ready() && !v.walk.closing && v.compose.is_none())
    }

    /// `change.walk` with `layout`, `layout-read` or `layout-play`: the layout of Walkthrough mode, remembered in settings.json. The step stays.
    pub fn change_set_walk_layout(&mut self, to: Option<WalkLayout>, tx: &mut Tx) {
        let layout = to.unwrap_or_else(|| self.settings.walk_layout.other());
        if layout == self.settings.walk_layout {
            return;
        }
        self.settings.walk_layout = layout;
        self.write_settings();
        let now = tx.clock();
        for v in self.changes.values_mut() {
            v.read.reset();
            v.walk.pause(now);
            v.walk.unwatch();
            v.unwatch();
            v.pan.forget();
        }
        self.speech_sync(tx);
        self.change_remember(tx);
    }

    /// `d`: the Read layout's Map section (the diagram) opens or folds, remembered.
    pub fn change_toggle_map(&mut self) {
        self.settings.walk_map = !self.settings.walk_map;
        self.write_settings();
    }

    /// Scrolls the page by `by` points or to `to`, and keeps what the frame knows of it.
    pub(super) fn read_scroll(&mut self, id: &str, by: Option<f32>, to: Option<f32>, tx: &mut Tx) {
        let Some(v) = self.changes.get_mut(id) else { return };
        let [offset, max, view] = v.read.frame.scroll.get();
        let y = to.unwrap_or(offset + by.unwrap_or(0.0)).clamp(0.0, max.max(0.0));
        v.read.frame.scroll.set([y, max, view]);
        tx.scroll_to_y(scroll_key(v.read_page()), y);
    }

    /// The motions the sequencer and the keymap give in the Read layout (`j` and `k` scroll the page, `ctrl-d` and `ctrl-u` half of it, `gg` and `G`
    /// its ends, `]c` and `[c` the blocks, `Enter` acts on the cursor).
    pub(super) fn read_act(&mut self, id: &str, act: Act, tx: &mut Tx) {
        match act {
            Act::Down | Act::Up => self.read_scroll(id, Some(if act == Act::Down { STEP } else { -STEP }), None, tx),
            Act::HalfDown | Act::HalfUp => {
                let half = self.changes.get(id).map_or(0.0, |v| v.read.scroll()[2] / 2.0);
                self.read_scroll(id, Some(if act == Act::HalfDown { half } else { -half }), None, tx);
            }
            Act::Top | Act::Bottom => {
                let end = self.changes.get(id).map_or(0.0, |v| v.read.scroll()[1]);
                self.read_scroll(id, None, Some(if act == Act::Top { 0.0 } else { end }), tx);
            }
            Act::NextHunk | Act::PrevHunk => self.read_move(id, act == Act::NextHunk, true, tx),
            Act::Activate => self.read_activate(id, false, tx),
            _ => {}
        }
    }

    /// The cursor goes to the next or previous block (`blocks`), or one step inside its block (the arrows), and the page scrolls it into view.
    pub(super) fn read_move(&mut self, id: &str, forward: bool, blocks: bool, tx: &mut Tx) {
        let Some(v) = self.changes.get_mut(id).filter(|v| v.walk_ready()) else { return };
        let lists = v.read_lists();
        let page = v.read_page();
        v.read.enter(page, v.walk.epoch);
        let from = v.read_cursor();
        let to = if blocks { block_step(&lists, from, forward) } else { list_step(&lists, from, forward) };
        let Some(to) = to else { return };
        v.read.cursor = Some(to);
        v.read.hot = v.steps().get(v.walk.step).and_then(|s| letter_of(s, to));
        tx.scroll_into_view(if v.next.on { v.next_stop_key(to) } else { stop_key(to, &v.read_starts()) });
    }

    /// A press or `Enter` (`open`: the Open in Review button) on what has the cursor: an excerpt (or one of its lines) opens in Review, an also-file unfolds (`open`: opens in
    /// Review), a question is asked.
    pub(super) fn read_activate(&mut self, id: &str, open: bool, tx: &mut Tx) {
        let Some(v) = self.changes.get(id).filter(|v| v.walk_ready()) else { return };
        // The next view opens an also-file in Review (its page has no place to unfold it).
        let next = v.next.on;
        match v.read_cursor() {
            Some(Stop::Excerpt(i) | Stop::Line(i, _)) => self.read_open_excerpt(id, i, tx),
            Some(Stop::Also(j)) if open || next => self.read_open_also(id, j, tx),
            Some(Stop::Also(j)) => self.read_toggle_also(id, j, tx),
            Some(Stop::Question(q)) if !open => self.read_ask(id, Some(q), tx),
            Some(Stop::Question(_)) => {}
            // Nothing has the cursor: the step's first excerpt, or the first file of the rest, in Review (what "Open in Review" does in the player).
            None => {
                let now = tx.clock();
                let Some(v) = self.changes.get_mut(id) else { return };
                let closing = v.walk.closing;
                match if closing { v.open_rest_in_review(now, tx) } else { v.open_in_review(now, tx) } {
                    Ok(()) => self.change_remember(tx),
                    Err(message) => self.toast(if closing { "The rest" } else { "Step" }, message, true, None),
                }
                self.speech_sync(tx);
            }
        }
    }

    /// Pressing an excerpt's header: that excerpt in Review.
    pub fn read_open_excerpt(&mut self, id: &str, i: usize, tx: &mut Tx) {
        let now = tx.clock();
        let Some(v) = self.changes.get_mut(id) else { return };
        let n = v.walk.step;
        match v.open_excerpt_in_review(n, i, now, tx) {
            Ok(()) => self.change_remember(tx),
            Err(message) => self.toast("Step", message, true, None),
        }
        self.speech_sync(tx);
    }

    /// An also-file's row: its diff unfolds in place, or folds again.
    pub fn read_toggle_also(&mut self, id: &str, j: usize, tx: &mut Tx) {
        let Some(v) = self.changes.get_mut(id).filter(|v| v.walk_ready()) else { return };
        let page = v.read_page();
        v.read.enter(page, v.walk.epoch);
        v.read.cursor = Some(Stop::Also(j));
        if v.read.also.remove(&j) {
            v.read.visible.clear();
            return;
        }
        let path = v.steps().get(v.walk.step).and_then(|s| s.also.get(j)).map(|a| a.path.clone()).unwrap_or_default();
        match v.also_file(j) {
            Some(f) => {
                // The rows of a folded file are its header's alone: opening it in place opens it in Review too (the fold is the file's, one for both).
                if v.diff.collapsed(f) {
                    v.diff.set_collapsed(f, false);
                    v.rebuild_rows();
                }
                v.read.also.insert(j);
            }
            None => {
                self.toast("Step", format!("{path} is not in this diff."), true, None);
            }
        }
        let _ = tx;
    }

    /// An also-file's header in Review.
    pub fn read_open_also(&mut self, id: &str, j: usize, tx: &mut Tx) {
        let now = tx.clock();
        let Some(v) = self.changes.get_mut(id) else { return };
        let path = v.steps().get(v.walk.step).and_then(|s| s.also.get(j)).map(|a| a.path.clone()).unwrap_or_default();
        let went = v.also_file(j).is_some_and(|f| v.open_file_in_review(f, now, tx));
        if went {
            self.change_remember(tx);
        } else {
            self.toast("Step", format!("{path} is not in this diff."), true, None);
        }
    }

    /// A press on a question (`Some`), or on "Ask about this step" (`None`): the question goes to the space's agent by the one rule that asking about
    /// lines has too (`ask_the_agent`, `requests::ask`): it is the person's own press, so it does not need "Tell the agent", and it is typed into the
    /// agent's terminal (the person picks where there are several) with the same cleaning, Enter only where "Press Enter after it" is on and never for
    /// no question, else it is put on the clipboard. Never starts a generation.
    pub fn read_ask(&mut self, id: &str, question: Option<usize>, tx: &mut Tx) {
        let Some(v) = self.changes.get(id).filter(|v| v.walk_ready() && !v.walk.closing) else { return };
        let n = v.walk.step;
        let Some(reference) = v.read_reference(n) else { return };
        let words = question.and_then(|q| v.steps().get(n).and_then(|s| s.questions.get(q))).cloned().unwrap_or_default();
        let text = question_text(&reference, &words);
        self.ask_the_agent(id, text, !tell::clean(&words, 160).is_empty(), tx);
    }

    /// "Finish review": Review, with the closing summary over it.
    pub fn read_finish(&mut self, tx: &mut Tx) {
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        self.change_mode(Mode::Review, tx);
        self.change_act(Act::OpenSummary, tx);
        let _ = id;
    }

    /// The pointer is on a note or on the line it is about (`Some(letter)`), or has left.
    pub fn read_hot(&mut self, letter: Option<char>) {
        if let Some(v) = self.change_front().map(str::to_owned).and_then(|id| self.changes.get_mut(&id)) {
            v.read.hot = letter;
        }
    }

    /// A press on a line of an excerpt, or on a question, an also-file or a header: the cursor goes there.
    pub fn read_cursor_to(&mut self, stop: Stop) {
        if let Some(v) = self.change_front().map(str::to_owned).and_then(|id| self.changes.get_mut(&id)) {
            let page = v.read_page();
            v.read.enter(page, v.walk.epoch);
            v.read.cursor = Some(stop);
            v.read.hot = v.steps().get(v.walk.step).and_then(|s| letter_of(s, stop));
        }
    }

    /// An unfolded also-file's row came into view or left it.
    pub fn read_row_visible(&mut self, row: usize, visible: bool) {
        if let Some(v) = self.change_front().map(str::to_owned).and_then(|id| self.changes.get_mut(&id)) {
            if visible {
                v.read.visible.insert(row);
            } else {
                v.read.visible.remove(&row);
            }
        }
    }

    /// `c` on a focused line: the composer opens under it (Review's own, in the same store of notes), the note shows in Review too. Says why when
    /// there is no line to write on.
    pub(super) fn read_note(&mut self, id: &str, tx: &mut Tx) {
        let Some(v) = self.changes.get_mut(id).filter(|v| v.walk_ready()) else { return };
        let Some(Stop::Line(i, k)) = v.read_cursor() else {
            return self.toast("Notes", "Move to a line of an excerpt (the arrows) to write a note on it.", false, None);
        };
        let Some(e) = v.steps().get(v.walk.step).and_then(|s| s.excerpt_at(i)) else { return };
        let line = e.line_start + k;
        let Some((f, h)) = v.excerpt_place(&e) else {
            return self.toast("Notes", "This excerpt is not in this diff, so a note cannot be written on it.", false, None);
        };
        let target = super::note::Target::Lines { f, h, start: line, end: line };
        let existing = super::index_hunk(&v.index, &v.file_map, f as usize, h as usize).and_then(|(_, hunk)| v.notes.find(hunk, super::notes::Scope::Lines { start: line, end: line }));
        let seed = v.compose_open(target, existing);
        tx.scroll_into_view(READ_COMPOSE);
        self.change_note_edit = rune::TextEdit::new(seed);
        self.change_note_edit.focused = true;
        tx.focus(super::view::COMPOSE_INPUT, false);
    }

    /// `d d` on a focused line: the note written on it is deleted (the same notes as Review's, one that was written in a commit's view is not
    /// deleted from here). Says why when there is nothing to delete.
    pub(super) fn read_note_delete(&mut self, id: &str, tx: &mut Tx) {
        let now = tx.clock();
        let Some(v) = self.changes.get_mut(id).filter(|v| v.walk_ready()) else { return };
        let Some(Stop::Line(i, k)) = v.read_cursor() else {
            return self.toast("Notes", "Move to a line of an excerpt (the arrows) with a note on it to delete the note.", false, None);
        };
        let Some(e) = v.steps().get(v.walk.step).and_then(|s| s.excerpt_at(i)) else { return };
        let line = e.line_start + k;
        let Some((f, h)) = v.excerpt_place(&e) else { return };
        let found = super::index_hunk(&v.index, &v.file_map, f as usize, h as usize).and_then(|(_, hunk)| v.notes.find(hunk, super::notes::Scope::Lines { start: line, end: line }));
        let Some(n) = found else { return self.toast("Notes", "No note under the cursor to delete.", false, None) };
        if let Some((sha, _)) = v.notes.foreign_of(n) {
            return self.toast("Notes", format!("Written in commit {}: delete it there.", super::commits::short(&sha)), false, None);
        }
        v.note_delete(n, now);
    }
}

/// The key of the composer in the page.
pub const READ_COMPOSE: &str = "read-compose";

impl ChangeView {
    /// Counts the changed lines of excerpt `i` of step `n` as seen, through the walkthrough (`via.walkthrough`). True when coverage changed.
    pub fn mark_excerpt(&mut self, n: usize, i: usize, now: f64) -> bool {
        let Some(excerpt) = self.steps().get(n).and_then(|s| s.excerpt_at(i)).filter(|e| !e.stale).map(|e| (e.hunk_id.to_owned(), e.line_start, e.line_end)) else { return false };
        let Some(index) = self.index.as_ref() else { return false };
        let Some((file, hunk)) = index.files.iter().find_map(|f| f.hunks.iter().find(|h| h.id == excerpt.0).map(|h| (f, h))) else { return false };
        let probe = ExcerptRef { hunk_id: &excerpt.0, hunk_ref: "", path: "", line_start: excerpt.1, line_end: excerpt.2, excerpt: "", caption: "", notes: &[], stale: false };
        let Some((from, to)) = super::steps::span(&probe, hunk.lines.len()) else { return false };
        let lines: Vec<u32> = (from..=to).collect();
        self.cover.mark_walkthrough(index, file, hunk, &lines, now)
    }
}
