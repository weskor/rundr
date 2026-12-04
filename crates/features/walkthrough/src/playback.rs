//! The Walkthrough player on the window's side: what each key and press does to the one [`Walk`] a [`ChangeView`] holds, what
//! the poll does on every frame (play on, rest, move on, count a manual step's lines as seen), and the two ways between the
//! player and Review ("Open in Review", and `w` back). The state and its rules are [`rundr_change::walk`]'s; what is drawn is
//! [`super::player`]'s.
//!
//! Everything runs on the app clock (`Tx::clock`), which a headless run steps virtually, so `--at` stops inside a step at a
//! place the schedule names. While a step plays the poll asks for the next frame; it reports a change only when what is drawn
//! differs (a new word, a pixel of the scrubber, an edge on its way), so a resting player draws nothing.

use crate::prelude::*;
use crate::diagram::{self, Frame, Need, Placed};
use rundr_settings::seq::Act;
use opencode_code_view::LINE_H;
use crate::pan::Way;
use rundr_change::walk::{Arrival, Moved};
use rundr_change::Mode;
use rundr_settings::WalkLayout;
use rune::Tx;
use std::rc::Rc;
use std::time::Duration;

/// What a key or press asks of the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WalkAct {
    Toggle,
    Next,
    Previous,
    Replay,
    Faster,
    Slower,
    /// The speed button: the next speed, wrapping round.
    Speed,
    /// The mute button, `space u`: the narration is spoken or not (`settings.json`'s `speak_narration`).
    Mute,
    /// "Open in Review".
    Open,
    /// `w` in Review: back to the step that owns the hunk under the cursor.
    Owner,
    /// `j` and `k`, `ctrl-d` and `ctrl-u`: scroll the code.
    Scroll { down: bool, half: bool },
    /// `shift-h` `shift-j` `shift-k` `shift-l`: move the diagram's window over a drawing larger than its stage.
    Pan(Way),
    /// `0`: back to the step's focus.
    Recentre,
    /// `=` `-` `\`: the code panel taller, shorter, and back to auto.
    Code(CodeSize),
    /// `space p`, and the Read | Play control: the layout of Walkthrough mode (`None`: the other one).
    Layout(Option<WalkLayout>),
    /// `space m`: the Read layout's Map section opens or folds.
    Map,
    /// `space s`: the steps' dropdown (where the rail is folded into one).
    Steps,
    /// The up and down arrows: in the Read layout a step inside the list the cursor is in; in the player they scroll the code like `j` and `k`.
    Cursor { down: bool },
}

/// What `=`, `-` and `\` ask of the code panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeSize {
    /// Three rows taller.
    Grow,
    /// Three rows shorter.
    Shrink,
    /// What the layout gives it when the boundary has not been dragged.
    Auto,
}

impl WalkAct {
    /// What a `change.walk` command names.
    pub fn parse(name: &str) -> Option<WalkAct> {
        Some(match name {
            "play" => WalkAct::Toggle,
            "next" => WalkAct::Next,
            "previous" => WalkAct::Previous,
            "replay" => WalkAct::Replay,
            "faster" => WalkAct::Faster,
            "slower" => WalkAct::Slower,
            "speed" => WalkAct::Speed,
            "mute" => WalkAct::Mute,
            "open" => WalkAct::Open,
            "here" => WalkAct::Owner,
            "recentre" => WalkAct::Recentre,
            "code-grow" => WalkAct::Code(CodeSize::Grow),
            "code-shrink" => WalkAct::Code(CodeSize::Shrink),
            "code-auto" => WalkAct::Code(CodeSize::Auto),
            "layout" => WalkAct::Layout(None),
            "layout-read" => WalkAct::Layout(Some(WalkLayout::Read)),
            "layout-play" => WalkAct::Layout(Some(WalkLayout::Play)),
            "map" => WalkAct::Map,
            "steps" => WalkAct::Steps,
            "up" => WalkAct::Cursor { down: false },
            "down" => WalkAct::Cursor { down: true },
            _ => return Way::parse(name).map(WalkAct::Pan),
        })
    }

    /// What the keys of Review's grammar mean in the player (see `grammar`): `j` and `k` scroll the code, `Enter` opens the step in Review, `space s` is
    /// the steps' dropdown, `space u` mutes the narration, `space m` is the Map and `space p` the other layout. `n` and `m` are not the player's:
    /// the next match and the mark are Review's.
    pub fn of(act: Act) -> Option<WalkAct> {
        Some(match act {
            Act::Down => WalkAct::Scroll { down: true, half: false },
            Act::Up => WalkAct::Scroll { down: false, half: false },
            Act::HalfDown => WalkAct::Scroll { down: true, half: true },
            Act::HalfUp => WalkAct::Scroll { down: false, half: true },
            Act::Activate => WalkAct::Open,
            Act::Rail => WalkAct::Steps,
            Act::Mute => WalkAct::Mute,
            Act::Map => WalkAct::Map,
            Act::WalkLayout => WalkAct::Layout(None),
            _ => return None,
        })
    }
}

/// The most of a column the diagram's stage takes of its own accord, and the least it is given: past that the drawing shrinks to 0.8 and then scrolls.
const STAGE_SHARE_MAX: f32 = 0.4;
const STAGE_MIN: f32 = 120.0;
// ---- the window's side ---------------------------------------------------------------------------------------------------------

pub trait PlaybackActs: WalkHost {
    /// Whether the front view's step dwell may run: the window is active and nothing floats over the view. (The view being in front
    /// in Walkthrough mode is `walk_ready` and the poll's.)
    fn change_watching_walk(&self) -> bool {
        self.view_is_free()
    }

    /// `change.walk`: what a key or a press asks of the player.
    fn change_walk(&mut self, to: &str, tx: &mut Tx) {
        let Some(act) = WalkAct::parse(to) else { return };
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        self.walk_act(&id, act, tx.clock(), tx);
    }

    /// Runs `act` on the player of view `id` at `now`, and brings the voice to where it leaves the player.
    fn walk_act(&mut self, id: &str, act: WalkAct, now: f64, tx: &mut Tx) {
        self.walk_act_run(id, act, now, tx);
        // The player's own choreography (its figure's nodes and framing) plays; a command landed at once.
        if !self.walk_is_read() {
            rundr_ui::motion::animate(tx, rundr_ui::motion::Reason::Player);
        }
        self.speech_sync(tx);
    }

    fn walk_act_run(&mut self, id: &str, act: WalkAct, now: f64, tx: &mut Tx) {
        let read = self.walk_is_read();
        let folded = self.view(id).is_some_and(|v| crate::read::rail_folded(v.browse.tree.card_w) || !read);
        let speaks = self.voice().available;
        let speak_narration = self.settings().speak_narration;
        let Some(v) = self.view_mut(id) else { return };
        if !v.ready_to_read() {
            return;
        }
        if act == WalkAct::Owner {
            return self.walk_here(id, now, tx);
        }
        if let WalkAct::Layout(to) = act {
            if v.walk_ready() {
                self.change_set_walk_layout(to, tx);
            }
            return;
        }
        if !v.walk_ready() {
            return;
        }
        // The position first, so a key acts on where the clock has got to.
        v.lesson.walk.update(now);
        match act {
            WalkAct::Mute => {
                self.settings_mut().speak_narration = !self.settings().speak_narration;
                self.write_settings();
                return;
            }
            // Where there is no voice the Read layout has nothing to play: the page stays as it is (its footer says so).
            WalkAct::Toggle | WalkAct::Replay if read && !speaks => return,
            WalkAct::Toggle if read && !speak_narration => {
                self.settings_mut().speak_narration = true;
                self.write_settings();
                if let Some(v) = self.view_mut(id) {
                    v.lesson.walk.play(now);
                }
            }
            WalkAct::Toggle => v.lesson.walk.toggle(now),
            WalkAct::Next => v.walk_next(now),
            WalkAct::Previous => v.lesson.walk.previous(now),
            WalkAct::Replay => v.lesson.walk.replay(now),
            WalkAct::Faster => v.lesson.walk.speed_step(true),
            WalkAct::Slower => v.lesson.walk.speed_step(false),
            WalkAct::Speed => v.lesson.walk.speed_cycle(),
            WalkAct::Scroll { down, half } if read => {
                let by = if half { v.views.walk_mut().read.scroll()[2] / 2.0 } else { crate::read::STEP };
                return self.read_scroll(id, Some(if down { by } else { -by }), None, tx);
            }
            WalkAct::Cursor { down } if read => return self.read_move(id, down, false, tx),
            WalkAct::Cursor { down } => {
                if !v.lesson.walk.closing {
                    v.scroll_code(down, false, tx);
                }
            }
            WalkAct::Scroll { down, half } => {
                if !v.lesson.walk.closing {
                    v.scroll_code(down, half, tx);
                }
            }
            WalkAct::Code(_) | WalkAct::Pan(_) | WalkAct::Recentre if read => return,
            WalkAct::Code(size) => return self.walk_code_key(size),
            WalkAct::Open if read => return self.read_activate(id, true, tx),
            WalkAct::Open => {
                let closing = v.lesson.walk.closing;
                let opened = if closing { self.open_rest_in_review(id, now, tx) } else { self.open_in_review(id, now, tx) };
                if let Err(message) = opened {
                    return self.toast(if closing { "The rest" } else { "Step" }, &message, true);
                }
                self.change_remember(tx);
            }
            WalkAct::Map => {
                if read {
                    self.change_toggle_map();
                }
                return;
            }
            WalkAct::Steps => {
                // Where the rail is shown the steps are in front of the person already; folded, they are a dropdown, and this opens it.
                if folded {
                    v.lesson.rail.cursor = if v.lesson.walk.closing { v.steps().len() } else { v.lesson.walk.step };
                    v.lesson.rail.focus = !v.lesson.rail.focus;
                }
                return;
            }
            WalkAct::Layout(_) | WalkAct::Owner => {}
            WalkAct::Pan(_) | WalkAct::Recentre => return self.walk_pan(id, act, now, tx),
        }
        if let Some(v) = self.view_mut(id) {
            // Playing asks for frames; a step reached by hand starts being watched from this moment.
            if v.lesson.walk.playing {
                tx.wake_after(Duration::ZERO);
            }
        }
    }

    /// `w` in Review: back to the player, on the step that owns the hunk under the cursor, as a manual arrival.
    fn walk_here(&mut self, id: &str, now: f64, tx: &mut Tx) {
        let Some(v) = self.view_mut(id) else { return };
        if v.mode != Mode::Review {
            return;
        }
        if v.steps().is_empty() {
            return self.toast("Walkthrough", "This change has no walkthrough with steps yet. rundr explain generate writes one.", false);
        }
        // The step that owns the hunk under the cursor; where none does, the one Review was opened from; where it was opened from the page of the
        // rest (or no step is anywhere), back to the player as it was left.
        let from = v.lesson.back;
        match v.step_at_cursor().or(match from {
            Some(rundr_change::Back::Step(n)) => Some(n),
            _ => None,
        }) {
            Some(n) => v.lesson.walk.goto(n, Arrival::Manual, now),
            None if from == Some(rundr_change::Back::Rest) => {}
            None => return self.toast("Walkthrough", "No step is on this hunk.", false),
        }
        self.change_mode(Mode::Walkthrough, tx);
    }

    /// A press on step `n` of the rail while the player is showing: a manual arrival at it (the same step again starts it over).
    fn walk_goto(&mut self, n: usize, tx: &mut Tx) {
        let now = tx.clock();
        let Some(id) = self.change_front().map(str::to_owned) else { return };
        let Some(v) = self.view_mut(&id).filter(|v| v.walk_ready()) else { return };
        v.lesson.walk.update(now);
        v.lesson.walk.goto(n, Arrival::Manual, now);
        v.lesson.rail.focus = false;
        if v.lesson.walk.playing {
            tx.wake_after(Duration::ZERO);
        }
        self.speech_sync(tx);
    }

    /// The player's main column was laid out `size` points: what `sizing::sizes` shares out and the width the caption's lines are counted at.
    fn walk_main_box(&mut self, space: &str, size: [f32; 2]) {
        if let Some(v) = self.view_mut(space) {
            if (v.views.walk_mut().main_w - size[0]).abs() > 0.5 {
                v.views.walk_mut().main_w = size[0];
            }
            if (v.views.walk_mut().main_h - size[1]).abs() > 0.5 {
                v.views.walk_mut().main_h = size[1];
            }
        }
    }

    /// `=` and `-`: the code panel three rows taller or shorter than it is now (a share from here on, whether it was auto or not); `\`: back
    /// to auto. From what the last layout shared out, so what is on screen is what moves.
    fn walk_code_key(&mut self, size: CodeSize) {
        // The two panes: `=` and `-` move the divider by a twentieth of the card, `\` gives the shares back.
        let stacked = self.change_front().and_then(|id| self.view(id)).is_some_and(crate::play::stacked);
        let now = self.around().walk_split.unwrap_or(if stacked { crate::play::SHARE_STACKED } else { crate::play::SHARE });
        self.set_walk_split(match size {
            CodeSize::Grow => Some((now + 0.05).min(0.9)),
            CodeSize::Shrink => Some((now - 0.05).max(0.1)),
            CodeSize::Auto => None,
        });
        self.save_ui();
    }
}
impl<H: WalkHost> PlaybackActs for H {}

/// The methods of the view the window keeps (they scroll it or touch the state only it has); the model's are `rundr_change::Change`'s.
pub trait PlaybackExt {
    /// The diagram's frame at the player's position: what [`diagram::draw`] shows.
    fn frame(&self) -> Option<Frame<'_>>;

    /// How tall the stage has to be for the diagram when the stage is `width` points wide in a column `column` high (see [`diagram::needs`]):
    /// computed once per walkthrough, width and column, kept until any of them changes.
    fn need(&self, width: f32, column: f32) -> Need;
    /// The diagram placed in a stage `size` points: computed once per walkthrough and stage size, kept until either changes.
    fn placed(&self, size: [f32; 2]) -> Option<Rc<Placed>>;
    /// What the poll does for the player at `now`: plays on, rests, moves on, counts a manual step as seen once its dwell is over (`active`:
    /// the window is active and nothing floats over the view), and asks for the next frame while it plays. True when what is drawn changed.
    /// `read`: the Read layout is showing: the step does not move on by itself, and what is counted is each excerpt's own dwell (see
    /// [`ChangeView::read_watch`]), not the step's.
    fn walk_tick(&mut self, read: bool, active: bool, now: f64, tx: &mut Tx) -> bool;
    /// Scrolls the code panel: a line, or half a panel (of what the last build gave its viewport).
    fn scroll_code(&mut self, down: bool, half: bool, tx: &mut Tx);
}

impl<V: WalkViews> PlaybackExt for Change<V> {
    /// The diagram's frame at the player's position: what [`diagram::draw`] shows.
    fn frame(&self) -> Option<Frame<'_>> {
        let walkthrough = self.lesson.walkthrough.as_ref()?;
        let total = self.lesson.walk.schedule()?.total;
        Some(Frame { walkthrough, plan: &self.lesson.plan, step: self.lesson.walk.step, t: self.lesson.walk.head.t, total, playing: self.lesson.walk.playing || self.lesson.walk.head.t > 0.0 })
    }

    /// How tall the stage has to be for the diagram when the stage is `width` points wide in a column `column` high (see [`diagram::needs`]):
    /// computed once per walkthrough, width and column, kept until any of them changes.
    fn need(&self, width: f32, column: f32) -> Need {
        let Some(w) = self.lesson.walkthrough.as_ref().filter(|_| !self.steps().is_empty()) else { return Need::default() };
        if width < 1.0 {
            return Need::default();
        }
        let cap = (column * STAGE_SHARE_MAX).floor().max(STAGE_MIN);
        let key = [width.round() as i32, cap as i32];
        let mut cache = self.views.walk().needed.borrow_mut();
        if let Some((at, need)) = cache.as_ref()
            && *at == key
        {
            return *need;
        }
        let need = diagram::needs(&w.nodes, &w.edges, key[0] as f32, cap);
        *cache = Some((key, need));
        need
    }

    /// The diagram placed in a stage `size` points: computed once per walkthrough and stage size, kept until either changes.
    fn placed(&self, size: [f32; 2]) -> Option<Rc<Placed>> {
        let w = self.lesson.walkthrough.as_ref().filter(|_| !self.steps().is_empty())?;
        if size[0] < 1.0 || size[1] < 1.0 {
            return None;
        }
        let key = [size[0].round() as i32, size[1].round() as i32];
        let mut cache = self.views.walk().placed.borrow_mut();
        if let Some((at, p)) = cache.as_ref()
            && *at == key
        {
            return Some(p.clone());
        }
        let p = Rc::new(diagram::layout(&w.nodes, &w.edges, [key[0] as f32, key[1] as f32]));
        *cache = Some((key, p.clone()));
        Some(p)
    }

    /// What the poll does for the player at `now`: plays on, rests, moves on, counts a manual step as seen once its dwell is over (`active`:
    /// the window is active and nothing floats over the view), and asks for the next frame while it plays. True when what is drawn changed.
    /// `read`: the Read layout is showing: the step does not move on by itself, and what is counted is each excerpt's own dwell (see
    /// [`Change<V>::read_watch`]), not the step's.
    fn walk_tick(&mut self, read: bool, active: bool, now: f64, tx: &mut Tx) -> bool {
        if !self.walk_ready() {
            self.lesson.walk.pause(now);
            self.lesson.walk.unwatch();
            return false;
        }
        self.lesson.walk.stay = read;
        let before = self.lesson.walk.word();
        let mut changed = self.lesson.walk.update(now) != Moved::No;
        let dwell = self.views.dwell_secs();
        if read {
            self.lesson.walk.unwatch();
            changed |= self.read_watch(active, now, dwell);
            if let Some(due) = self.read_next_due(dwell) {
                tx.wake_at(due);
            }
        } else if let Some(n) = self.lesson.walk.watch(active, now, dwell) {
            changed |= self.mark_step(n, now);
        }
        if self.lesson.walk.playing {
            tx.wake_after(Duration::ZERO);
        } else if !read && let Some(due) = self.lesson.walk.next_due(dwell) {
            tx.wake_at(due);
        }
        let drawing = !read && self.frame().is_some_and(|f| f.is_drawing());
        changed |= self.lesson.walk.changed(drawing);
        // The player moving on by itself is its own choreography too: the figure's nodes arrive and the framing moves.
        if changed && !read {
            rundr_ui::motion::animate(tx, rundr_ui::motion::Reason::Player);
        }
        // The narration scrolls to keep the word being spoken in sight, by whole lines (`Rundr::walk_follow`, which has the kit to measure with).
        if self.lesson.walk.word() != before && self.lesson.walk.playing && !read {
            self.views.walk_mut().follow = true;
        }
        changed
    }

    /// Scrolls the code panel: a line, or half a panel (of what the last build gave its viewport).
    fn scroll_code(&mut self, down: bool, half: bool, tx: &mut Tx) {
        // The code pane has the scroll it was last laid out with: (offset, end, viewport).
        let [at, end, view] = self.views.walk_mut().play.scroll.get();
        let by = if half { (view / 2.0).max(LINE_H) } else { 2.0 * LINE_H * 1.2 };
        self.lesson.walk.code_y = (at + if down { by } else { -by }).clamp(0.0, end.max(0.0));
        self.views.walk_mut().play.scroll.set([self.lesson.walk.code_y, end, view]);
        tx.scroll_to_y(crate::play::code_key(self.lesson.walk.step), self.lesson.walk.code_y);
    }
}
