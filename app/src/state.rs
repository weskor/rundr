//! The window's state: the shared model (spaces, tabs, panes), what the core says about
//! terminals, and what's on screen, in parts that own their data (`parts`, and `rundr_shell::{link, known}`). Threads reach it through `Host::post`; everything
//! else runs on the UI thread. The behaviour is split by concern: `core_sync` (connection,
//! documents, terminal listing), `dispatch` (commands), `terms` (attached terminals).

use crate::agents::Tracker;
use rundr_ui::program_icons::Icons;
use rundr_settings::{Settings};
use rundr_shell::known::Known;
use rundr_shell::link::Link;
use rundr_core::model::Model;
use rune::{AppHandle, Tx};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use rundr_ui::tokens::space;

pub use rundr_core::hc::Failure;

mod parts;
pub use parts::{Keys, Lists, Look, Over, Panes, SettingsFile, Strip, Written};

/// Posts work to the UI thread from any other.
///
/// What a post changes lands at once (rune: a commit no input in its frame asked for is applied in its final state, `Tx::unprompted`): the core's answer, a diff, a list, a request. A post that
/// means a motion (a toast) says so where it does (`rundr_ui::motion::animate`).
#[derive(Clone)]
pub struct Host {
    pub handle: AppHandle<Rundr>,
}

impl Host {
    pub fn post(&self, f: impl FnOnce(&mut Rundr, &mut Tx) + Send + 'static) {
        self.handle.update(move |s: &mut Rundr, tx: &mut Tx| f(s, tx));
    }

    /// Runs `work` on a thread of its own (a core call can wait for seconds).
    pub fn spawn(&self, name: &str, work: impl FnOnce(Host) + Send + 'static) {
        let host = self.clone();
        let _ = std::thread::Builder::new().name(name.to_owned()).spawn(move || work(host));
    }
}

/// A divider being dragged: the container and which gap.
pub struct DividerDrag {
    pub container: String,
    pub index: usize,
}

/// An overlay over the window. The last one is on top and holds the keyboard.
#[derive(Clone, Debug)]
pub enum Overlay {
    Palette,
    Help,
    Machines,
    /// Add a machine over ssh (`machine_add`).
    AddMachine,
    Confirm { title: String, detail: String, action: String, command: String, args: Value },
    /// Asks for a name (space.rename, tab.rename), then runs the command with it.
    Prompt { title: String, hint: String, command: String, args: Value },
    /// A running terminal without a pane, over the tab.
    Peek { address: String },
    /// The walkthrough instructions of one repository (`change::instructions`): its key, and its name for the title.
    Instructions { repo_key: String, name: String },
    /// A paste that would run commands, waiting for the person's answer (`term_safety`): the text is `Rundr.safety.paste`.
    PasteGuard,
    /// A terminal link that is not what it says, or not a web one, waiting for the person's answer (`term_safety`): it is `Rundr.safety.link`.
    LinkConfirm,
    /// Making a git worktree of the repository a space is in (`rundr_feature_worktree`).
    NewWorktree,
    /// A newer rundr is ready (`rundr_feature_updates`).
    Update,
    /// "Search in files" over one space's folder (`toolbox::find_files`; its state is `Rundr.toolbox.find`).
    FindFiles,
    /// A person's own send that was not typed: what rundr sees, and Copy instead, Type anyway (only where it cannot answer anything) and Cancel (`requests::send`, `views::send_refused`); the question is `Rundr.sends.asked`.
    SendRefused,
    /// The small dialog that edits the messages an automation holds for a terminal before the person sends them (`automations::held`, `views::held_edit`); its state is `Rundr.delivery.held_edit`.
    HeldEdit,
    /// The person's queue for one agent (`automations::queue`, `views::queue`): its messages in the order they go; its state is `Rundr.delivery.queue`.
    Queue,
    /// What rundr sees in one terminal (`why_panel`, `views::why_terminal`): the Automations page's "Why isn't it typing?" and the palette's command; the answer is `Rundr.why`.
    WhyTerminal,
}

/// What's saved of the window itself, apart from the layout the core keeps: `ui.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ui {
    pub sidebar_width: f32,
    /// The width the sidebar opens to from its rail.
    pub wide_width: f32,
    /// The width of the Change view's file tree (`change::tree`), kept between its minimum and maximum.
    pub tree_width: f32,
    /// The share of the Change card's width the Walkthrough's code pane takes once the person has dragged the divider between its two panes
    /// (`change::play`), or none: the default share. A `ui.json` from before the one Changes view may have a `walk_code` (the old player's column share): it is ignored.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub walk_split: Option<f32>,
    /// What is folded in the sidebar: machine groups (`machine:<name>`), folders and worktrees (`rundr_shell::space_folders`).
    pub folded: Vec<String>,
    pub folders: rundr_shell::space_folders::Folders,
    /// Each space's Change view: its mode and its cursor. The app's own, never part of
    /// the layout the core syncs.
    pub change: BTreeMap<String, rundr_change::ChangeUi>,
    /// Each space's Files pane (`files`): its tree's width and what is open in it. The app's own, never synced.
    pub files: BTreeMap<String, rundr_feature_files::FilesUi>,
    /// Each space's side region (`side`): which panels are open beside its terminals, which is in front, whether it is maximised, and the width the person gave the terminals. The app's own,
    /// never synced. A space with none has its region closed.
    pub side: BTreeMap<String, rundr_feature_side::SideUi>,
    /// Each space's floating pane (`float`): which pane, where, or minimised. The app's own, never synced (the layout document keeps the pane where it was docked).
    pub float: rundr_feature_float::Floats,
    /// Each space's old "Tell the agent" choice (`requests::tell`): the app's own, never synced. Read once to make the automation of that name (`automations`); nothing writes it any more.
    pub tell: BTreeMap<String, crate::requests::tell::Setting>,
    /// When the Automations page was last in front, in ms: "Since you were last here" counts from it. 0: never.
    pub autos_seen: i64,
    /// When the Repositories page was last left, in ms: what was merged since is new. 0: never.
    pub repositories_seen: i64,
    /// What was seen of the automations' runs, for the lines under the spaces.
    pub autos_traces: rundr_feature_automations_ui::trace::Traces,
    /// Where the one-time notice that automations keep running when the window is closed is (`automations::keep`).
    pub keep_notice: rundr_feature_automations_ui::notice::State,
    /// The sidebar while a Changes view is in front: it is a rail unless the person opened it there, and the person's last
    /// word (open or closed) is kept. `None`: they never touched it there, so it is the rail.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changes_sidebar: Option<bool>,
    /// The commands the palette ran last, newest first (their action strings): they head its list before anything is typed (`views::palette`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub recent: Vec<String>,
    /// The agents whose rows are unfolded in the sidebar (their activity line and sub-agents show), by terminal address: the person's own choice,
    /// kept here and never synced. Folded until opened; an agent that ended is forgotten (`agents::forget_ended`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub agents_open: Vec<String>,
}

impl Ui {
    /// `ui.json` as the window reads it at the start: an older file's Changes and Files tabs become the side region's panels (`rundr_feature_side::persist::migrate`); one that does not read is set aside as
    /// `ui.json.broken`, as every file of rundr's own is, and the defaults replace it.
    fn load() -> Ui {
        let Ok(text) = std::fs::read_to_string(rundr_settings::file("ui.json")) else { return Ui::default() };
        let read = serde_json::from_str::<Value>(&text).and_then(|mut v| {
            rundr_feature_side::persist::migrate(&mut v);
            serde_json::from_value::<Ui>(v)
        });
        read.unwrap_or_else(|_| {
            let _ = std::fs::rename(rundr_settings::file("ui.json"), rundr_settings::file("ui.json.broken"));
            Ui::default()
        })
    }
}

impl Default for Ui {
    fn default() -> Self {
        Ui { sidebar_width: space::W_SIDEBAR, wide_width: space::W_SIDEBAR, tree_width: rundr_change::tree::DEFAULT_W, walk_split: None, folded: Vec::new(), folders: Default::default(), change: BTreeMap::new(), files: BTreeMap::new(), side: BTreeMap::new(), float: Default::default(), tell: BTreeMap::new(), autos_seen: 0, repositories_seen: 0, autos_traces: Default::default(), keep_notice: Default::default(), changes_sidebar: None, recent: Vec::new(), agents_open: Vec::new() }
    }
}

/// The sidebar is a rail below this width (OpenCode's `shell/view/sidebar.rs:27-29`: open it is 240 wide, 136 at least, 640 at most).
pub const RAIL_BELOW: f32 = space::W_SIDEBAR_MIN;
/// A page (Settings, Automations) in a window narrower than this has the sidebar as a rail.
const PAGE_RAIL_BELOW: f32 = 1000.0;
pub const SIDEBAR_MIN: f32 = 44.0;

pub struct Rundr {
    pub host: Host,
    /// Where the start is: the window as it was, not yet live; live; or why it cannot be (`boot`).
    pub boot: crate::boot::Boot,
    /// The connection to herdr-core, each machine's layout document, and what the core was told (`core_sync` drives it).
    pub link: Link,
    pub model: Model,
    /// The terminals that run: their records, their folders, and the ones being moved.
    pub known: Known,
    /// The sidebar's lists: what they hold back, fold and count by.
    pub lists: Lists,
    /// The panes that are starting a terminal, and the terminals this window started (`starts`).
    pub starts: rundr_shell::starts::Starts,
    /// The window itself: in front or not, the look and the scale it was drawn in, and when its own turn is due.
    pub look: Look,

    pub settings: Settings,
    /// Why settings.json was not applied, and the file as it was last read.
    pub settings_file: SettingsFile,
    /// keys.json: the keymap, its problems, and the file as it was last read.
    pub keys: Keys,
    pub ui: Ui,
    /// What was last written of `ui` and `tracker`.
    pub written: Written,
    /// Everything the window keeps for the Change views: the views by space, and the loads, edits, popovers and sends beside them (`change::state::Changes`).
    pub changes: crate::change::state::Changes,
    /// The merge request watcher: the request each space's branch has, found in the background (`requests`).
    pub requests: crate::requests::Watcher,
    /// When the person last typed in each terminal, and what was last typed for a space (`requests::tell`): what a question asked of the agent obeys.
    /// A person's own sends (ask the agent, send notes, Rewind's Send): the delivery machine's second origin and the question a refused one asks (`requests::send`).
    pub sends: crate::requests::send::Sends,
    /// What delivering to terminals through herdr-core keeps besides the engine: the core's templates, the open "Edit" dialog of a held message, what a scene was last sent.
    pub delivery: crate::automations::Delivery,
    /// What the "what rundr sees in this terminal" panel shows (`why_panel`).
    pub why: crate::why_panel::Panel,
    /// Automations: the engine, once the window opened it (`automations`).
    pub automations: Option<crate::automations::Automations>,
    /// The voice that speaks a walkthrough's narration (`speech`).
    pub speech: crate::speech::Speech,
    pub tracker: Tracker,
    /// The terminal safety guards and the find bar (`term_safety`, `term_find`).
    pub safety: rundr_feature_terminal_safety::Safety,
    /// The window's tools that belong to no one view: frame rewind, tips, search in files, dictation (`toolbox`).
    pub toolbox: crate::toolbox::Toolbox,

    /// What is on screen of the terminals: the attached ones, which has the keyboard, and where each pane is drawn.
    pub panes: Panes,
    /// The overlays over the window, and what the ones the window draws itself hold.
    pub over: Over,
    pub toasts: crate::toasts::Toasts,
    /// What `opencode-ui`'s menu engine and toast stack keep for the window: the Changes view's menus and toasts (`change::host`).
    pub oc: crate::change::host::OcHost,
    /// The Files panes of the spaces that have one open, and what decodes their pictures (`files`).
    pub files: rundr_feature_files::Files,
    /// The drags of tabs and panes: the machine, and where the last layout put what a drop can land on (`drag`).
    pub drag: crate::drag::Drags,
    /// The narrow window: what the view measured and the sidebar's drawer (`narrow`).
    pub narrow: crate::narrow::Narrow,
    /// Back and forward over the places visited (`nav`).
    pub nav: rundr_shell::nav::Nav,
    /// The side region's divider and the resizes it holds back, and how wide the panel was laid out (`side`).
    pub side: crate::side::Side,
    /// The tab strip: the drag of its tabs, and the card over one under the pointer.
    pub strip: Strip,
    /// What the command just run made, or why not (`run_as` reads it).
    pub reply: Option<Value>,
    /// Settings, the page of the main window (`settings_page`).
    pub page: rundr_feature_settings::Page<crate::settings_page::AppPage>,
    /// Automations, the other page of the main window (`rundr_feature_automations_ui`).
    pub autos: rundr_feature_automations_ui::Page,
}

impl Rundr {
    pub fn new(host: Host) -> Rundr {
        rundr_feature_open_in::detect(&host);
        let settings_path = rundr_settings::file("settings.json");
        let (settings, settings_error) = match Settings::load(&settings_path) {
            Ok(s) => (s, None),
            Err(e) => (Settings::default(), Some(e)),
        };
        crate::look::apply(&settings);
        let (keymap, keys_problems) = crate::keys::load();
        rundr_settings::seq::use_table(keymap.sequences.clone());
        let read = |name: &str| std::fs::read_to_string(rundr_settings::file(name)).ok();
        let mut ui = Ui::load();
        let toolbox = crate::toolbox::Toolbox { repositories: rundr_feature_repositories::Repositories::since(ui.repositories_seen), ..Default::default() };
        ui.folded.retain(|id| ["machine:", "folder:", "space:"].iter().any(|kind| id.starts_with(kind)));
        // A restart restores each region with the keyboard in the terminals.
        for entry in ui.side.values_mut() {
            entry.state = entry.state.restored();
        }
        ui.float = std::mem::take(&mut ui.float).restored();
        let tracker: Tracker = rundr_settings::load_json("agents.json").unwrap_or_default();
        let initial_view = read("view.json").and_then(|s| serde_json::from_str(&s).ok());
        let wake = host.handle.clone();
        let wake_files = host.handle.clone();
        Rundr {
            link: Link::new(initial_view),
            known: Known::new({
                let host = host.clone();
                std::sync::Arc::new(move || host.post(|s: &mut Rundr, tx| s.folders_answered(tx)))
            }),
            look: Look::new(Icons::new(move || wake.update(|_, _| {}))),
            lists: Lists::new(rundr_settings::space_colors::SpaceColors::load(crate::scenes::requested())),
            panes: Default::default(),
            over: Over::new(),
            strip: Default::default(),
            settings_file: SettingsFile { error: settings_error, stamp: rundr_settings::mtime(&settings_path) },
            keys: Keys { map: keymap, problems: keys_problems, stamp: rundr_settings::mtime(&rundr_settings::file("keys.json")) },
            written: Default::default(),
            host,
            boot: Default::default(),
            model: Model::default(),
            starts: rundr_shell::starts::Starts::new(),
            settings,
            ui,
            changes: Default::default(),
            requests: Default::default(),
            sends: Default::default(),
            delivery: Default::default(),
            why: Default::default(),
            automations: None,
            speech: Default::default(),
            tracker,
            safety: Default::default(),
            toolbox,
            toasts: Default::default(),
            oc: Default::default(),
            files: rundr_feature_files::Files::new(move || wake_files.update(|_, _| {})),
            drag: Default::default(),
            narrow: Default::default(),
            nav: Default::default(),
            side: Default::default(),
            reply: None,
            page: Default::default(),
            autos: Default::default(),
        }
    }

    pub fn home(&self) -> String {
        rundr_core::core_bin::home().to_string_lossy().into_owned()
    }

    /// The sidebar's drawn width: the rail's when narrow. The rail holds the macOS traffic lights over its
    /// top (herdr-app: 76 there, 44 elsewhere), so it is never narrower than they are.
    pub fn sidebar_width(&self) -> f32 {
        if self.narrow.is_narrow() {
            return crate::narrow::DRAWER_W;
        }
        if self.rail() {
            space::rail_width(self.look.lights.get())
        } else if self.ui.sidebar_width < RAIL_BELOW {
            // Opened over the rail's width by the person (while a Changes view is in front): it opens to the width it had.
            self.ui.wide_width
        } else {
            self.ui.sidebar_width
        }
    }

    /// What the sidebar takes of the window's width: nothing in a narrow window, where it is a drawer over the content.
    pub fn sidebar_taken(&self) -> f32 {
        if self.narrow.is_narrow() { 0.0 } else { self.sidebar_width() }
    }

    /// Whether the Changes view is maximised, which owns whether the sidebar is out: the rail unless the person opened it there. Beside the terminals it owns nothing: the sidebar is as it is.
    fn changes_owns_sidebar(&self) -> Option<bool> {
        (self.change_front().is_some() && self.side_state().is_maximised()).then(|| self.ui.changes_sidebar.unwrap_or(false))
    }

    pub fn rail(&self) -> bool {
        // The drawer of a narrow window shows the whole sidebar.
        if self.narrow.is_narrow() {
            return false;
        }
        // A page (Settings, Automations) leaves the sidebar as the person has it, the same on both; in a window under 1,000 pt it is the rail, for the page's two columns.
        if self.page_front() && self.narrow.width() < PAGE_RAIL_BELOW {
            return true;
        }
        match self.changes_owns_sidebar() {
            Some(open) => !open,
            None => self.ui.sidebar_width < RAIL_BELOW,
        }
    }

    pub fn toggle_sidebar(&mut self) {
        // A narrow window has no sidebar beside the panes: this is the drawer over them (`narrow`).
        if self.narrow.is_narrow() {
            self.narrow.send(crate::narrow::Event::Toggle);
            return;
        }
        // With the Changes view maximised the person's choice is about that state, and is remembered; the sidebar's usual width is not touched.
        if self.changes_owns_sidebar().is_some() {
            self.ui.changes_sidebar = Some(self.rail());
            self.save_ui();
            return;
        }
        // To the rail, or back to the width it had.
        self.ui.sidebar_width = if self.rail() { self.ui.wide_width } else { SIDEBAR_MIN };
        self.save_ui();
    }

    pub fn set_sidebar_width(&mut self, width: f32) {
        self.ui.sidebar_width = width.clamp(SIDEBAR_MIN, space::W_SIDEBAR_MAX);
    }

    /// A resize drag ended: a width wider than the rail is the one the rail opens back to.
    pub fn finish_sidebar_drag(&mut self) {
        if !self.rail() {
            self.ui.wide_width = self.ui.sidebar_width;
        }
        self.save_ui();
    }

    pub fn save_ui(&mut self) {
        self.autos.keep(&mut self.ui.autos_seen, &mut self.ui.autos_traces);
        self.ui.repositories_seen = self.toolbox.repositories.seen();
        let text = serde_json::to_string_pretty(&self.ui).unwrap_or_default() + "\n";
        if text != self.written.ui && rundr_settings::write_atomic(&rundr_settings::file("ui.json"), &text) {
            self.written.ui = text;
        }
    }

    pub fn save_tracker(&mut self) {
        let text = serde_json::to_string_pretty(&self.tracker).unwrap_or_default() + "\n";
        if text != self.written.tracker && rundr_settings::write_atomic(&rundr_settings::file("agents.json"), &text) {
            self.written.tracker = text;
        }
    }

    pub fn toggle_folded(&mut self, id: &str, tx: &mut Tx) {
        rundr_ui::motion::animate(tx, rundr_ui::motion::Reason::Fold);
        rundr_shell::agents::toggle(&mut self.ui.folded, id);
        self.save_ui();
    }

    pub fn folded(&self, id: &str) -> bool {
        self.ui.folded.iter().any(|f| f == id)
    }

    pub fn dark(&self) -> bool {
        self.settings.theme.dark(self.look.system_dark.get())
    }

    /// Makes `keymap` the one the window answers to: its sequences too, which the Change views' sequencers read (`change::keys::use_table`).
    pub fn set_keymap(&mut self, keymap: rundr_settings::keys::Keymap) {
        rundr_settings::seq::use_table(keymap.sequences.clone());
        self.keys.map = keymap;
    }

    pub fn is_peeking(&self) -> Option<&str> {
        self.over.overlays.iter().rev().find_map(|o| match o {
            Overlay::Peek { address } => Some(address.as_str()),
            _ => None,
        })
    }
}
