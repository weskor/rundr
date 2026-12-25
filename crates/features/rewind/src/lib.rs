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
//!   (`requests::ask`: one `terminal.send`, which submits it; a terminal the person typed in a moment ago is left alone, the clipboard where the
//!   space has no agent that can be typed into), then puts the scrubber away. Nothing is sent to a model by rundr.
//!
//! **What a folder holds.** Geometry and names, never pixels and never text: no terminal content, no scrollback, no file text. The names are the window's element keys, which
//! can say a space's or a tab's name, a file's path (the Files tree's rows are keyed by it), a branch, a terminal's address; and what was typed in the note.
//!
//! **Off, it costs nothing:** no recorder exists (`Rewinder::Off` holds nothing), `Tx::record_rewind` is not called, the frame only checks that none is attached; the poll's turn is
//! one comparison. The scrubber is Rune's and is drawn in Rune's own dark ink in either appearance.

#![forbid(unsafe_code)]

mod poses;
pub mod scenes;

use rundr_kernel::host::SceneHost;
use rundr_kernel::registry::Area;
use rundr_settings::SettingsHost;
use rundr_ui::story::{Registry, Story};
use rune::rewind::{Bundle, Keyed, Rewind, Scrub, Sent};
use rune::{El, KeyEvent, Tx};
use std::path::{Path, PathBuf};

/// What this feature asks of the window, besides the settings ([`SettingsHost`]: whether the recorder is on, the keys) and the toast ([`rundr_kernel::host::ShellHost`]).
pub trait RewindHost: SettingsHost {
    /// The recorder's state, which the window owns.
    fn rewind(&self) -> &Rewinder;

    fn rewind_mut(&mut self) -> &mut Rewinder;

    /// Send: types `text` into the front space's agent terminal through the Changes view's ask seam (one `terminal.send`, which submits it; a terminal the person typed in a moment ago is left
    /// alone), or copies it where the space has no agent that can be typed into, and says which it did.
    fn send_to_agent(&mut self, text: String, tx: &mut Tx);
}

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

    /// The scrubber, or the one that answers while none is open.
    fn lens(&mut self) -> &mut Scrub {
        match &mut self.state {
            State::Scrubbing { scrub, .. } => scrub,
            _ => &mut self.closed,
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
pub fn apply(s: &mut dyn RewindHost, tx: &mut Tx) -> bool {
    let want = s.settings().dev_rewind;
    if want == s.rewind_mut().is_on() {
        return false;
    }
    if want {
        let rewind = Rewind::new();
        tx.record_rewind(Some(&rewind));
        s.rewind_mut().state = State::Recording(rewind);
        return false;
    }
    let was_open = s.rewind_mut().scrubbing();
    s.rewind_mut().close();
    s.rewind_mut().state = State::Off;
    tx.record_rewind(None);
    was_open
}

/// `app.rewind`: freezes the window over its last minute, or puts the scrubber away.
pub fn toggle(s: &mut dyn RewindHost, tx: &mut Tx) {
    if !s.settings().dev_rewind {
        s.toast("Rewind is off", "Turn on Frame rewind in Settings, under Developer.", false);
        return;
    }
    if s.rewind().scrubbing() {
        s.rewind_mut().close();
        return;
    }
    apply(s, tx);
    let State::Recording(rewind) = &s.rewind_mut().state else { return };
    let rewind = rewind.clone();
    if rewind.frames() == 0 {
        s.toast("Nothing recorded yet", "Rewind keeps the frames the window draws from the moment it is turned on.", false);
        return;
    }
    let mut scrub = Box::new(Scrub::default());
    scrub.open(&rewind);
    s.rewind_mut().state = State::Scrubbing { rewind, scrub };
    // The keys go to the scrubber, not to the terminal or field that had them.
    tx.blur();
}

/// While the scrubber is open it takes every key: ←/→, Home, End, Shift, Alt, Return (send) and Escape are Rune's; the chord that opened it closes it; Ctrl+S saves.
pub fn key(s: &mut dyn RewindHost, ev: &KeyEvent, tx: &mut Tx) -> Option<bool> {
    if !s.rewind_mut().scrubbing() {
        return None;
    }
    let is_chord = [rundr_settings::keys::Focus::Global, rundr_settings::keys::Focus::Terminal].into_iter().any(|focus| matches!(s.keymap().find(ev, tx, focus), Some(b) if matches!(&b.action, rundr_settings::keys::Action::Command(name, _) if name == "app.rewind")));
    if is_chord {
        s.rewind_mut().close();
        return Some(true);
    }
    if (ev.mods.ctrl || ev.mods.cmd) && !ev.mods.shift && ev.is_command('s') {
        save(s, tx);
        return Some(true);
    }
    let scrub = s.rewind_mut().scrub_mut()?;
    match scrub.key(ev) {
        Keyed::Closed => s.rewind_mut().close(),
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
    let root = rundr_settings::file("rewind");
    let dir = next_dir(&root);
    let bundle = sent.write(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    prune(&root);
    Ok(bundle)
}

/// Ctrl+S, the Save button: the folder is written and its path said; the scrubber stays.
pub fn save(s: &mut dyn RewindHost, _tx: &mut Tx) {
    let Some(sent) = s.rewind_mut().scrub_mut().and_then(|scrub| scrub.sent()) else { return };
    match write(&sent) {
        Ok(bundle) => s.toast("Rewind saved", &bundle.dir().display().to_string(), false),
        Err(why) => s.toast("Couldn't save the rewind", &why, true),
    }
}

/// What is typed into the agent: where the folder is and what is in it.
pub fn message(bundle: &Bundle) -> String {
    rundr_automations::text::clean(&format!("[rundr] rewind of the window's frames: {} (summary.md, trace.jsonl, contact.png)", bundle.dir().display()), rundr_automations::text::MESSAGE_MAX)
}

/// Send: the folder is written and its path goes through the ask seam to the front space's agent; the scrubber is put away.
pub fn send(s: &mut dyn RewindHost, sent: Sent, tx: &mut Tx) {
    let bundle = match write(&sent) {
        Ok(b) => b,
        Err(why) => return s.toast("Couldn't save the rewind", &why, true),
    };
    s.send_to_agent(message(&bundle), tx);
    s.rewind_mut().close();
}

/// The scrubber's lens (Rune's `Scrub::view` finds its state through it).
fn lens<H: RewindHost>(s: &mut H) -> &mut Scrub {
    s.rewind_mut().lens()
}

fn on_send<H: RewindHost>(s: &mut H, sent: Sent, tx: &mut Tx) {
    send(s, sent, tx);
}

/// The window's own subtree is paused while the scrubber shows (`time_scale(0)`), so what is under the outlines is the frame that froze and the scrubber still animates.
pub fn pause(s: &dyn RewindHost, base: El) -> El {
    if s.rewind().scrubbing() { base.time_scale(0.0) } else { base }
}

/// The height of Rune's bar at the window's foot (`rune::rewind::scrub::BAR_H`): what the hint sits above.
const BAR_H: f32 = 92.0;

/// The scrubber over the window, and above its bar a line that says what Send and Save do, with Save.
pub fn overlay<H: RewindHost + 'static>(s: &H, p: &'static opencode_ui::palette::Pal, layer: &mut Vec<El>) {
    let State::Scrubbing { scrub, .. } = &s.rewind().state else { return };
    layer.push(scrub.view(lens::<H>, on_send::<H>));
    let save = rundr_ui::buttons::ghost_button(p, "rewind-save", "Save").on_press(|s: &mut H, tx: &mut Tx| save(s, tx));
    // The scrubber takes every key (the note is typed, Enter sends, Ctrl+S saves), so what it does is said in caps, not as words that name keys.
    let hint = rundr_ui::widgets::key_line(p, "rewind-hint", &[("Enter", "sends the folder's path to the space's agent"), ("Ctrl+S", "only writes it")], rundr_ui::tokens::On::LAYER1);
    layer.push(rune::row().key("rewind-extras").pin(None, None, Some(12.0), Some(BAR_H + 8.0)).gap(10.0).center_y().px(10.0).radius(rundr_ui::tokens::radius::CONTROL).fill(p.layer1).child(hint).child(save));
}


/// Lists the feature's command, palette entry, scene, story and area in the window's tables.
pub fn register<H: RewindHost + SceneHost + 'static>(r: &mut Registry<H>) {
    r.poses_from(poses::POSES);
    use rundr_kernel::command::cmd;
    r.command(cmd("app.rewind", &[], "Developer: freeze the window over the last minute of its frames and step back over what moved (Frame rewind in Settings, under Developer, must be on); Send or Save the stretch as a folder. The same command puts it away."));
    r.palette("Rewind the window\u{2019}s frames", "app.rewind", Some("files.search"));
    r.scene("tools-rewind", scenes::rewind::<H>);
    r.story(Story::new("rewind", "Rewind", "Rewind: the window frozen over its last minute, what moved outlined, a jump in red on the track", scenes::rewind_story::<H>).setup(scenes::open_rewind::<H>));
    r.area(Area { name: "rewind", about: "Rewind: the window frozen over its last minute, the scrubber", paths: &["crates/features/rewind/"], scenes: &["tools-rewind"], stories: &["Rewind"] });
}

#[cfg(test)]
mod tests;
