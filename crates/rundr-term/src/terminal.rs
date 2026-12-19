//! `Terminal`: a core terminal's state as the UI sees it. Owns the libghostty-vt screen,
//! takes the program's bytes in and hands back what to send it (replies, encoded keys, mouse
//! reports, pastes), and builds the quads the compositor draws. Nothing here needs a window;
//! rune's input events arrive through plain method calls.

use crate::config::Config;
use crate::draw::{Atlas, Geometry, ImageDraw, Inst, Painter, RowInsts, Scene, Step, IMAGE};
use crate::font::FontSet;
use crate::input;
use crate::links;
use crate::paths::{self, Job, Key, Looks, Spot};
use crate::snapshot::Snapshot;
use crate::vt::{Cell, CursorShape, Found, Select, Spans, Vt};
use ghostty_sys::*;
use rune::{GesturePhase, Ime, KeyEvent, Mods, PhysicalKeyCode, WheelEvent};
use std::cell::{Cell as StdCell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use unicode_width::UnicodeWidthChar;

/// Effect marks of terminals start here; an app's own effect slots must stay below.
pub const MARK_BASE: u32 = 0x7e00_0000;

thread_local! {
    static REGISTRY: RefCell<HashMap<u32, Weak<RefCell<Inner>>>> = RefCell::new(HashMap::new());
    static NEXT_ID: StdCell<u32> = const { StdCell::new(1) };
}

/// The terminal drawn in the slot tagged `mark`, if it still exists.
pub(crate) fn lookup(mark: u32) -> Option<Terminal> {
    let id = mark.checked_sub(MARK_BASE)?;
    REGISTRY.with(|r| r.borrow().get(&id)?.upgrade()).map(|inner| Terminal { inner })
}

/// What a link under the pointer opens.
#[derive(Clone, Debug, PartialEq)]
pub enum LinkTarget {
    /// An address the system opens.
    External(links::Target),
    /// A file or folder of this computer the look at the disk found: it opens in the window's own viewer.
    Path(PathLink),
    /// Another terminal, named by an address in the text ([`Terminal::set_address_resolver`]).
    Terminal(String),
}

/// A path in the text that names a file (or, with a slash at its end, a folder) that exists: what it says on the screen is what it opens, and the place in the file it names.
#[derive(Clone, Debug, PartialEq)]
pub struct PathLink {
    /// The path as the text has it, without its place.
    pub shown: String,
    /// Where it really is, every link followed.
    pub real: PathBuf,
    /// Its path under the space's folder when it is inside it.
    pub rel: Option<String>,
    pub dir: bool,
    pub spot: Spot,
}

/// Where a terminal's paths are looked for: its own folder, then the space's (the one an outside path is judged against). A terminal on another computer has none:
/// nothing on this disk is its.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Places {
    pub cwd: Option<PathBuf>,
    pub folder: Option<PathBuf>,
}

/// What runs a look at the disk on a thread of the window's choosing, which draws the window again when it is done.
type Looker = Rc<dyn Fn(Job)>;

/// A mouse button, as a program tracking the mouse knows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Middle,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseAction {
    Press,
    Release,
    Motion,
}

/// A point in the view, in layout points from its top-left (what rune's handlers give).
pub type Point = (f32, f32);

type Resolver = Rc<dyn Fn(&str) -> Option<String>>;

/// What the find bar asks of a terminal's screen and scrollback (see [`Terminal::find`]): the matches newest first, and which is current.
struct FindState {
    needle: String,
    case_sensitive: bool,
    matches: Vec<Found>,
    current: Option<usize>,
    /// Output or a resize came since the matches were found: they are found again before they are drawn or counted.
    stale: bool,
}

/// How a find stands: how many matches there are and which one is current (0 is the newest).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FindStatus {
    pub total: usize,
    pub current: Option<usize>,
}

/// What a jump to another prompt did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptJump {
    /// The viewport moved: that prompt's row is its top.
    Moved,
    /// There is no prompt that way (the first or the last is already on screen).
    NoFurther,
    /// The shell never marked its prompts (OSC 133), or a full-screen program has the screen.
    NoMarks,
}

struct Inner {
    id: u32,
    vt: Vt,
    config: Config,
    set: Rc<FontSet>,
    scale: f32,
    geo: Geometry,
    /// The view's size in points, once laid out.
    area: Option<(f32, f32)>,
    outgoing: Vec<u8>,
    /// The grid size changed since a hook was told.
    resized: bool,
    /// How many times the grid has changed size: each is a resize the program is told of.
    grid_changes: u32,
    focused: bool,
    /// Focus changed since a hook was told.
    focus_changed: bool,
    buttons_down: usize,
    selecting: bool,
    /// The press opened a link: its release isn't the program's.
    link_click: bool,
    /// Right-clicks go to the program when it takes the mouse (Shift: the app's menu).
    right_click_to_program: bool,
    scrolled: f32,
    /// The pointer over the view, in grid pixels.
    hover: Option<(f32, f32)>,
    /// The cell whose path (if it is on one) was last handed to the looker without the link modifier held ([`Terminal::hover`]).
    warmed: Option<(u16, u16)>,
    link: Option<LinkTarget>,
    link_spans: Spans,
    /// Text an input method is still composing, drawn at the cursor.
    marked: Option<String>,
    places: Option<Places>,
    looks: Looks,
    looker: Option<Looker>,
    resolver: Option<Resolver>,
    /// Each row's quads by position, kept while the row is the same (`Rc`).
    painted: Vec<Option<(Rc<Vec<Cell>>, Rc<RowInsts>)>>,
    painted_with: (Geometry, u64),
    blink_epoch: f64,
    blink_reset: bool,
    find: Option<FindState>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        let id = self.id;
        // `try_with`: the registry is gone when the thread is shutting down.
        let _ = REGISTRY.try_with(|r| r.borrow_mut().remove(&id));
    }
}

/// A terminal's state: a cheap handle, shared by the app's model, the view that shows it and
/// the compositor that draws it. UI thread only.
#[derive(Clone)]
pub struct Terminal {
    inner: Rc<RefCell<Inner>>,
}

impl Terminal {
    /// A new 80x24 terminal; its size follows the view once laid out
    /// ([`resize_to_px`](Self::resize_to_px)), or [`resize`](Self::resize).
    pub fn new(config: Config) -> Terminal {
        let id = NEXT_ID.with(|n| n.replace(n.get() + 1));
        let set = FontSet::get(&config);
        let scale = 1.0;
        let geo = Geometry::new(&set, &config, scale);
        let mut vt = Vt::with_theme(80, 24, config.theme.clone());
        vt.option_as_alt = config.option_as_alt;
        vt.allow_clipboard_write(config.clipboard_write);
        vt.resize(80, 24, geo.cell_w, geo.cell_h);
        let inner = Rc::new(RefCell::new(Inner {
            id,
            vt,
            config,
            set,
            scale,
            geo,
            area: None,
            outgoing: Vec::new(),
            resized: false,
            grid_changes: 0,
            focused: false,
            focus_changed: false,
            buttons_down: 0,
            selecting: false,
            link_click: false,
            right_click_to_program: false,
            scrolled: 0.0,
            hover: None,
            warmed: None,
            link: None,
            link_spans: Vec::new(),
            marked: None,
            places: None,
            looks: Looks::default(),
            looker: None,
            resolver: None,
            painted: Vec::new(),
            painted_with: (geo, 0),
            blink_epoch: 0.0,
            blink_reset: false,
            find: None,
        }));
        REGISTRY.with(|r| r.borrow_mut().insert(id, Rc::downgrade(&inner)));
        Terminal { inner }
    }

    /// The tag of this terminal's effect slot.
    pub fn mark(&self) -> u32 {
        MARK_BASE + self.inner.borrow().id
    }

    /// The key of the view [`terminal_view`](crate::terminal_view) builds, for `Tx::focus`.
    pub fn key(&self) -> String {
        format!("rundr-term-{}", self.inner.borrow().id)
    }

    pub fn config(&self) -> Config {
        self.inner.borrow().config.clone()
    }

    /// Applies a changed config live: colors at once, fonts by re-laying the grid out.
    pub fn set_config(&self, config: Config) {
        let mut i = self.inner.borrow_mut();
        if i.config.theme != config.theme {
            i.vt.set_theme(config.theme.clone());
        }
        i.vt.option_as_alt = config.option_as_alt;
        i.vt.allow_clipboard_write(config.clipboard_write);
        let font = !config.same_font(&i.config) || i.config.padding != config.padding;
        i.config = config;
        if font {
            i.set = FontSet::get(&i.config);
            i.relayout();
        }
    }

    /// Feeds the program's output in. True if what's on screen changed (a title or a parked
    /// cursor needs no new frame). Replies the terminal owes the program queue in
    /// [`take_outgoing`](Self::take_outgoing).
    pub fn write(&self, bytes: &[u8]) -> bool {
        let mut i = self.inner.borrow_mut();
        let allow = i.config.clipboard_write;
        i.vt.allow_clipboard_write(allow);
        i.vt.write(bytes);
        if let Some(f) = &mut i.find {
            f.stale = true;
        }
        i.collect_replies();
        i.vt.shows_change()
    }

    /// What to send the program since the last call: replies the terminal owes it (device
    /// attributes, kitty graphics acks, size reports), keys, mouse reports, pastes and focus
    /// reports its input produced.
    pub fn take_outgoing(&self) -> Vec<u8> {
        std::mem::take(&mut self.inner.borrow_mut().outgoing)
    }

    /// The program's new title, once per change (empty: it cleared it).
    pub fn take_title(&self) -> Option<String> {
        self.inner.borrow_mut().vt.take_title()
    }

    /// Text the program asked to put on the clipboard (OSC 52): [clipboard, primary
    /// selection (Linux)].
    pub fn take_clipboard(&self) -> [Option<String>; 2] {
        self.inner.borrow_mut().vt.take_clipboard()
    }

    /// The grid size changed (by layout or [`resize`](Self::resize)) since this was last
    /// called: `Some((cols, rows))`.
    pub fn take_resize(&self) -> Option<(u16, u16)> {
        let mut i = self.inner.borrow_mut();
        std::mem::take(&mut i.resized).then_some((i.vt.cols, i.vt.rows))
    }

    /// Focus changed since this was last called: the new state.
    pub fn take_focus_change(&self) -> Option<bool> {
        let mut i = self.inner.borrow_mut();
        std::mem::take(&mut i.focus_changed).then_some(i.focused)
    }

    pub fn size(&self) -> (u16, u16) {
        let i = self.inner.borrow();
        (i.vt.cols, i.vt.rows)
    }

    /// How many times the grid has changed size since this was last called, the first fit to the
    /// view included: each one resizes the program's terminal (SIGWINCH). A pane whose frame
    /// animates must add only one.
    pub fn take_grid_changes(&self) -> u32 {
        std::mem::take(&mut self.inner.borrow_mut().grid_changes)
    }

    /// Whether the view has said how big it is (layout, or the first frame's slot): before that
    /// the grid is only the default size, not the pane's.
    pub fn is_fitted(&self) -> bool {
        self.inner.borrow().area.is_some()
    }

    /// The cell size in device pixels, at the scale the view was last laid out.
    pub fn cell_px(&self) -> (u32, u32) {
        let g = self.inner.borrow().geo;
        (g.cell_w, g.cell_h)
    }

    /// Sets the grid size directly (headless; a core that sizes the terminal itself).
    pub fn resize(&self, cols: u16, rows: u16) {
        let mut i = self.inner.borrow_mut();
        i.apply_size(cols.max(2), rows.max(1));
    }

    /// The view is `width` x `height` device pixels at `scale` device pixels per point: fits
    /// the grid to it. `Some((cols, rows))` when the size changed.
    pub fn resize_to_px(&self, width: u32, height: u32, scale: f32) -> Option<(u16, u16)> {
        let mut i = self.inner.borrow_mut();
        i.set_scale(scale);
        i.area = Some((width as f32 / i.scale, height as f32 / i.scale));
        let before = (i.vt.cols, i.vt.rows);
        i.relayout();
        let after = (i.vt.cols, i.vt.rows);
        (before != after).then_some(after)
    }

    /// The scale the view is laid out at (device pixels per point, as the view passes it):
    /// the grid is fitted to it. A different scale at draw time is a flight's (see
    /// [`Terminal::view_scale`]), never a reason to refit.
    pub(crate) fn set_view_scale(&self, scale: f32) {
        let mut i = self.inner.borrow_mut();
        if (i.scale - scale).abs() > f32::EPSILON && scale > 0.0 {
            i.set_scale(scale);
            i.relayout();
        }
    }

    /// The scale the grid is laid out at. The compositor draws at another one only in a
    /// shared-element flight, and scales what it draws by the ratio.
    pub(crate) fn view_scale(&self) -> f32 {
        self.inner.borrow().scale
    }

    /// The compositor knows the slot's size before layout has said it (the first frame).
    pub(crate) fn fit_if_unsized(&self, width: u32, height: u32) {
        let mut i = self.inner.borrow_mut();
        if i.area.is_none() {
            i.area = Some((width as f32 / i.scale, height as f32 / i.scale));
            i.relayout();
        }
    }

    pub fn scroll_viewport(&self, delta: isize) {
        self.inner.borrow_mut().vt.scroll_viewport(delta);
    }

    pub fn scroll_to_bottom(&self) {
        self.inner.borrow_mut().vt.scroll_to_bottom();
    }

    pub fn selection_text(&self) -> Option<String> {
        self.inner.borrow().vt.selection_text()
    }

    pub fn clear_selection(&self) {
        self.inner.borrow_mut().vt.clear_selection();
    }

    // ---- find in the terminal -----------------------------------------------------------------------------------------------------------

    /// Finds `needle` in the screen and the scrollback ([`Vt::search`]: libghostty's own search; ASCII letters match without
    /// case unless `case_sensitive`), highlights every match when drawn, and makes the newest the current one, scrolled into view. An
    /// empty needle ends the find. Only text this client already has is read: a long-lived terminal's too.
    pub fn find(&self, needle: &str, case_sensitive: bool) -> FindStatus {
        let mut i = self.inner.borrow_mut();
        if needle.is_empty() {
            i.find = None;
            return FindStatus::default();
        }
        let matches = i.vt.search(needle, case_sensitive);
        let current = (!matches.is_empty()).then_some(0);
        i.find = Some(FindState { needle: needle.to_owned(), case_sensitive, matches, current, stale: false });
        i.reveal_current();
        i.find_status()
    }

    /// Makes the next match the current one, toward older output (`older`) or newer, going round at the ends, and scrolls to it.
    pub fn find_step(&self, older: bool) -> FindStatus {
        let mut i = self.inner.borrow_mut();
        i.fresh_find();
        if let Some(f) = i.find.as_mut()
            && !f.matches.is_empty()
        {
            let n = f.matches.len();
            let at = f.current.unwrap_or(0);
            f.current = Some(if older { (at + 1) % n } else { (at + n - 1) % n });
        }
        i.reveal_current();
        i.find_status()
    }

    /// Ends the find: nothing is highlighted any more.
    pub fn find_clear(&self) {
        self.inner.borrow_mut().find = None;
    }

    /// How the find stands, found again first if output has come since; none while no find is on.
    pub fn find_status(&self) -> Option<FindStatus> {
        let mut i = self.inner.borrow_mut();
        i.find.is_some().then(|| i.find_status())
    }

    /// Jumps to the previous (`delta` < 0) or next prompt, by the shell's own OSC 133 marks (libghostty keeps them on the rows):
    /// the prompt's row becomes the viewport's top. Nothing is guessed from the text: a shell that doesn't mark its prompts has none.
    pub fn jump_prompt(&self, delta: isize) -> PromptJump {
        let mut i = self.inner.borrow_mut();
        if i.vt.alt_screen() || !i.vt.has_prompt_marks() {
            return PromptJump::NoMarks;
        }
        if i.vt.scroll_prompts(delta) { PromptJump::Moved } else { PromptJump::NoFurther }
    }

    /// Whether the program asked for bracketed paste (mode 2004): what the paste guard asks.
    pub fn bracketed_paste(&self) -> bool {
        self.inner.borrow().vt.bracketed_paste()
    }

    /// Wraps pasted text the way the program asked (bracketed paste or not).
    pub fn paste_bytes(&self, text: &str) -> Vec<u8> {
        self.inner.borrow().vt.paste_bytes(text)
    }

    /// Pastes `text`: queued for the program.
    pub fn paste(&self, text: &str) {
        let mut i = self.inner.borrow_mut();
        let bytes = i.vt.paste_bytes(text);
        i.send(&bytes);
    }

    /// Types `bytes` as they are (a binding's `send:` text).
    pub fn send(&self, bytes: &[u8]) {
        self.inner.borrow_mut().send(bytes);
    }

    /// Where the terminal's paths are looked for (none: they are not looked for).
    pub fn set_places(&self, places: Option<Places>) {
        self.inner.borrow_mut().places = places;
    }

    /// What runs the look at the disk that tells whether a path in the text is a file: it gets a job to run on a thread, and when the job has run the link under the
    /// pointer is to be looked for again ([`refresh_link`](Self::refresh_link)). Without one the look runs on a thread of its own and nothing redraws.
    pub fn set_looker(&self, looker: Option<impl Fn(Job) + 'static>) {
        self.inner.borrow_mut().looker = looker.map(|l| Rc::new(l) as Looker);
    }

    /// Words in the text that name another terminal: maps one to its address.
    pub fn set_address_resolver(&self, resolver: Option<impl Fn(&str) -> Option<String> + 'static>) {
        self.inner.borrow_mut().resolver = resolver.map(|r| Rc::new(r) as Resolver);
    }

    /// Right-clicks go to the program when it tracks the mouse (and Shift isn't held).
    pub fn set_right_click_to_program(&self, on: bool) {
        self.inner.borrow_mut().right_click_to_program = on;
    }

    pub fn right_click_to_program(&self) -> bool {
        self.inner.borrow().right_click_to_program
    }

    pub fn is_focused(&self) -> bool {
        self.inner.borrow().focused
    }

    /// Tells the terminal it has (or lost) the keyboard: the cursor turns solid or hollow,
    /// and a program that asked for focus reports gets them.
    pub fn set_focused(&self, focused: bool) {
        let mut i = self.inner.borrow_mut();
        if i.focused == focused {
            return;
        }
        i.focused = focused;
        i.focus_changed = true;
        i.blink_reset = true;
        if i.vt.focus_reporting() {
            i.send(if focused { b"\x1b[I" } else { b"\x1b[O" });
        }
    }

    pub fn mouse_tracking(&self) -> bool {
        self.inner.borrow().vt.mouse_tracking()
    }

    /// The program tracks the mouse and Shift isn't held (Shift keeps the mouse for selecting).
    pub fn takes_mouse(&self, mods: Mods) -> bool {
        !mods.shift && self.inner.borrow().vt.mouse_tracking()
    }

    /// A key press: encoded for the program (queued in [`take_outgoing`](Self::take_outgoing)).
    /// Typing clears a selection and jumps to the bottom, as in herdr. False for a key a
    /// terminal has no use for.
    pub fn key_down(&self, ev: &KeyEvent, physical: Option<PhysicalKeyCode>, base: Option<char>) -> bool {
        let mut i = self.inner.borrow_mut();
        if !matches!(ev.key, rune::Key::Modifier { .. }) {
            i.vt.clear_selection();
        }
        let Some(bytes) = input::key_bytes(&mut i.vt, ev, physical, base) else { return false };
        i.send(&bytes);
        true
    }

    /// The wheel: scrolls the history, or goes to the program (as wheel buttons while it tracks
    /// the mouse, as arrow keys on the alternate screen). `at`: the pointer in the view.
    pub fn wheel(&self, e: &WheelEvent, at: Point) {
        let mut i = self.inner.borrow_mut();
        let cell_h_pt = i.geo.cell_h as f32 / i.scale;
        // A notch is 40 points to rune and three lines to a terminal; a touchpad moves points.
        let lines = if e.precise { e.dy / cell_h_pt } else { e.dy / 40.0 * 3.0 };
        let rows = i.vt.rows as f32;
        let steps = input::scroll_steps(&mut i.scrolled, if e.momentum { GesturePhase::Moved } else { e.phase }, lines, rows);
        let n = steps.unsigned_abs() as usize;
        if n == 0 {
            return;
        }
        let up = steps > 0;
        if i.vt.mouse_tracking() {
            let (x, y) = i.grid_px(at);
            let button = if up { GHOSTTY_MOUSE_BUTTON_FOUR } else { GHOSTTY_MOUSE_BUTTON_FIVE };
            let size = i.mouse_size();
            let mods = input::ghostty_mods(e.mods);
            let mut out = Vec::new();
            for _ in 0..n {
                out.extend(i.vt.encode_mouse(GHOSTTY_MOUSE_ACTION_PRESS, Some(button), mods, x, y, size, false));
            }
            i.send(&out);
        } else if i.vt.alt_screen() {
            let key = if up { GHOSTTY_KEY_ARROW_UP } else { GHOSTTY_KEY_ARROW_DOWN };
            let mut out = Vec::new();
            for _ in 0..n {
                out.extend(i.vt.encode_key(key, 0, 0, None, None));
            }
            i.send(&out);
        } else {
            i.vt.scroll_viewport(if up { -(n as isize) } else { n as isize });
        }
    }

    /// A mouse event for a program that tracks the mouse. True if it took it: not tracking,
    /// or Shift held, leaves the mouse to the app. Presses and releases are counted either way,
    /// so motion with a button held reports it.
    pub fn mouse(&self, action: MouseAction, button: Option<Button>, at: Point, mods: Mods) -> bool {
        let mut i = self.inner.borrow_mut();
        match action {
            MouseAction::Press => i.buttons_down += 1,
            MouseAction::Release => i.buttons_down = i.buttons_down.saturating_sub(1),
            MouseAction::Motion => {}
        }
        if !i.vt.mouse_tracking() || mods.shift {
            return false;
        }
        let b = button.map(|b| match b {
            Button::Left => GHOSTTY_MOUSE_BUTTON_LEFT,
            Button::Middle => GHOSTTY_MOUSE_BUTTON_MIDDLE,
            Button::Right => GHOSTTY_MOUSE_BUTTON_RIGHT,
        });
        let action = match action {
            MouseAction::Press => GHOSTTY_MOUSE_ACTION_PRESS,
            MouseAction::Release => GHOSTTY_MOUSE_ACTION_RELEASE,
            MouseAction::Motion => GHOSTTY_MOUSE_ACTION_MOTION,
        };
        let (x, y) = i.grid_px(at);
        let size = i.mouse_size();
        let any = i.buttons_down > 0;
        let bytes = i.vt.encode_mouse(action, b, input::ghostty_mods(mods), x, y, size, any);
        i.send(&bytes);
        true
    }

    /// How many mouse buttons are down (presses and releases seen by [`mouse`](Self::mouse)).
    pub fn buttons_down(&self) -> usize {
        self.inner.borrow().buttons_down
    }

    /// One step of a selection with the mouse (when the program doesn't take it).
    pub fn select(&self, step: Select, at: Point) {
        let mut i = self.inner.borrow_mut();
        let (x, y) = i.grid_px(at);
        let (cw, ch) = (i.geo.cell_w as f32, i.geo.cell_h as f32);
        let (col, row) = ((x / cw) as u16, (y / ch) as u16);
        let height = ch * i.vt.rows as f32;
        i.vt.select(step, col, row, x, y, cw, height);
        i.selecting = !matches!(step, Select::Release);
    }

    /// A left-button selection drag is in progress.
    pub fn selecting(&self) -> bool {
        self.inner.borrow().selecting
    }

    /// The link at `at` and where it shows.
    pub fn link_at(&self, at: Point) -> Option<(LinkTarget, Spans)> {
        let i = self.inner.borrow();
        let (x, y) = i.grid_px(at);
        i.link_at_px(x, y).map(|(target, spans, _)| (target, spans))
    }

    /// The link at `at` and, for one the program marked (OSC 8), the text its cells show: what a confirmation compares with its target.
    pub fn link_with_text_at(&self, at: Point) -> Option<(LinkTarget, Option<String>)> {
        let i = self.inner.borrow();
        let (x, y) = i.grid_px(at);
        i.link_at_px(x, y).map(|(target, _, shown)| (target, shown))
    }

    /// The pointer is at `at` (None: it left), with the link modifier held or not: finds the
    /// link under it. True if what is underlined changed.
    pub fn hover(&self, at: Option<Point>, link_modifier: bool) -> bool {
        let mut i = self.inner.borrow_mut();
        i.hover = at.map(|p| i.grid_px(p));
        // Without the modifier nothing is underlined, but the path under the pointer is looked at all the same (a worker's look, never waited for): a right press on it
        // finds the answer in, and its menu has the rows of a file.
        match (i.hover, link_modifier) {
            (Some((x, y)), false) => i.warm_path(x, y),
            (None, _) => i.warmed = None,
            _ => {}
        }
        let found = match (i.hover, link_modifier) {
            (Some((x, y)), true) => i.link_at_px(x, y),
            _ => None,
        };
        let (link, spans) = found.map(|(link, spans, _)| (link, spans)).unzip();
        let changed = i.link != link || i.link_spans != spans.clone().unwrap_or_default();
        i.link = link;
        i.link_spans = spans.unwrap_or_default();
        changed
    }

    /// The link modifier was pressed or let go with the pointer still. True if what is
    /// underlined changed.
    pub fn refresh_link(&self, link_modifier: bool) -> bool {
        let mut i = self.inner.borrow_mut();
        let found = match (i.hover, link_modifier) {
            (Some((x, y)), true) => i.link_at_px(x, y),
            _ => None,
        };
        let (link, spans) = found.map(|(link, spans, _)| (link, spans)).unzip();
        let changed = i.link != link || i.link_spans != spans.clone().unwrap_or_default();
        i.link = link;
        i.link_spans = spans.unwrap_or_default();
        changed
    }

    /// The link under the pointer while the link modifier is held ([`hover`](Self::hover)).
    pub fn hovered_link(&self) -> Option<LinkTarget> {
        self.inner.borrow().link.clone()
    }

    /// The pointer is over the view.
    pub fn is_hovered(&self) -> bool {
        self.inner.borrow().hover.is_some()
    }

    pub(crate) fn set_link_click(&self, on: bool) -> bool {
        std::mem::replace(&mut self.inner.borrow_mut().link_click, on)
    }

    /// Input method events: text composing at the cursor, and what it finished. True if taken.
    pub fn ime(&self, ev: &Ime) -> bool {
        let mut i = self.inner.borrow_mut();
        match ev {
            Ime::Preedit(text, ..) => i.marked = (!text.is_empty()).then(|| text.clone()),
            Ime::Commit(text) => {
                i.marked = None;
                i.vt.clear_selection();
                i.send(text.as_bytes());
            }
            // A terminal has no text of its own to take back for reconversion (`Select`), and nothing to say to the program about the
            // input method turning on or off.
            Ime::Select(_) | Ime::Enabled | Ime::Disabled => return false,
        }
        true
    }

    /// The text an input method is composing, if any.
    pub fn marked_text(&self) -> Option<String> {
        self.inner.borrow().marked.clone()
    }

    /// What the view's input-method anchor is built from: the cursor's cell while the terminal has the keyboard and the cursor is in view. A handler that does not commit must leave
    /// this as it found it (`terminal_view` draws the anchor from it, and its presence is what turns the input method on).
    pub fn ime_anchor(&self) -> Option<[f32; 4]> {
        if self.inner.borrow().focused { self.cursor_rect() } else { None }
    }

    /// The cursor's cell in the view's own points `[x, y, w, h]`: where an input method puts
    /// its candidate window.
    pub fn cursor_rect(&self) -> Option<[f32; 4]> {
        let mut i = self.inner.borrow_mut();
        let (col, row) = i.vt.cursor_cell()?;
        let (pad_x, pad_y) = i.pad_px();
        let (cw, ch) = (i.geo.cell_w as f32, i.geo.cell_h as f32);
        let s = i.scale;
        Some([(pad_x + col as f32 * cw) / s, (pad_y + row as f32 * ch) / s, cw / s, ch / s])
    }

    /// Kitty image pixels as RGBA, for the compositor.
    pub(crate) fn image_pixels(&self, image: u32, source: [u32; 4]) -> Option<(u32, u32, Vec<u8>)> {
        self.inner.borrow().vt.image_rgba(image, source)
    }

    /// The compositor's frame of this terminal: the quads, and whether it wants another frame
    /// soon (a blinking cursor).
    pub(crate) fn scene(&self, atlas: &mut dyn Atlas, slot: (f32, f32), t: f64) -> (Scene, bool) {
        self.inner.borrow_mut().scene(atlas, slot, t)
    }

    /// What the terminal shows now as plain data ([`Snapshot`]): its text rows (and the same with faint cells blank), whether it is on the alternate screen, asked for bracketed paste, where
    /// the cursor is and whether the viewport is scrolled back. Read-only.
    pub fn snapshot(&self) -> Snapshot {
        self.inner.borrow_mut().vt.snapshot()
    }

    /// What the terminal shows, as text rows (for tests and tooling).
    pub fn screen_text(&self) -> Vec<String> {
        let mut i = self.inner.borrow_mut();
        let line = |row: &[Cell]| {
            let mut out = String::new();
            let mut skip = false;
            for c in row {
                // The tail of a wide character has no text of its own.
                if std::mem::take(&mut skip) {
                    continue;
                }
                skip = c.wide;
                out.push_str(if c.text.is_empty() { " " } else { &c.text });
            }
            out.trim_end().to_owned()
        };
        i.vt.frame().rows.iter().map(|r| line(r)).collect()
    }
}

impl Inner {
    /// The find, found again when output or a resize has come since (the current match stays where it was by its cell).
    fn fresh_find(&mut self) {
        let Some(f) = self.find.as_mut().filter(|f| f.stale) else { return };
        let (needle, case) = (f.needle.clone(), f.case_sensitive);
        let anchor = f.current.and_then(|c| f.matches.get(c).copied());
        let matches = self.vt.search(&needle, case);
        if let Some(f) = self.find.as_mut() {
            f.current = match anchor {
                _ if matches.is_empty() => None,
                Some(a) => Some(matches.iter().position(|m| *m == a).unwrap_or_else(|| f.current.unwrap_or(0).min(matches.len() - 1))),
                None => Some(0),
            };
            f.matches = matches;
            f.stale = false;
        }
    }

    fn find_status(&mut self) -> FindStatus {
        self.fresh_find();
        self.find.as_ref().map_or_else(FindStatus::default, |f| FindStatus { total: f.matches.len(), current: f.current })
    }

    /// Scrolls so the current match shows, when it doesn't: a third of the way down the viewport.
    fn reveal_current(&mut self) {
        let Some(m) = self.find.as_ref().and_then(|f| f.current.and_then(|c| f.matches.get(c).copied())) else { return };
        let (Some(top), rows) = (self.vt.viewport_top(), self.vt.rows as u32) else { return };
        if m.start.0 < top || m.end.0 >= top + rows {
            self.vt.scroll_to_row(m.start.0.saturating_sub(rows / 3));
        }
    }

    /// Where the matches show in the viewport: (viewport row, first column, last column, is the current one).
    fn find_rects(&mut self) -> Vec<(u16, u16, u16, bool)> {
        self.fresh_find();
        let Some(f) = &self.find else { return Vec::new() };
        let (Some(top), rows, cols) = (self.vt.viewport_top(), self.vt.rows as u32, self.vt.cols) else { return Vec::new() };
        let mut out = Vec::new();
        for (n, m) in f.matches.iter().enumerate() {
            if m.end.0 < top || m.start.0 >= top + rows {
                continue;
            }
            for y in m.start.0.max(top)..=m.end.0.min(top + rows - 1) {
                let first = if y == m.start.0 { m.start.1 } else { 0 };
                let last = if y == m.end.0 { m.end.1 } else { cols.saturating_sub(1) };
                out.push(((y - top) as u16, first, last, f.current == Some(n)));
            }
        }
        out
    }

    fn send(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        // Typing shows at once, and a blinking cursor starts solid.
        self.vt.scroll_to_bottom();
        self.blink_reset = true;
        self.outgoing.extend_from_slice(bytes);
    }

    fn collect_replies(&mut self) {
        let replies = self.vt.take_replies();
        self.outgoing.extend_from_slice(&replies);
    }

    fn pad_px(&self) -> (f32, f32) {
        ((self.config.padding[0] * self.scale).round(), (self.config.padding[1] * self.scale).round())
    }

    /// A point in the view as pixels from the grid's top-left.
    fn grid_px(&self, (x, y): Point) -> (f32, f32) {
        let (pad_x, pad_y) = self.pad_px();
        ((x * self.scale - pad_x).max(0.0), (y * self.scale - pad_y).max(0.0))
    }

    /// (columns, rows, cell width, cell height) for mouse reports.
    fn mouse_size(&self) -> (u32, u32, f32, f32) {
        (self.vt.cols as u32, self.vt.rows as u32, self.geo.cell_w as f32, self.geo.cell_h as f32)
    }

    fn set_scale(&mut self, scale: f32) {
        let scale = if scale > 0.0 { scale } else { 1.0 };
        if (self.scale - scale).abs() > f32::EPSILON {
            self.scale = scale;
        }
    }

    /// Cell geometry and grid size from the font, scale and view size.
    fn relayout(&mut self) {
        self.geo = Geometry::new(&self.set, &self.config, self.scale);
        let (cols, rows) = match self.area {
            Some((w, h)) => {
                let (pad_x, pad_y) = self.pad_px();
                let (w, h) = ((w * self.scale).round(), (h * self.scale).round());
                let cols = ((w - 2.0 * pad_x) / self.geo.cell_w as f32).floor().max(2.0) as u16;
                let rows = ((h - 2.0 * pad_y) / self.geo.cell_h as f32).floor().max(1.0) as u16;
                (cols, rows)
            }
            None => (self.vt.cols, self.vt.rows),
        };
        self.apply_size(cols, rows);
    }

    fn apply_size(&mut self, cols: u16, rows: u16) {
        let changed = (cols, rows) != (self.vt.cols, self.vt.rows);
        self.vt.resize(cols, rows, self.geo.cell_w, self.geo.cell_h);
        if changed {
            if let Some(f) = &mut self.find {
                f.stale = true;
            }
            self.resized = true;
            self.grid_changes += 1;
            // A program that asked (mode 2048) waits for this report.
            self.collect_replies();
        }
    }

    fn link_at_px(&self, x: f32, y: f32) -> Option<(LinkTarget, Spans, Option<String>)> {
        let (cw, ch) = (self.geo.cell_w as f32, self.geo.cell_h as f32);
        let (col, row) = (x / cw, y / ch);
        let mut target = None;
        let hit = self.vt.link_at(col as u16, row as u16, |text, at| {
            if let Some(range) = links::find(text, at)
                && let Some(link) = links::url(&text[range.clone()])
            {
                target = Some(self.routed(link));
                return Some(range);
            }
            if let Some((range, link)) = self.path_at(text, at) {
                target = Some(LinkTarget::Path(link));
                return Some(range);
            }
            let range = links::word(text, at)?;
            let address = self.resolver.as_ref()?(&text[range.clone()])?;
            target = Some(LinkTarget::Terminal(address));
            Some(range)
        })?;
        // OSC 8 links bypass text detection.
        let target = target.or_else(|| links::url(&hit.target).map(|link| self.routed(link)))?;
        Some((target, hit.spans, hit.shown))
    }

    /// Hands the path under the pixel to the looker (once per cell), so that its look is under way before anything asks for the link.
    fn warm_path(&mut self, x: f32, y: f32) {
        let (col, row) = ((x / self.geo.cell_w as f32) as u16, (y / self.geo.cell_h as f32) as u16);
        if self.warmed.replace((col, row)) == Some((col, row)) {
            return;
        }
        self.vt.link_at(col, row, |text, at| {
            self.path_at(text, at);
            None
        });
    }

    /// What an address found in the text or marked by the program opens: a `file:` URL is the path it names, looked for like a path in the text (so it opens in rundr's
    /// own viewer, never the system's); one a look has not found (another computer's terminal, a file that is not there, yet) stays an address that opens nothing.
    fn routed(&self, link: links::Target) -> LinkTarget {
        let links::Target::Url(url) = &link;
        let Some(path) = links::file_path(url) else { return LinkTarget::External(link) };
        let dir = path.len() > 1 && path.ends_with('/');
        match self.looked(vec![path.clone()], dir) {
            Some(found) => LinkTarget::Path(PathLink { shown: path, real: found.real, rel: found.rel, dir, spot: Spot::default() }),
            None => LinkTarget::External(link),
        }
    }

    /// What the disk says of the file `names` name (a folder, with `dir`), as a look has found it; a look nobody has made is handed to the looker. Touches no disk itself.
    fn looked(&self, names: Vec<String>, dir: bool) -> Option<paths::Found> {
        let places = self.places.as_ref()?;
        let key = Key { cwd: places.cwd.clone(), folder: places.folder.clone(), names, dir };
        match &self.looker {
            Some(looker) => self.looks.ask(&key, &**looker),
            None => self.looks.ask(&key, &|job| drop(std::thread::spawn(job))),
        }
    }

    /// The path under `at` of `text`, if the disk (as a look has found it) says it is a file. Looks at nothing itself: a path nobody has looked at is handed to the looker.
    fn path_at(&self, text: &str, at: usize) -> Option<(std::ops::Range<usize>, PathLink)> {
        self.places.as_ref()?;
        let mut token = paths::token(text, at)?;
        let found = self.looked(token.names.clone(), token.dir)?;
        Some((token.range, PathLink { shown: token.names.swap_remove(0), real: found.real, rel: found.rel, dir: token.dir, spot: token.spot }))
    }

    fn scene(&mut self, atlas: &mut dyn Atlas, slot: (f32, f32), t: f64) -> (Scene, bool) {
        let geo = self.geo;
        let set = self.set.clone();
        let (pad_x, pad_y) = self.pad_px();
        let frame = self.vt.frame();
        let placements = self.vt.placements();
        let opacity = (self.config.opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
        let mut scene = Scene { origin: [pad_x, pad_y], ..Default::default() };
        let mut painter = Painter { geo: &geo, set: &set, atlas };

        // Each row's quads are built once and used again while the row is the same (`Vt::frame`
        // keeps a row libghostty didn't change): an agent's spinner line rebuilds one row.
        let with = (geo, painter.atlas.generation());
        if self.painted_with != with || frame.all {
            self.painted.clear();
        }
        self.painted_with = with;
        self.painted.resize(frame.rows.len(), None);
        let mut rows: Vec<Rc<RowInsts>> = Vec::with_capacity(frame.rows.len());
        for (y, row) in frame.rows.iter().enumerate() {
            let hit = self.painted[y].as_ref().filter(|(r, _)| Rc::ptr_eq(r, row)).map(|(_, q)| q.clone());
            let quads = hit.unwrap_or_else(|| {
                let quads = Rc::new(painter.row(row, 0, y));
                self.painted[y] = Some((row.clone(), quads.clone()));
                quads
            });
            rows.push(quads);
        }

        // The view's own background (padding included), then cells a program colored.
        scene.insts.push(Inst::solid(-pad_x, -pad_y, slot.0 - pad_x, slot.1 - pad_y, frame.bg, opacity));
        for quads in &rows {
            scene.insts.extend_from_slice(&quads.bg);
        }
        // What a find matched, as a wash behind the text; the current match in its own colour.
        for (y, first, last, current) in self.find_rects() {
            let Some(row) = frame.rows.get(y as usize) else { continue };
            let wide = row.get(last as usize).is_some_and(|c| c.wide);
            let theme = &self.config.theme;
            let color = if current { theme.find_current } else { theme.find_match };
            let (x0, x1) = (first as f32 * geo.cell_w as f32, (last as f32 + 1.0 + f32::from(u8::from(wide))) * geo.cell_w as f32);
            let top = y as f32 * geo.cell_h as f32;
            scene.insts.push(Inst::solid(x0, top, x1, top + geo.cell_h as f32, color, 255));
        }
        scene.quads(0);
        let image_insts = |scene: &mut Scene, below: bool| {
            for p in placements.iter().filter(|p| (p.z < 0) == below) {
                let inst = scene.insts.len() as u32;
                scene.insts.push(Inst {
                    rect: [p.col as f32 * geo.cell_w as f32, p.row as f32 * geo.cell_h as f32, p.width as f32, p.height as f32],
                    uv: [0.0, 0.0, 1.0, 1.0],
                    color: [255; 4],
                    kind: IMAGE,
                });
                scene.images.push(ImageDraw { image: p.image, generation: p.generation, source: p.source, inst });
                scene.steps.push(Step::Image(scene.images.len() - 1));
            }
        };
        image_insts(&mut scene, true);

        let from = scene.insts.len();
        for quads in &rows {
            scene.insts.extend_from_slice(&quads.text);
        }
        let ul = geo.underline;
        for &(y, x0, x1) in &self.link_spans {
            let Some(row) = frame.rows.get(y as usize) else { continue };
            let color = row.get(x0 as usize).map_or(frame.bg, |c| c.fg);
            let (x0, x1) = (x0 as usize, (x1 as usize + 1).min(row.len()));
            let top = y as f32 * geo.cell_h as f32 + ul.0 as f32;
            scene.insts.push(Inst::solid(x0 as f32 * geo.cell_w as f32, top, x1 as f32 * geo.cell_w as f32, top + ul.1 as f32, color, 255));
        }
        scene.quads(from);
        image_insts(&mut scene, false);

        // The cursor over the text, and what an input method is composing under it.
        let from = scene.insts.len();
        let mut wants_frame = false;
        if let Some(cur) = frame.cursor {
            let blink = self.config.cursor_blink && self.focused;
            if self.blink_reset {
                self.blink_epoch = t;
                self.blink_reset = false;
            }
            wants_frame = blink;
            let shown = !blink || (((t - self.blink_epoch) * 2.0) as u64).is_multiple_of(2);
            if shown {
                let (x, y) = (cur.x as usize, cur.y as usize);
                let cell = frame.rows.get(y).and_then(|r| r.get(x));
                let span = if cell.is_some_and(|c| c.wide) { 2.0 } else { 1.0 };
                let (px, py) = (x as f32 * geo.cell_w as f32, y as f32 * geo.cell_h as f32);
                let (w, h) = (geo.cell_w as f32 * span, geo.cell_h as f32);
                let line = (self.scale * 2.0).round().max(1.0);
                let hairline = self.scale.round().max(1.0);
                let color = cur.color;
                match (self.focused, cur.shape) {
                    (true, CursorShape::Block) => {
                        scene.insts.push(Inst::solid(px, py, px + w, py + h, color, 255));
                        if let Some(cell) = cell {
                            painter.cell(&Cell { underline: false, strike: false, ..cell.clone() }, frame.bg, x, y, &mut scene.insts);
                        }
                    }
                    (true, CursorShape::Bar) => scene.insts.push(Inst::solid(px, py, px + line, py + h, color, 255)),
                    (true, CursorShape::Underline) => scene.insts.push(Inst::solid(px, py + h - line, px + w, py + h, color, 255)),
                    _ => {
                        for [x0, y0, x1, y1] in [[px, py, px + w, py + hairline], [px, py + h - hairline, px + w, py + h], [px, py, px + hairline, py + h], [px + w - hairline, py, px + w, py + h]] {
                            scene.insts.push(Inst::solid(x0, y0, x1, y1, color, 255));
                        }
                    }
                }
            }
        }
        if let (Some((cx, cy)), Some(text)) = (frame.cursor_cell, self.marked.as_ref().filter(|t| !t.is_empty())) {
            let cols = frame.rows.first().map_or(0, |r| r.len());
            let mut cells: Vec<Cell> = Vec::new();
            for c in text.chars() {
                let width = c.width().unwrap_or(1).max(1);
                if cx as usize + cells.len() + width > cols {
                    break;
                }
                cells.push(Cell { text: c.to_string(), fg: self.config.theme.fg, bg: Some(frame.bg), underline: true, wide: width == 2, ..Default::default() });
                if width == 2 {
                    cells.push(Cell { fg: self.config.theme.fg, bg: Some(frame.bg), underline: true, ..Default::default() });
                }
            }
            let quads = painter.row(&cells, cx as usize, cy as usize);
            scene.insts.extend_from_slice(&quads.bg);
            scene.insts.extend_from_slice(&quads.text);
        }
        scene.quads(from);
        (scene, wants_frame)
    }
}

impl std::fmt::Debug for Terminal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let i = self.inner.borrow();
        write!(f, "Terminal#{} {}x{}", i.id, i.vt.cols, i.vt.rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bare() -> Terminal {
        Terminal::new(Config { padding: [0.0, 0.0], ..Config::default() })
    }

    fn sized(cols: u16, rows: u16) -> Terminal {
        let t = bare();
        t.resize(cols, rows);
        t
    }

    /// The point in the middle of cell (`col`, `row`).
    fn cell_at(t: &Terminal, col: u16, row: u16) -> Point {
        cell_part(t, col, row, 0.5)
    }

    /// The point `part` (0..1) of the way across cell (`col`, `row`): a selection takes a
    /// cell once the pointer is past its middle.
    fn cell_part(t: &Terminal, col: u16, row: u16, part: f32) -> Point {
        let (cw, ch) = t.cell_px();
        ((col as f32 + part) * cw as f32, (row as f32 + 0.5) * ch as f32)
    }

    #[test]
    fn a_wide_character_that_does_not_fit_the_last_column_wraps_whole() {
        let t = sized(10, 3);
        t.write("123456789中x".as_bytes());
        assert_eq!(t.screen_text(), ["123456789", "中x", ""]);
        // Exactly fitting at the right edge stays on the row.
        let t = sized(10, 3);
        t.write("12345678中x".as_bytes());
        assert_eq!(t.screen_text(), ["12345678中", "x", ""]);
    }

    #[test]
    fn a_selection_across_wrapped_lines_copies_as_one_line() {
        let t = sized(10, 4);
        t.write(b"abcdefghijklmnopqrstuvwxyz\r\nnext line");
        t.select(Select::Press, cell_part(&t, 2, 0, 0.25));
        t.select(Select::Drag, cell_part(&t, 5, 2, 0.75));
        t.select(Select::Release, cell_part(&t, 5, 2, 0.75));
        // Wrapped rows join into one line.
        assert_eq!(t.selection_text().as_deref(), Some("cdefghijklmnopqrstuvwxyz"));
        t.clear_selection();
        assert_eq!(t.selection_text(), None);
        // Across the hard break it is a newline.
        t.select(Select::Press, cell_part(&t, 2, 2, 0.25));
        t.select(Select::Drag, cell_part(&t, 3, 3, 0.75));
        t.select(Select::Release, cell_part(&t, 3, 3, 0.75));
        assert_eq!(t.selection_text().as_deref(), Some("wxyz\nnext"));
    }

    #[test]
    fn the_wheel_scrolls_history_then_the_program_gets_it_when_it_asks() {
        let t = sized(20, 5);
        for n in 0..30 {
            t.write(format!("line {n}\r\n").as_bytes());
        }
        let bottom = t.screen_text();
        let wheel = |dy: f32| WheelEvent::new(0.0, dy).precise(false);
        // One notch (40 points) is three lines toward older output.
        t.wheel(&wheel(40.0), (1.0, 1.0));
        let up = t.screen_text();
        assert_ne!(up, bottom);
        assert_eq!(up[0], "line 23", "{up:?}");
        t.wheel(&wheel(-40.0), (1.0, 1.0));
        assert_eq!(t.screen_text(), bottom);
        assert!(t.take_outgoing().is_empty(), "a shell is sent nothing for the wheel");

        // A program tracking the mouse gets wheel buttons.
        t.write(b"\x1b[?1000h\x1b[?1006h");
        t.wheel(&wheel(40.0), cell_at(&t, 3, 2));
        let sent = String::from_utf8(t.take_outgoing()).unwrap();
        assert_eq!(sent, "\x1b[<64;4;3M".repeat(3));
        t.write(b"\x1b[?1000l");
        // The alternate screen gets arrow keys.
        t.write(b"\x1b[?1049h");
        t.wheel(&wheel(-40.0), (1.0, 1.0));
        assert_eq!(t.take_outgoing(), b"\x1b[B".repeat(3));
    }

    #[test]
    fn mouse_reports_follow_the_program_and_shift_keeps_the_mouse() {
        let t = sized(40, 10);
        let none = Mods::default();
        assert!(!t.mouse(MouseAction::Press, Some(Button::Left), cell_at(&t, 0, 0), none), "a shell doesn't track the mouse");
        t.mouse(MouseAction::Release, Some(Button::Left), cell_at(&t, 0, 0), none);
        t.write(b"\x1b[?1002h\x1b[?1006h");
        assert!(t.mouse(MouseAction::Press, Some(Button::Left), cell_at(&t, 4, 2), none));
        assert!(t.mouse(MouseAction::Motion, Some(Button::Left), cell_at(&t, 5, 2), none));
        assert!(t.mouse(MouseAction::Release, Some(Button::Left), cell_at(&t, 5, 2), none));
        assert_eq!(String::from_utf8(t.take_outgoing()).unwrap(), "\x1b[<0;5;3M\x1b[<32;6;3M\x1b[<0;6;3m");
        let shift = Mods { shift: true, ..none };
        assert!(!t.mouse(MouseAction::Press, Some(Button::Left), cell_at(&t, 4, 2), shift), "Shift selects instead");
        t.mouse(MouseAction::Release, Some(Button::Left), cell_at(&t, 4, 2), shift);
        assert!(t.take_outgoing().is_empty());
        assert_eq!(t.buttons_down(), 0);
    }

    #[test]
    fn focus_is_reported_only_when_the_program_asked() {
        let t = sized(20, 3);
        t.set_focused(true);
        assert!(t.take_outgoing().is_empty());
        assert_eq!(t.take_focus_change(), Some(true));
        t.write(b"\x1b[?1004h");
        t.set_focused(false);
        t.set_focused(false);
        t.set_focused(true);
        assert_eq!(t.take_outgoing(), b"\x1b[O\x1b[I");
    }

    #[test]
    fn paste_is_bracketed_when_the_program_asks_and_plain_otherwise() {
        let t = sized(20, 3);
        t.paste("a\r\nb\nc");
        assert_eq!(t.take_outgoing(), b"a\rb\rc");
        t.write(b"\x1b[?2004h");
        t.paste("x\ny\x1b[201~z");
        assert_eq!(t.take_outgoing(), b"\x1b[200~x\nyz\x1b[201~");
    }

    #[test]
    fn replies_the_terminal_owes_are_queued_for_the_program() {
        let t = sized(20, 3);
        t.write(b"\x1b[c");
        let reply = String::from_utf8(t.take_outgoing()).unwrap();
        assert!(reply.starts_with("\x1b[?") && reply.ends_with('c'), "{reply:?}");
        t.write(b"\x1b[6n");
        assert_eq!(t.take_outgoing(), b"\x1b[1;1R");
    }

    #[test]
    fn input_methods_compose_at_the_cursor_and_commit_text() {
        let t = sized(20, 3);
        t.write(b"ab");
        assert!(t.ime(&Ime::Preedit("ni".into(), None, Vec::new())));
        assert_eq!(t.marked_text().as_deref(), Some("ni"));
        assert!(t.take_outgoing().is_empty(), "the program sees only what's finished");
        assert!(t.ime(&Ime::Commit("\u{4f60}".into())));
        assert_eq!(t.marked_text(), None);
        assert_eq!(t.take_outgoing(), "\u{4f60}".as_bytes());
        assert!(!t.ime(&Ime::Enabled));
        assert!(!t.ime(&Ime::Select(0..1)), "reconversion has no text to select in a terminal");
    }

    #[test]
    fn a_file_url_is_a_path_when_the_disk_has_the_file_and_otherwise_an_address_that_opens_nothing() {
        let tmp = tempfile::Builder::new().prefix("rundr-term-").tempdir().unwrap();
        let real = tmp.path().canonicalize().unwrap().join("a b.command");
        std::fs::write(&real, "x").unwrap();
        let url = format!("file://{}/a%20b.command", tmp.path().canonicalize().unwrap().display());
        let t = sized(200, 3);
        t.write(format!("\x1b]8;;{url}\x07click\x1b]8;;\x07 and {url}\r\n{url}x").as_bytes());
        let (over_osc, over_text, gone) = (cell_at(&t, 1, 0), cell_at(&t, 20, 0), cell_at(&t, 3, 1));
        // No places (a terminal on another computer): an address, never a path.
        assert!(matches!(t.link_at(over_osc), Some((LinkTarget::External(_), _))));
        assert!(matches!(t.link_at(over_text), Some((LinkTarget::External(_), _))));
        t.set_places(Some(Places { cwd: Some(tmp.path().to_path_buf()), folder: None }));
        t.set_looker(Some(|job: Job| job()));
        for at in [over_osc, over_text] {
            let _ = t.link_at(at);
            let found = t.link_at(at); let Some((LinkTarget::Path(link), _)) = found else { panic!("a path at {at:?}: {found:?}") };
            assert_eq!(link.real, real);
        }
        // A file that is not there stays an address.
        let _ = t.link_at(gone);
        assert!(matches!(t.link_at(gone), Some((LinkTarget::External(_), _))));
    }

    #[test]
    fn titles_and_clipboard_writes_are_handed_over_once() {
        let t = sized(20, 3);
        t.write(b"\x1b]2;build\x07\x1b]52;c;aGk=\x07");
        assert_eq!(t.take_title().as_deref(), Some("build"));
        assert_eq!(t.take_title(), None);
        assert_eq!(t.take_clipboard(), [Some("hi".into()), None]);
        t.set_config(Config { clipboard_write: false, ..t.config() });
        t.write(b"\x1b]52;c;aGk=\x07");
        assert_eq!(t.take_clipboard(), [None, None]);
    }

    #[test]
    fn links_under_the_pointer_resolve_urls_files_and_terminals() {
        let t = sized(40, 3);
        t.write(b"see https://example.com/a and t2 here");
        let (target, spans) = t.link_at(cell_at(&t, 10, 0)).unwrap();
        assert_eq!(target, LinkTarget::External(links::Target::Url("https://example.com/a".into())));
        assert_eq!(spans, vec![(0, 4, 24)]);
        assert!(t.link_at(cell_at(&t, 1, 0)).is_none());
        assert!(t.link_at(cell_at(&t, 30, 0)).is_none(), "words name no terminal without a resolver");
        t.set_address_resolver(Some(|word: &str| (word == "t2").then(|| "t2".to_owned())));
        assert_eq!(t.link_at(cell_at(&t, 30, 0)).map(|l| l.0), Some(LinkTarget::Terminal("t2".into())));
        // Hovering with the modifier underlines it; letting go clears it.
        assert!(t.hover(Some(cell_at(&t, 10, 0)), true));
        assert!(!t.hover(Some(cell_at(&t, 11, 0)), true), "still the same link");
        assert!(t.refresh_link(false));
        assert!(t.hovered_link().is_none());
    }

    /// Thirty numbered lines on a 5-row screen, `needle` on the lines 3, 12 and 25.
    fn with_needles() -> Terminal {
        let t = sized(20, 5);
        for n in 0..30 {
            let word = if [3, 12, 25].contains(&n) { "needle" } else { "line" };
            t.write(format!("{word} {n}\r\n").as_bytes());
        }
        t
    }

    #[test]
    fn find_counts_the_matches_of_the_scrollback_and_steps_through_them_newest_first() {
        let t = with_needles();
        assert_eq!(t.find_status(), None, "no find is on until one is asked for");
        assert_eq!(t.find("needle", false), FindStatus { total: 3, current: Some(0) });
        assert!(t.screen_text().iter().any(|r| r == "needle 25"), "the newest is on screen: {:?}", t.screen_text());
        // Toward older output, and the viewport follows the match.
        assert_eq!(t.find_step(true).current, Some(1));
        assert!(t.screen_text().iter().any(|r| r == "needle 12"), "{:?}", t.screen_text());
        assert_eq!(t.find_step(true).current, Some(2));
        assert!(t.screen_text().iter().any(|r| r == "needle 3"), "{:?}", t.screen_text());
        // Past the oldest it goes round to the newest, and back from it to the oldest.
        assert_eq!(t.find_step(true).current, Some(0));
        assert!(t.screen_text().iter().any(|r| r == "needle 25"), "{:?}", t.screen_text());
        assert_eq!(t.find_step(false).current, Some(2));
        assert!(t.screen_text().iter().any(|r| r == "needle 3"), "{:?}", t.screen_text());
        t.find_clear();
        assert_eq!(t.find_status(), None);
        assert_eq!(t.find("", false), FindStatus::default(), "an empty needle finds nothing");
        assert_eq!(t.find("absent", false), FindStatus { total: 0, current: None });
        assert_eq!(t.find_step(true), FindStatus { total: 0, current: None }, "nothing to step to");
    }

    #[test]
    fn find_is_case_blind_until_the_case_toggle_and_follows_wrapped_lines() {
        let t = sized(10, 6);
        t.write(b"Foo foo FOO\r\nabcdefghijklmnop");
        assert_eq!(t.find("foo", false).total, 3);
        assert_eq!(t.find("foo", true).total, 1, "only the exact `foo`");
        assert_eq!(t.find("FOO", true).total, 1);
        assert_eq!(t.find("Foo", true).total, 1);
        // The 16 characters wrap after the tenth: a match over the break is one match.
        assert_eq!(t.find("hijkl", false).total, 1);
        assert_eq!(t.find("abcdefghijklmnop", true).total, 1);
    }

    #[test]
    fn find_is_found_again_when_output_comes() {
        let t = with_needles();
        t.find("needle", false);
        t.find_step(true);
        t.write(b"another needle\r\n");
        assert_eq!(t.find_status().map(|s| s.total), Some(4));
        assert_eq!(t.find_status().and_then(|s| s.current), Some(2), "the match that was current still is: one newer match came");
    }

    #[test]
    fn jumping_between_prompts_follows_the_shells_marks_and_stops_at_the_ends() {
        let t = sized(24, 5);
        // Six commands of four lines each, a prompt marked as OSC 133 does at the start of its line.
        for n in 1..=6 {
            t.write(format!("\x1b]133;A\x07$ cmd{n}\x1b]133;B\x07\r\n\x1b]133;C\x07out {n} a\r\nout {n} b\r\nout {n} c\r\n\x1b]133;D;0\x07").as_bytes());
        }
        t.write(b"\x1b]133;A\x07$ ");
        let top = |t: &Terminal| t.screen_text()[0].clone();
        assert_eq!(top(&t), "$ cmd6", "the screen opens on the last command's prompt");
        assert_eq!(t.jump_prompt(-1), PromptJump::Moved);
        assert_eq!(top(&t), "$ cmd5", "the previous prompt is the top row");
        assert_eq!(t.jump_prompt(-1), PromptJump::Moved);
        assert_eq!(top(&t), "$ cmd4");
        assert_eq!(t.jump_prompt(1), PromptJump::Moved);
        assert_eq!(top(&t), "$ cmd5");
        for _ in 0..8 {
            t.jump_prompt(-1);
        }
        assert_eq!(top(&t), "$ cmd1");
        assert_eq!(t.jump_prompt(-1), PromptJump::NoFurther, "the first prompt has none before it");
    }

    #[test]
    fn a_shell_that_marks_nothing_has_no_prompts_to_jump_to() {
        let t = sized(24, 5);
        for n in 0..20 {
            t.write(format!("user@host:~$ ls {n}\r\nfile\r\n").as_bytes());
        }
        let before = t.screen_text();
        assert_eq!(t.jump_prompt(-1), PromptJump::NoMarks, "a line that looks like a prompt is not a mark");
        assert_eq!(t.screen_text(), before);
    }

    #[test]
    fn an_osc_8_link_says_what_its_cells_show_beside_where_it_goes() {
        let t = sized(40, 3);
        t.write(b"\x1b]8;;https://evil.example/x\x07github.com\x1b]8;;\x07 and https://example.com/a");
        let (target, shown) = t.link_with_text_at(cell_at(&t, 3, 0)).unwrap();
        assert_eq!(target, LinkTarget::External(links::Target::Url("https://evil.example/x".into())));
        assert_eq!(shown.as_deref(), Some("github.com"));
        let (target, shown) = t.link_with_text_at(cell_at(&t, 20, 0)).unwrap();
        assert_eq!(target, LinkTarget::External(links::Target::Url("https://example.com/a".into())));
        assert_eq!(shown, None, "a link found in the text is its own text");
    }

    #[test]
    fn bracketed_paste_is_what_the_program_asked_for() {
        let t = sized(20, 3);
        assert!(!t.bracketed_paste());
        t.write(b"\x1b[?2004h");
        assert!(t.bracketed_paste());
        t.write(b"\x1b[?2004l");
        assert!(!t.bracketed_paste());
    }
}
