//! The drags of tabs and of panes: [`machine`] is the state machine (`rundr_core::drag`: OpenCode's drag machine, adapted: see its header, with what a pointer is over),
//! [`commands`] the commands each result is (`tab.move`, `tab.to_space`, `tab.merge`, `pane.move`, `pane.to_tab`; their keyboard forms `tab.shift`,
//! `pane.dock` and the rest), [`view`] the drawing of the lifted tab and of the target. This file wires the machine to the window: the handlers the tabs
//! and pane headers carry, the geometry the last layout reported, the clock for the dwell and the commit.
//!
//! A tab or a pane header drags on rune's own `on_drag`, which reports a cancelled `Phase::Up` for an Escape, a modal or a window that lost the
//! pointer: that is [`Event::Cancel`], nothing runs, and the lifted tab goes back where it was because it was never moved (the strip draws a dimmed
//! tab in its place and a copy that follows the pointer; both go with the state).

pub mod commands;
/// The machine and what a pointer is over (`rundr_core::drag`: pure, with its table test).
pub use rundr_core::drag as machine;
mod view;
#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) mod pointer_tests;

pub use view::overlay;

use crate::state::Rundr;
use machine::{Effect, Event, Geometry, Intent, FolderRow, Rect, Source, SpaceRow, State, step};
use rundr_ui::motion::{self, Reason};
use rune::{Cursor, Drag, El, Phase, Tx};
use serde_json::json;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

/// What the window keeps of drags: the machine, where the last layout put the things a drop can land on (the tabs, the spaces' rows), and the dividers being dragged (the panes' seam, the
/// sidebar's edge).
#[derive(Default)]
pub struct Drags {
    pub state: State,
    /// The seam between two panes being dragged: the container and which gap.
    pub divider: Option<crate::state::DividerDrag>,
    /// The sidebar's width when its edge was pressed, while it is dragged.
    pub sidebar_from: Option<f32>,
    /// The pane headers the pointer or the keyboard is in: only those build the buttons they reveal (`rundr_ui::pane_lit`).
    pub lit: rundr_ui::pane_lit::State,
    rects: HashMap<String, Rect>,
    /// The spaces' rows the last build of the sidebar made (a folded machine's rows are not built, and their rects, from before, are not a target).
    rows: RefCell<HashSet<String>>,
    /// Of those, the rows that a drag of a space's row may land among (a row that has a place to go to: `rundr_core::spaces::can_shift`).
    movable: RefCell<HashSet<String>>,
}

impl Drags {
    /// Where layout put the element `key`: kept when it changed.
    pub fn note(&mut self, key: &str, rect: Rect) {
        if self.rects.get(key) != Some(&rect) {
            self.rects.insert(key.to_owned(), rect);
        }
    }

    /// A build of the sidebar starts: it says which spaces' rows it makes.
    pub fn rows_begin(&self) {
        self.rows.borrow_mut().clear();
        self.movable.borrow_mut().clear();
    }

    /// A row of `space` was built; `movable`: it is in a list its rows may be reordered in.
    pub fn rows_add(&self, space: &str, movable: bool) {
        self.rows.borrow_mut().insert(space.to_owned());
        if movable {
            self.movable.borrow_mut().insert(space.to_owned());
        }
    }

    pub fn rect(&self, key: &str) -> Option<Rect> {
        self.rects.get(key).copied()
    }
}

/// A tab of the strip, with what its drag needs: its rect reported to the machine, its press and the drag itself, the tab dimmed in its place while it is lifted.
pub fn tab(e: El, id: &str, lifted: bool) -> El {
    let (rect_id, drag_id, press_id) = (id.to_owned(), id.to_owned(), id.to_owned());
    let e = e
        .on_layout_tx(move |s: &mut Rundr, r: [f32; 4], tx: &mut Tx| {
            s.drag.note(&format!("tab:{rect_id}"), r);
            tx.live_only();
        })
        .on_drag(move |s: &mut Rundr, d: &mut Drag, tx: &mut Tx| {
            let id = drag_id.clone();
            handle(s, d, tx, move |s| {
                let space = s.model.space_of(&id)?;
                Some(Source::Tab { tab: id.clone(), shown: s.model.active_tab().is_some_and(|t| t.id == id), alone: space.tabs.len() < 2 })
            });
        })
        // The press that is not a drag selects the tab, as the strip's own does (and scrolls it into view); the one a drag leaves behind does nothing.
        .on_press(move |s: &mut Rundr, tx: &mut Tx| {
            if step(&mut s.drag.state, Event::Press) == Effect::Click {
                s.run("tab.select", json!({ "id": press_id }), tx);
                tx.scroll_into_view_in("tabs-scroll", format!("t-{press_id}"));
                // An arrow between the tabs selects the one it lands on and the keyboard stays on the strip (a roving group); a press on a tab gives the keyboard to its terminal, as it did.
                if tx.focus_visible() && tx.focused().is_some_and(|k| k.starts_with("t-")) {
                    tx.focus(format!("t-{press_id}"), true);
                }
            }
        });
    if lifted { e.opacity(0.35).cursor(Cursor::Grabbing) } else { e }
}

/// A pane's header drags the pane.
pub fn pane(e: El, id: &str) -> El {
    let id = id.to_owned();
    e.on_drag(move |s: &mut Rundr, d: &mut Drag, tx: &mut Tx| {
        let id = id.clone();
        handle(s, d, tx, move |s| {
            let tab = s.model.tab_of(&id)?;
            Some(Source::Pane { pane: id.clone(), only: tab.root.panes().len() < 2 })
        });
    })
}

/// A row of the sidebar's list (a space's, a folder's head) drags what it is of; a press that is not a drag is `press`.
pub fn sidebar_row(e: El, source: Source, press: impl Fn(&mut Rundr, &mut Tx) + 'static) -> El {
    e.on_drag(move |s: &mut Rundr, d: &mut Drag, tx: &mut Tx| {
        let source = source.clone();
        handle(s, d, tx, move |_| Some(source));
    })
    .on_press(move |s: &mut Rundr, tx: &mut Tx| {
        if step(&mut s.drag.state, Event::Press) == Effect::Click {
            press(s, tx);
        }
    })
}

/// One gesture event of a draggable element, as the machine's event.
fn handle(s: &mut Rundr, d: &mut Drag, tx: &mut Tx, source: impl FnOnce(&Rundr) -> Option<Source>) {
    let event = match d.phase {
        Phase::Down => {
            let Some(source) = source(s) else { return };
            Event::Down { source, touch: opencode_ui::style::touch_controls() }
        }
        Phase::Move => {
            // The geometry is measured when a press may become a drag, once.
            let pending = matches!(s.drag.state, State::Pending { .. });
            let geometry = pending.then(|| s.drag_geometry());
            Event::Move { at: d.window_point(), dx: d.dx, dy: d.dy, grab: [d.start_x, d.start_y], geometry, now: tx.clock() }
        }
        Phase::Up if d.cancelled() => Event::Cancel,
        Phase::Up => Event::Up,
    };
    s.drag_step(event, tx);
}

impl Rundr {
    /// Gives the machine `event` and does what comes of it.
    pub fn drag_step(&mut self, event: Event, tx: &mut Tx) {
        // A press, a release or a cancel of a drag puts a tab's hover card away; a drag keeps it away.
        if matches!(event, Event::Down { .. } | Event::Up | Event::Cancel) {
            self.preview_dismiss(tx);
        }
        let before = self.drag.state.indicator().cloned();
        let effect = step(&mut self.drag.state, event);
        match effect {
            Effect::None | Effect::Click => {}
            // The pointer's own moves land at once; a new target animates to its place.
            Effect::Redraw { wake_after } => {
                if self.drag.state.indicator() != before.as_ref() {
                    motion::animate(tx, Reason::Drag);
                } else {
                    tx.instant();
                }
                if let Some(wake) = wake_after {
                    tx.wake_after(wake);
                }
            }
            Effect::Cancelled => motion::animate(tx, Reason::Drag),
            Effect::Commit { intent } => {
                motion::animate(tx, Reason::Drag);
                self.drag_commit(&intent, tx);
            }
        }
    }

    /// The dwell: a tab held over another long enough arms the combine. True when the machine changed what is drawn.
    pub fn poll_drag(&mut self, tx: &mut Tx) -> bool {
        let Some(due) = self.drag.state.dwell_due() else { return false };
        let now = tx.clock();
        if now + 1e-9 < due {
            return false;
        }
        let before = self.drag.state.indicator().cloned();
        self.drag_step(Event::Tick { now }, tx);
        self.drag.state.indicator() != before.as_ref()
    }

    /// Where everything a drop can land on is, from the last layout and the model: the strip's real tabs, the sidebar's rows of the spaces a tab may move to,
    /// the shown tab's panes.
    pub fn drag_geometry(&self) -> Geometry {
        let rects = &self.drag;
        let Some(space) = self.model.active_space() else { return Geometry::default() };
        let shown = space.active_tab().map(|t| t.id.as_str());
        let tabs = space
            .tabs
            .iter()
            .filter(|t| t.settled.is_none() || Some(t.id.as_str()) == shown)
            .filter_map(|t| rects.rect(&format!("tab:{}", t.id)).map(|r| (t.id.clone(), r)))
            .collect();
        let source_space = match self.drag.state.source() {
            Some(Source::Tab { tab, .. }) => self.model.space_of(tab).map(|sp| (sp.id.clone(), sp.machine.clone())),
            Some(Source::Space { space }) => self.model.space(space).map(|sp| (sp.id.clone(), sp.machine.clone())),
            Some(Source::Folder { folder }) => self.ui.folders.get(folder).map(|f| (f.id.clone(), f.machine.clone())),
            _ => None,
        };
        let by_row = matches!(self.drag.state.source(), Some(Source::Space { .. }));
        let sidebar_out = crate::narrow::is(self) && !self.narrow.drawer_open();
        let spaces = if sidebar_out {
            Vec::new()
        } else {
            // In the order the list draws them (a worktree under its checkout), each with the checkout it hangs under.
            let items = self.space_items();
            let mut parent: Option<&str> = None;
            rundr_core::spaces::ordered(&items)
                .into_iter()
                .filter_map(|row| {
                    let sp = &self.model.spaces[row.item];
                    if !row.tree {
                        parent = Some(sp.id.as_str());
                    }
                    if !self.drag.rows.borrow().contains(&sp.id) {
                        return None;
                    }
                    let rect = rects.rect(&format!("space:{}", sp.id))?;
                    // A tab goes to another space of its machine; a space goes among the rows of its own list, itself included (where it already is).
                    let accepts = source_space.as_ref().is_some_and(|(id, machine)| *machine == sp.machine && if by_row { self.drag.movable.borrow().contains(&sp.id) } else { *id != sp.id });
                    let folder = self.ui.folders.of(parent.unwrap_or(&sp.id)).map(|f| f.id.clone());
                    Some(SpaceRow { space: sp.id.clone(), rect, accepts, parent: parent.filter(|_| row.tree).map(str::to_owned), folder })
                })
                .collect()
        };
        // The folders' heads the sidebar built; a drop goes to those of its own machine.
        let head = |f: &rundr_core::space_folders::Folder| {
            let rect = self.drag.rows.borrow().contains(&f.id).then(|| rects.rect(&format!("folder:{}", f.id)))??;
            Some(FolderRow { folder: f.id.clone(), rect, accepts: true })
        };
        let folders = source_space.as_ref().filter(|_| !sidebar_out).map(|(_, machine)| self.ui.folders.on(machine.as_deref()).filter_map(head).collect()).unwrap_or_default();
        // The panes are where they are drawn only while they are drawn: not under a page, not while the side panel is maximised over them.
        let in_front = !self.page_front() && !self.side_state().is_maximised();
        let panes = match self.model.active_tab().filter(|_| in_front) {
            Some(tab) => self.tree_blocks(tab).into_iter().filter(|n| n.is_pane()).filter_map(|n| self.rects.get(&format!("{}#frame", n.id)).map(|r| (n.id.clone(), *r))).collect(),
            None => Vec::new(),
        };
        Geometry { strip: rects.rect("titlebar"), tabs, spaces, folders, panes }
    }

    /// Does what the release means, through the command of the same name.
    fn drag_commit(&mut self, intent: &Intent, tx: &mut Tx) {
        let Some((name, args)) = machine::command_of(&self.model, intent) else { return };
        if let Some(error) = self.run_as(name, args, true, tx).get("error").and_then(|e| e.as_str()) {
            // What a drop could not do (the model refused it) is said as any command's failure is.
            let error = error.to_owned();
            self.toast(rundr_settings::keyedit::failed_words(name), error, true, None);
            return;
        }
        // A tab put in a place is the one the person carried: it is the shown one.
        if let Intent::PlaceTab { tab, .. } = intent {
            self.run("tab.select", json!({ "id": tab }), tx);
        }
    }
}
