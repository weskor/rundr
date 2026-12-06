//! The Board page of the main window: every task of the board and who holds it, read-only. The board is a queue of tasks the person hands to agents (`docs/board.md`); the engine keeps it and
//! writes `board/snapshot.json` (every task) and `board/places.json` (where each claimed task works: the diff against `main` and the tasks that touch the same files) in its folder. The window reads both
//! with the rest of the engine's files, on a worker (`rundr_automations::client`), and this page shows what it last read: it asks nothing of the engine and changes no task.
//!
//! The tasks are grouped under quiet headers by what matters to the person ([`groups`]): **Needs you** (held), **Working** (claimed), **Ready**, **Waiting** (and for what), **Finished** (folded). A row is
//! one task ([`list`]); the selected row's facts are the detail ([`detail`]), at the list's end while the page is wide and in place of it when it is not (`rundr_ui::page::split`). Whether the page is in front is one
//! machine ([`mode`]). The page keeps no clock of its own: the words that move with the time (the ages, and the leases while the engine runs) are looked at in the window's
//! one-second poll and the page is drawn again when one reads differently ([`words::next_change`]: a minute at most). What the lines are made of is kept by the board's revision and the fold ([`lines`]).
//!
//! The window implements [`BoardHost`] and calls [`register`] once; nothing here names its state.

#![forbid(unsafe_code)]

use std::sync::{Arc, Mutex};

use rundr_automations::boardfiles::BoardFiles;
use rundr_automations::client::Client;
use rundr_automations::engine::live::EngineState;
use rundr_board::{Ms, TaskRow};
use rundr_ui::window::Commands;
use rune::{Color, El, Key, KeyEvent, Mods, Tx};

mod poses;
pub mod detail;
pub mod fixtures;
pub mod groups;
pub mod list;
pub mod lines;
pub mod mode;
pub mod who;
pub mod scenes;
pub mod view;
pub mod words;

#[cfg(test)]
mod groups_tests;
#[cfg(test)]
mod mode_tests;

use lines::Lines;

/// What the page asks of the window: the engine's client (its state and the two files it read), the page's state, which space a terminal is in, the clock, and the window's own commands
/// (`agent.focus`, `automations.start_engine`: [`Commands::run`]).
pub trait BoardHost: Commands + 'static {
    /// The page's state, which the window owns.
    fn board(&self) -> &Page;

    /// The page's state to change; none before the window has opened the engine's client, which the state lives with.
    fn board_mut(&mut self) -> Option<&mut Page>;

    /// The engine as the window has it, once the window opened it: its state, and the snapshot and places it last read ([`Client::board`]).
    fn engine(&self) -> Option<&Client>;

    /// The window's clock in ms (a scene pins it, so the times read the same in every render).
    fn now_ms(&self) -> Ms;

    /// Where the terminal at `address` is: its space's name and what its agent is doing, as the sidebar's row names it ([`Seat`]); none when it is in no space (gone).
    fn terminal_seat(&self, address: &str) -> Option<Seat>;

    /// The logo of the program a profile names (`claude`), at `size` in `color`, where rundr has one (not an agent's state: that is `rundr_ui::agent_mark`).
    fn program_mark(&self, profile: &str, size: f32, color: Color) -> Option<El>;

    /// The other pages (Settings, Automations) leave when this page opens: one page is in front, and the window says which are shut in one place.
    fn leave_other_pages(&mut self);
}

/// Where an agent's terminal is, as the window names it.
pub struct Seat {
    /// The name of the space it is in.
    pub space: String,
    /// What the agent in it is doing (`rundr_core::titles::terminal_label`): its title, else its tab, else its program.
    pub label: String,
    /// The program the terminal runs now, as the core's live record says it ("Claude Code"); none when the terminal is not live or runs on another machine. An address is reused after a core restart, so
    /// what a terminal says of itself is the actor's only when this is the actor's program.
    pub program: Option<String>,
    /// When the core created the terminal (its live record's `created_ms`), on the board's clock; none where the record has none. A terminal created after what an actor wrote or claimed is not the one that did: the
    /// address is another session's.
    pub created: Option<rundr_board::Ms>,
    /// Whether the terminal is in a space of another machine: an actor's address is its own machine's, so the terminal found at it there is not the actor's.
    pub remote: bool,
}

/// What the page keeps.
pub struct Page {
    pub mode: mode::State,
    /// The task the keys are on (its id); a task that is gone or hidden is replaced by the first one shown ([`selection`]).
    pub selected: Option<String>,
    /// The Finished group is open.
    pub finished_open: bool,
    /// When the words that move with the clock next read differently (ms on the page's clock, [`words::next_change`]); 0 until the first look.
    pub next_words: Ms,
    /// The lines of the list for the board and the fold they were made from ([`lines`]).
    cache: Mutex<Option<Cached>>,
}

struct Cached {
    board: u64,
    finished_open: bool,
    lines: Arc<Lines>,
}

impl Page {
    pub const fn closed() -> Page {
        Page { mode: mode::State::Closed, selected: None, finished_open: false, next_words: 0, cache: Mutex::new(None) }
    }

    pub fn is_open(&self) -> bool {
        self.mode != mode::State::Closed
    }

    /// The detail of the selected task is what a one-column page shows (a wide page shows it beside the list whatever this says).
    pub fn shows_detail(&self) -> bool {
        self.mode == mode::State::Detail
    }
}

impl Default for Page {
    fn default() -> Self {
        Page::closed()
    }
}

/// What a scene may arrange of the window beyond the host: the engine's files as if the engine had written them (and the engine not running, where `engine_down`), and the page in front.
pub trait BoardScenes: BoardHost + rundr_kernel::host::SceneHost {
    fn scene_board(&mut self, files: BoardFiles, engine_down: bool);
}

/// The tasks as last read (none before the engine wrote a snapshot).
pub fn tasks(s: &dyn BoardHost) -> &[TaskRow] {
    s.engine().and_then(|e| e.board().snapshot.as_deref()).map_or(&[], |snapshot| snapshot.tasks.as_slice())
}

/// The places of the tasks that are claimed, as last read.
pub fn places(s: &dyn BoardHost) -> Option<&rundr_board::Places> {
    s.engine()?.board().places.as_deref()
}

/// Whether anything is looking after the leases: the engine runs. While it does not, no lease has "time left": nothing extends it or ends it, and the page says what the board was.
pub fn watching(s: &dyn BoardHost) -> bool {
    s.engine().is_some_and(|e| matches!(e.engine(), EngineState::Running { .. }))
}

/// What the list's version is: another number whenever the lines are another (the board was read again, the Finished group was folded or opened).
pub fn version(s: &dyn BoardHost) -> (u64, bool) {
    (s.engine().map_or(0, Client::board_revision), s.board().finished_open)
}

/// The lines of the list, made when the board or the fold changed and not again until it does.
pub fn lines(s: &dyn BoardHost) -> Arc<Lines> {
    let page = s.board();
    let (board, finished_open) = version(s);
    let mut cache = page.cache.lock().unwrap_or_else(|e| e.into_inner());
    match cache.as_ref() {
        Some(c) if c.board == board && c.finished_open == finished_open => c.lines.clone(),
        _ => {
            let lines = Arc::new(Lines::build(tasks(s), finished_open));
            *cache = Some(Cached { board, finished_open, lines: lines.clone() });
            lines
        }
    }
}

/// The task the keys are on: the one chosen if it is shown, else the first one shown.
pub fn selection(s: &dyn BoardHost) -> Option<usize> {
    lines(s).selection(s.board().selected.as_deref())
}

/// Opens the page (the footer's row, the palette). A window that has no engine client yet has nothing to show, and no other page is shut for it.
pub fn open_board(s: &mut dyn BoardHost) {
    if s.board_mut().is_none() {
        return;
    }
    s.leave_other_pages();
    if let Some(page) = s.board_mut() {
        for effect in mode::step(&mut page.mode, mode::Event::Open) {
            match effect {
                mode::Effect::Fresh => (page.selected, page.finished_open, page.next_words) = (None, false, 0),
            }
        }
    }
}

/// Back to the app.
pub fn close_board(s: &mut dyn BoardHost) {
    if let Some(page) = s.board_mut() {
        mode::step(&mut page.mode, mode::Event::Leave);
    }
}

/// Puts the keys on the task `id` and brings its row into view.
fn select(s: &mut dyn BoardHost, id: String, tx: &mut Tx) {
    tx.scroll_into_view(list::row_key(&id));
    if let Some(page) = s.board_mut() {
        page.selected = Some(id);
    }
}

/// The terminal of the task's holder, where one is claimed.
pub fn terminal_of(task: &TaskRow) -> Option<&str> {
    task.holder.as_ref().and_then(|h| h.terminal.as_deref())
}

/// Whether the task's holder has its terminal on this machine, in a space of this window, the one the claim was made from ([`who::holder_seat`]): where "Go to terminal" can go.
pub fn has_terminal(s: &dyn BoardHost, task: &TaskRow) -> bool {
    who::holder_seat(s, task).is_some()
}

/// Goes to the terminal of the task's holder when it is in a space; true when it did. The window's own command does it (it shows the space, the tab and the pane).
pub fn go_to(s: &mut dyn BoardHost, id: &str, tx: &mut Tx) -> bool {
    let Some(task) = tasks(s).iter().find(|t| t.id == id) else { return false };
    let Some(address) = terminal_of(task).filter(|_| who::holder_seat(s, task).is_some()).map(str::to_owned) else { return false };
    s.run("agent.focus", serde_json::json!({ "terminal": address }), tx);
    true
}

/// Puts the keys on the task `id` (a press on its row): its detail shows. Going to its terminal is a choice of its own: Enter, a double press, or the detail's button.
pub fn pick(s: &mut dyn BoardHost, id: &str, tx: &mut Tx) {
    tx.instant();
    if let Some(page) = s.board_mut() {
        page.selected = Some(id.to_owned());
        mode::step(&mut page.mode, mode::Event::Pick);
    }
}

/// A key while the page is open and nothing else has the keys: up and down (`j` and `k`) move the row, Enter goes to the terminal, Escape closes the page. Nothing else is taken, and Enter is not
/// taken while a control of the page that is not a row has the focus (Back, the Finished header, "Go to terminal": it is that control's key).
pub fn board_key(s: &mut dyn BoardHost, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if !s.board().is_open() || ev.mods != Mods::default() {
        return false;
    }
    let step: isize = match &ev.key {
        Key::Escape => {
            close_board(s);
            return true;
        }
        Key::Enter => {
            if tx.focused().is_some_and(|key| !key.starts_with(list::ROW_PREFIX)) {
                return false;
            }
            if let Some(i) = selection(s) {
                let id = tasks(s)[i].id.clone();
                go_to(s, &id, tx);
            }
            return true;
        }
        Key::Down => 1,
        Key::Up => -1,
        Key::Text(c) if c == "j" => 1,
        Key::Text(c) if c == "k" => -1,
        _ => return false,
    };
    let lines = lines(s);
    let at = selection(s).and_then(|i| tasks(s).get(i)).and_then(|t| lines.position.get(&t.id)).copied();
    let to = match at {
        Some(at) => at.saturating_add_signed(step).min(lines.order.len().saturating_sub(1)),
        None => 0,
    };
    if let Some(&i) = lines.order.get(to) {
        let id = tasks(s)[i].id.clone();
        select(s, id, tx);
    }
    true
}

/// The window's poll: true when a word of the page that moves with the clock reads differently now ([`words::next_change`] says when: the instant is the same on every look until it passes). Nothing is
/// asked while the page is closed.
pub fn board_tick(s: &mut dyn BoardHost) -> bool {
    if !s.board().is_open() {
        return false;
    }
    let now = s.now_ms();
    let snapshot_at = s.engine().and_then(|e| e.board().snapshot.as_ref().filter(|b| !b.tasks.is_empty()).map(|b| b.at));
    let due = now.saturating_add(words::next_change(tasks(s), now, watching(s), selection(s).map(|i| &tasks(s)[i]), snapshot_at));
    match s.board_mut() {
        Some(page) => {
            let changed = now >= page.next_words;
            page.next_words = due;
            changed
        }
        None => false,
    }
}

/// Lists the page's scenes in the window's tables.
pub fn register<H: BoardScenes>(r: &mut rundr_ui::story::Registry<H>) {
    r.poses_from(poses::POSES);
    scenes::register(r);
}
