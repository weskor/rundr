//! The window before the core answers: the last window, drawn at once from a small saved snapshot (`boot.json`), not yet live; then the real one, in the same place, with no jump. The machine and the
//! snapshot's format are here (pure data: no window, no clock); the window's driver of them is `app/src/boot`.
//!
//! **What is saved** (`Snapshot`, versioned): the local machine's spaces, their tabs and how each tab's panes are split with the panes' titles, which space and tab were in front, and for each terminal the facts
//! the sidebar and the tabs show of it: its title, the word of its status, its program and the folder git said it was in. Sizes and the side region's state are `ui.json`'s, read as ever. **What is not saved:**
//! the contents of a terminal. A screen on disk is what the person was reading (a token, a prompt, a diff), kept after the program that printed it is gone: the safe default is to keep none, so there is no
//! setting for it, and the panes of the preview are the empty pane (their title, and the mark and one faint line a terminal that is attaching has). A snapshot of another version or one that does not
//! read is ignored, and the first launch (none) shows what it always did: the card that says it is connecting.
//!
//! **What the preview is.** The same views draw it, over the model the snapshot fills, so the layout is the one the core will give unless someone changed it from another screen. Nothing in it is live:
//! statuses are drawn faint and still (no ring turns), no terminal is attached, nothing is written to the core or to disk, no command but a window's own (`app.`) runs and a key is dropped, never held:
//! a held key would be typed into whichever terminal had the keyboard when the core answered, which may not be the one the person saw. A dropped key says so (the titlebar's mark appears at once, as a
//! refused command says why in a toast). After 300 ms the titlebar says `Connecting…` once, quietly; a connection that is quicker shows nothing. When the core's layout arrives it replaces the model in
//! the frame that applies it (a space or a tab that is gone is gone, with no motion: the window's content is instant, `docs/design-system.md`). A refused connection shows today's failure card over the
//! preview, dimmed; when rundr can put it right (no herdr-core, or one that is too old: `rundr_core::setup`) its button does, the card says so while it runs, and a new connection follows.
//!
//! The machine is one `State`, one `step`, and a table test (`boot_tests.rs`).

use rundr_core::hc::{Failure, Fix};
use rundr_core::layout::Node;
use rundr_core::model::{FolderInfo, Model, Space, Tab};
use serde::{Deserialize, Serialize};
use rundr_core::programs::Program;
use rundr_core::terminal::{Report, TerminalRecord, Terminals};

/// How long the connection may take before the titlebar says so: a quicker one shows nothing (OpenCode shows its "slow" note only after a patience of its own, `FIRST_PATIENCE`).
pub const MARK_AFTER: f64 = 0.3;

/// The saved snapshot's file, in rundr's own folder.
pub const FILE: &str = "boot.json";

/// The format of the snapshot: another version is ignored.
pub const VERSION: u32 = 1;

// ---- the machine -----------------------------------------------------------------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
pub enum State {
    /// Nothing saved (the first launch, or a snapshot that did not read): the card that says it is connecting.
    #[default]
    Connecting,
    /// The saved window is drawn, not live, quiet: the connection began at `since`.
    Preview { since: f64 },
    /// The same, and the titlebar says `Connecting…` (300 ms passed, or a key was dropped).
    Marked,
    /// The core's layout is in: the window is live.
    Live,
    /// The core could not be used: the failure card, over the dimmed preview when there is one (`behind`).
    Failed { failure: Failure, behind: bool },
    /// herdr-core is being installed or updated, because the person pressed the card's button.
    Repairing { fix: Fix, behind: bool },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// A connection begins (the start, or "Try again") at `now`; `preview`: there is a saved window to draw.
    Begin { now: f64, preview: bool },
    /// The clock moved on.
    Tick { now: f64 },
    /// A key was typed that nothing could take yet.
    KeyDropped,
    /// The core's layout came (or the core had none to give): the window is live.
    Landed,
    /// The core cannot be used, or the repair did not work.
    Refused(Failure),
    /// The person pressed the button that installs or updates herdr-core.
    Repair,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// What the window draws changed.
    Draw,
    /// Ask for a tick at this time on the app's clock.
    WakeAt(f64),
    /// Install or update herdr-core, and connect when that is done.
    Run(Fix),
}

impl State {
    /// The window is the core's: terminals attach, commands run, keys go to the pane that has them.
    pub fn is_live(&self) -> bool {
        matches!(self, State::Live)
    }
}

/// One transition: the new state is written to `state`, the effects are what the driver does. A tick that finds nothing due asks for nothing more than its wake, so an idle window draws no frame.
pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    let mut effects = Vec::new();
    *state = match (std::mem::take(state), event) {
        (State::Connecting | State::Failed { .. } | State::Repairing { .. }, Event::Begin { now, preview: true }) => {
            effects.extend([Effect::Draw, Effect::WakeAt(now + MARK_AFTER)]);
            State::Preview { since: now }
        }
        (State::Failed { .. } | State::Repairing { .. }, Event::Begin { preview: false, .. }) => {
            effects.push(Effect::Draw);
            State::Connecting
        }
        (State::Preview { since }, Event::Tick { now }) if now + 1e-9 >= since + MARK_AFTER => {
            effects.push(Effect::Draw);
            State::Marked
        }
        (State::Preview { since }, Event::Tick { .. }) => {
            effects.push(Effect::WakeAt(since + MARK_AFTER));
            State::Preview { since }
        }
        (State::Preview { .. }, Event::KeyDropped) => {
            effects.push(Effect::Draw);
            State::Marked
        }
        (State::Connecting | State::Preview { .. } | State::Marked | State::Failed { .. } | State::Repairing { .. }, Event::Landed) => {
            effects.push(Effect::Draw);
            State::Live
        }
        (State::Connecting, Event::Refused(failure)) => {
            effects.push(Effect::Draw);
            State::Failed { failure, behind: false }
        }
        (State::Preview { .. } | State::Marked, Event::Refused(failure)) => {
            effects.push(Effect::Draw);
            State::Failed { failure, behind: true }
        }
        (State::Failed { behind, .. }, Event::Refused(failure)) => State::Failed { failure, behind },
        (State::Repairing { behind, .. }, Event::Refused(failure)) => {
            effects.push(Effect::Draw);
            State::Failed { failure, behind }
        }
        (State::Failed { failure: Failure { fix: Some(fix @ (Fix::Install | Fix::Update)), .. }, behind }, Event::Repair) => {
            effects.extend([Effect::Draw, Effect::Run(fix)]);
            State::Repairing { fix, behind }
        }
        (other, _) => other,
    };
    effects
}

// ---- what is saved ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------

/// The saved window. Only what the preview draws, and nothing a terminal printed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub version: u32,
    /// When it was written, ms since the epoch.
    pub saved_ms: i64,
    pub active: Option<String>,
    pub spaces: Vec<SpaceSnap>,
    pub terminals: Vec<TerminalSnap>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpaceSnap {
    pub id: String,
    pub name: String,
    pub folder: String,
    pub active: Option<String>,
    pub tabs: Vec<TabSnap>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TabSnap {
    pub id: String,
    pub name: String,
    pub focused: Option<String>,
    pub zoomed: Option<String>,
    /// How the panes are split, with each pane's title.
    pub root: Node,
}

/// What the sidebar and the tabs show of one terminal.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TerminalSnap {
    pub address: String,
    pub title: String,
    /// The word of its status (`working`, `blocked`, `done`, `idle`), as last known.
    pub status: Option<String>,
    /// The agent's name from its own report.
    pub app: Option<String>,
    /// The program, as the core's record resolved it (name, icon, tint, whether it is a shell or an agent).
    pub program: Option<Program>,
    pub folder: Option<FolderSnap>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FolderSnap {
    pub top: String,
    pub branch: Option<String>,
    pub repo: String,
    pub git_dir: String,
    pub name: String,
    pub linked: bool,
    pub ahead: u32,
    pub behind: u32,
}

impl Snapshot {
    /// What the window is now: the local machine's spaces and the terminals in them (their records as the window holds them: `live`). `None` when there is nothing to draw (an empty window has no preview
    /// worth having).
    pub fn capture(model: &Model, live: &Terminals, now_ms: i64) -> Option<Snapshot> {
        let spaces: Vec<SpaceSnap> = model
            .spaces
            .iter()
            .filter(|sp| sp.machine.is_none())
            .filter_map(|sp| {
                // A pane that is being started is not in the saved window (`mirror::without_starting`): the next launch would draw a pane nothing will ever fill.
                let tabs: Vec<TabSnap> = sp
                    .tabs
                    .iter()
                    .filter_map(|t| Some(TabSnap { id: t.id.clone(), name: t.stored_name().to_owned(), focused: t.focused.clone(), zoomed: t.zoomed.clone(), root: rundr_core::mirror::without_starting(&t.root)? }))
                    .collect();
                (!tabs.is_empty() || sp.tabs.is_empty()).then(|| SpaceSnap { id: sp.id.clone(), name: sp.stored_name().to_owned(), folder: sp.folder.clone(), active: sp.active.clone().filter(|a| tabs.iter().any(|t| &t.id == a)), tabs })
            })
            .collect();
        if spaces.is_empty() {
            return None;
        }
        let mut terminals = Vec::new();
        for sp in model.spaces.iter().filter(|sp| sp.machine.is_none()) {
            for tab in &sp.tabs {
                for address in tab.root.terminals().into_iter().filter_map(|n| n.terminal()) {
                    let record = live.get(address);
                    let agent = model.agents.get(address);
                    terminals.push(TerminalSnap {
                        address: address.to_owned(),
                        title: record.map(|r| r.title.clone()).unwrap_or_default(),
                        status: agent.and_then(|a| a.word.clone()).or_else(|| record.and_then(|r| r.status.clone())),
                        app: agent.and_then(|a| a.app.clone()),
                        program: record.map(|r| r.program.clone()),
                        folder: model.folder_info.get(address).map(|f| FolderSnap { top: f.top.clone(), branch: f.branch.clone(), repo: f.repo.clone(), git_dir: f.git_dir.clone(), name: f.name.clone(), linked: f.linked, ahead: f.ahead, behind: f.behind }),
                    });
                }
            }
        }
        let active = model.active.clone().filter(|a| spaces.iter().any(|sp| &sp.id == a));
        Some(Snapshot { version: VERSION, saved_ms: now_ms, active, spaces, terminals })
    }

    /// The text of a file: the snapshot it holds, or none when the file is of another version or does not read.
    pub fn read(text: &str) -> Option<Snapshot> {
        let snap: Snapshot = serde_json::from_str(text).ok()?;
        (snap.version == VERSION && !snap.spaces.is_empty()).then_some(snap)
    }

    /// The model, and the core's records of the terminals, that draw this window: what the window puts in place until the core's layout comes.
    pub fn draw_as(&self) -> (Model, Terminals) {
        let mut model = Model::default();
        for sp in &self.spaces {
            let tabs: Vec<Tab> = sp
                .tabs
                .iter()
                .map(|t| Tab::restored(&t.id, t.root.clone(), t.focused.clone(), t.zoomed.clone()).with_stored_name(&t.name))
                .collect();
            model.spaces.push(Space::restored(&sp.id, &sp.folder, tabs, sp.active.clone()).with_stored_name(&sp.name));
        }
        model.active = self.active.clone().filter(|a| model.spaces.iter().any(|sp| &sp.id == a)).or_else(|| model.spaces.first().map(|sp| sp.id.clone()));
        let mut live = Terminals::new();
        for t in &self.terminals {
            // An agent has a word in the model; a shell the core calls idle has none.
            if t.app.is_some() {
                model.set_word(&t.address, t.status.clone(), t.app.clone(), true);
            }
            if let Some(f) = &t.folder {
                model.folder_info.insert(t.address.clone(), FolderInfo { top: f.top.clone(), branch: f.branch.clone(), repo: f.repo.clone(), git_dir: f.git_dir.clone(), name: f.name.clone(), linked: f.linked, ahead: f.ahead, behind: f.behind, ..Default::default() });
            }
            live.insert(
                t.address.clone(),
                TerminalRecord { address: t.address.clone(), live: true, title: t.title.clone(), status: t.status.clone(), report: Report { app: t.app.clone(), kind: None }, program: t.program.clone().unwrap_or_default(), ..Default::default() },
            );
        }
        (model, live)
    }
}

/// Writes `text` to `path` readable by the person alone (a terminal's title can say what it is working on): written beside it, then put in place.
pub fn write_private(path: &std::path::Path, text: &str) -> bool {
    use std::io::Write as _;
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = path.with_extension("tmp");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    options.open(&tmp).and_then(|mut f| f.write_all(text.as_bytes())).is_ok() && std::fs::rename(&tmp, path).is_ok()
}

/// What the person's own commands may still do while the window is a preview: the window's own (`app.`: Settings, the palette, help) and the sidebar's fold. Everything else needs the core.
pub fn allowed(command: &str) -> bool {
    command.starts_with("app.") || command == "sidebar.toggle"
}

