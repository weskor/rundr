//! Rewind, the layout debugger: for the one who builds rundr and the agent that fixes "the tab jumped".
//!
//! Adapted from OpenCode's host (`apps/desktop/src/surfaces/glitch`, MIT, `THIRD_PARTY_NOTICES.md`) over Rune's own `rewind` module. With **Settings › Developer › frame
//! rewind** on, Rune records the last minute of the window's frames: for each keyed element the rect and the opacity it was drawn at, in a ring of 24 MB at most (the
//! changelog's own measure: under 0.01 ms a frame). `app.rewind` (Ctrl+Alt+Shift+R, ⌘⌥⇧R on a Mac; the same key puts it away) freezes the window and lays the scrubber over it: a
//! track of the frames with what moved in each outlined and labelled, jumps (a move of 4 pt or more that is over 2.5 times what it moved in the frames either side, or goes
//! straight back) in red, ←/→ to step, Shift to select a stretch, Alt to the next frame that moved, a note, **Send** and **Save**.
//!
//! - **Save** (the button, Ctrl+S) writes the selected stretch as a folder, `$RUNDR_HOME/rewind/<milliseconds>/`: `summary.md`, `trace.jsonl` (every keyed element's rect and
//!   opacity per frame, motion-lint's format) and `contact.png` (a contact sheet drawn from the recorded rects). The window stays frozen.
//! - **Send** (the button, Return in the note) writes the same folder and types its path into the front space's agent terminal through the Changes view's ask seam
//!   (`requests::ask`: plain text, no Enter unless the space's "Press Enter after it" is on, a terminal the person typed in a moment ago is left alone, the clipboard where the
//!   space has no agent that can be typed into), then puts the scrubber away. Nothing is sent to a model by rundr.
//!
//! **What a folder holds.** Geometry and names, never pixels and never text: no terminal content, no scrollback, no file text. The names are the window's element keys, which
//! can say a space's or a tab's name, a file's path (the Files tree's rows are keyed by it), a branch, a terminal's address; and what was typed in the note.
//!
//! **Off, it costs nothing:** no recorder exists (`Rewinder::Off` holds nothing), `Tx::record_rewind` is not called, the frame only checks that none is attached; the poll's turn is
//! one comparison. The scrubber is Rune's and is drawn in Rune's own dark ink in either appearance.

use crate::requests::ask::{Choice, choose};
use crate::requests::tell;
use crate::settings;
use crate::state::Rundr;
use rune::rewind::{Bundle, Keyed, Rewind, Scrub, Sent};
use rune::{El, KeyEvent, Tx};
use std::path::{Path, PathBuf};

/// How many folders are kept in `rewind/`: the oldest go first.
pub const KEEP: usize = 20;

enum State {
    /// Nothing recorded, nothing allocated.
    Off,
    /// Attached to the window: each frame is recorded.
    Recording(Rewind),
    /// Frozen: the scrubber is over the window, over the clip frozen at the key.
    Scrubbing { rewind: Rewind, scrub: Box<Scrub> },
}

pub struct Rewinder {
    state: State,
    /// What the scrubber's lens answers while none is open (a press that outlives its scrubber reaches this one).
    closed: Scrub,
}

impl Default for Rewinder {
    fn default() -> Self {
        Rewinder { state: State::Off, closed: Scrub::default() }
    }
}

impl Rewinder {
    /// Shows `clip` under the scrubber with nothing recording behind it (a story's, a scene's).
    pub fn show_clip(&mut self, clip: std::sync::Arc<rune::rewind::Clip>) {
        let mut scrub = Box::new(Scrub::default());
        scrub.show(clip);
        self.state = State::Scrubbing { rewind: Rewind::new(), scrub };
    }

    /// A recorder is attached.
    pub fn is_on(&self) -> bool {
        !matches!(self.state, State::Off)
    }

    pub fn scrubbing(&self) -> bool {
        matches!(self.state, State::Scrubbing { .. })
    }

    /// Frames held (0 when off).
    #[cfg(test)]
    pub fn frames(&self) -> usize {
        match &self.state {
            State::Off => 0,
            State::Recording(rewind) | State::Scrubbing { rewind, .. } => rewind.frames(),
        }
    }

    pub fn scrub_mut(&mut self) -> Option<&mut Scrub> {
        match &mut self.state {
            State::Scrubbing { scrub, .. } => Some(scrub),
            _ => None,
        }
    }

    /// The scrubber put away: a recorder it froze records again.
    fn close(&mut self) {
        if let State::Scrubbing { rewind, mut scrub } = std::mem::replace(&mut self.state, State::Off) {
            scrub.close();
            self.state = State::Recording(rewind);
        }
    }
}

/// The poll's turn: the recorder follows the setting. True when a scrubber was put away (the window changes).
pub fn apply(s: &mut Rundr, tx: &mut Tx) -> bool {
    let want = s.settings.dev_rewind;
    if want == s.toolbox.rewind.is_on() {
        return false;
    }
    if want {
        let rewind = Rewind::new();
        tx.record_rewind(Some(&rewind));
        s.toolbox.rewind.state = State::Recording(rewind);
        return false;
    }
    let was_open = s.toolbox.rewind.scrubbing();
    s.toolbox.rewind.close();
    s.toolbox.rewind.state = State::Off;
    tx.record_rewind(None);
    was_open
}

/// `app.rewind`: freezes the window over its last minute, or puts the scrubber away.
pub fn toggle(s: &mut Rundr, tx: &mut Tx) {
    if !s.settings.dev_rewind {
        s.toast("Rewind is off", "Turn on Frame rewind in Settings, under Developer.", false, None);
        return;
    }
    if s.toolbox.rewind.scrubbing() {
        s.toolbox.rewind.close();
        return;
    }
    apply(s, tx);
    let State::Recording(rewind) = &s.toolbox.rewind.state else { return };
    let rewind = rewind.clone();
    if rewind.frames() == 0 {
        s.toast("Nothing recorded yet", "Rewind keeps the frames the window draws from the moment it is turned on.", false, None);
        return;
    }
    let mut scrub = Box::new(Scrub::default());
    scrub.open(&rewind);
    s.toolbox.rewind.state = State::Scrubbing { rewind, scrub };
    // The keys go to the scrubber, not to the terminal or field that had them.
    tx.blur();
}

/// While the scrubber is open it takes every key: ←/→, Home, End, Shift, Alt, Return (send) and Escape are Rune's; the chord that opened it closes it; Ctrl+S saves.
pub fn key(s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx) -> Option<bool> {
    if !s.toolbox.rewind.scrubbing() {
        return None;
    }
    let is_chord = [crate::keys::Focus::Global, crate::keys::Focus::Terminal].into_iter().any(|focus| matches!(s.keymap.find(ev, tx, focus), Some(b) if matches!(&b.action, crate::keys::Action::Command(name, _) if name == "app.rewind")));
    if is_chord {
        s.toolbox.rewind.close();
        return Some(true);
    }
    if (ev.mods.ctrl || ev.mods.cmd) && !ev.mods.shift && ev.is_command('s') {
        save(s, tx);
        return Some(true);
    }
    let scrub = s.toolbox.rewind.scrub_mut()?;
    match scrub.key(ev) {
        Keyed::Closed => s.toolbox.rewind.close(),
        Keyed::Send(sent) => send(s, sent, tx),
        _ => {}
    }
    Some(true)
}

/// Where the next folder goes: `rewind/<milliseconds since the epoch>`, a name nobody else has.
fn next_dir(root: &Path) -> PathBuf {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let mut dir = root.join(ms.to_string());
    let mut n = 1;
    while dir.exists() {
        dir = root.join(format!("{ms}-{n}"));
        n += 1;
    }
    dir
}

/// Folders of `root` over [`KEEP`], oldest first (their names sort by time), are removed: only what this module wrote (a name of digits and a dash).
fn prune(root: &Path) {
    let Ok(entries) = std::fs::read_dir(root) else { return };
    let mut ours: Vec<String> = entries.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).filter_map(|e| e.file_name().into_string().ok()).filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit() || b == b'-')).collect();
    ours.sort_by_key(|n| (n.split('-').next().and_then(|ms| ms.parse::<u128>().ok()).unwrap_or(0), n.clone()));
    let extra = ours.len().saturating_sub(KEEP);
    for name in ours.into_iter().take(extra) {
        let _ = std::fs::remove_dir_all(root.join(name));
    }
}

/// Writes the stretch the scrubber has selected, with its note: summary, motion trace and contact sheet.
fn write(sent: &Sent) -> Result<Bundle, String> {
    let root = settings::file("rewind");
    let dir = next_dir(&root);
    let bundle = sent.write(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    prune(&root);
    Ok(bundle)
}

/// Ctrl+S, the Save button: the folder is written and its path said; the scrubber stays.
pub fn save(s: &mut Rundr, _tx: &mut Tx) {
    let Some(sent) = s.toolbox.rewind.scrub_mut().and_then(|scrub| scrub.sent()) else { return };
    match write(&sent) {
        Ok(bundle) => s.toast("Rewind saved", bundle.dir().display().to_string(), false, None),
        Err(why) => s.toast("Couldn't save the rewind", why, true, None),
    }
}

/// What is typed into the agent: where the folder is and what is in it.
pub fn message(bundle: &Bundle) -> String {
    tell::clean(&format!("[rundr] rewind of the window's frames: {} (summary.md, trace.jsonl, contact.png)", bundle.dir().display()), tell::MESSAGE_MAX)
}

/// Send: the folder is written and its path goes through the ask seam to the front space's agent; the scrubber is put away.
fn send(s: &mut Rundr, sent: Sent, tx: &mut Tx) {
    let bundle = match write(&sent) {
        Ok(b) => b,
        Err(why) => return s.toast("Couldn't save the rewind", why, true, None),
    };
    let text = message(&bundle);
    match s.model.active.clone() {
        Some(space) => match choose(s.ask_agents(&space)) {
            Choice::One(agent) => s.ask_deliver(&space, &agent, text, true, tx),
            Choice::Many(mut agents) => {
                let agent = agents.remove(0);
                s.ask_deliver(&space, &agent, text, true, tx);
            }
            other => s.ask_unreachable(&other, text, tx),
        },
        None => s.ask_copy(text, "No space to type into \u{b7} the path was copied".to_owned(), tx),
    }
    s.toolbox.rewind.close();
}

/// The scrubber's lens (Rune's `Scrub::view` finds its state through it).
fn lens(s: &mut Rundr) -> &mut Scrub {
    let r = &mut s.toolbox.rewind;
    match &mut r.state {
        State::Scrubbing { scrub, .. } => scrub,
        _ => &mut r.closed,
    }
}

fn on_send(s: &mut Rundr, sent: Sent, tx: &mut Tx) {
    send(s, sent, tx);
}

/// The window's own subtree is paused while the scrubber shows (`time_scale(0)`), so what is under the outlines is the frame that froze and the scrubber still animates.
pub fn pause(s: &Rundr, base: El) -> El {
    if s.toolbox.rewind.scrubbing() { base.time_scale(0.0) } else { base }
}

/// The height of Rune's bar at the window's foot (`rune::rewind::scrub::BAR_H`): what the hint sits above.
const BAR_H: f32 = 92.0;

/// The scrubber over the window, and above its bar a line that says what Send and Save do, with Save.
pub fn overlay(s: &Rundr, p: &'static opencode_ui::palette::Pal, layer: &mut Vec<El>) {
    let State::Scrubbing { scrub, .. } = &s.toolbox.rewind.state else { return };
    layer.push(scrub.view(lens, on_send));
    let save = crate::change::next::frame::ghost_button(p, "rewind-save", "Save").on_press_tx(|s: &mut Rundr, tx: &mut Tx| save(s, tx));
    let hint = rune::text("Send types the folder's path into the space's agent. Save only writes it.").font(opencode_ui::style::UI_SMALL).color(p.muted).key("rewind-hint");
    layer.push(rune::row().key("rewind-extras").pin(None, None, Some(12.0), Some(BAR_H + 8.0)).gap(10.0).center_y().px(10.0).radius(6.0).fill(p.layer1).child(hint).child(save));
}

#[cfg(test)]
mod tests;
