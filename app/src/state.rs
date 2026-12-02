//! The window's state: the shared model (spaces, tabs, panes), what the core says about
//! terminals, and what's on screen. Threads reach it through `Host::post`; everything
//! else runs on the UI thread. The behaviour is split by concern: `core_sync` (connection,
//! documents, terminal listing), `dispatch` (commands), `terms` (attached terminals).

use crate::agents::Tracker;
use crate::icons::Icons;
use crate::keys::Keymap;
use crate::settings::{self, Settings};
use crate::terms::TermSlot;
use rundr_core::hc::Core;
use rundr_core::mirror::View;
use rundr_core::mirror_sync::Slot;
use rundr_core::model::Model;
use rune::{AppHandle, Tx};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

/// Where the core connection is.
pub enum Phase {
    Connecting,
    Failed(Failure),
    Running,
}

/// Why rundr can't use the core, in words a person can act on.
#[derive(Clone, Debug, PartialEq)]
pub struct Failure {
    pub title: String,
    pub detail: String,
    pub hint: String,
}

/// Posts work to the UI thread from any other.
///
/// What a post changes is animated, as every change was before rune gave motion a cause (a commit no input in its frame asked for lands in its
/// final state, `Tx::unprompted`): a pane, tab or row that the core's answer brings in, takes out or moves is the motion `docs/design-system.md`
/// names for it, and the answer to a press arrives here.
#[derive(Clone)]
pub struct Host {
    pub handle: AppHandle<Rundr>,
}

impl Host {
    pub fn post(&self, f: impl FnOnce(&mut Rundr, &mut Tx) + Send + 'static) {
        self.handle.update(move |s: &mut Rundr, tx: &mut Tx| {
            tx.animated();
            f(s, tx);
        });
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
    /// Sending the person's notes to the space's GitLab merge request as one review: the preview, then its progress, then what went wrong if something did.
    /// The state is `Rundr.send` (`change::send`).
    SendReview,
    /// A paste that would run commands, waiting for the person's answer (`term_safety`): the text is `Rundr.safety.paste`.
    PasteGuard,
    /// A terminal link that is not what it says, or not a web one, waiting for the person's answer (`term_safety`): it is `Rundr.safety.link`.
    LinkConfirm,
    /// Making a git worktree of the repository a space is in (`worktree_dialog`).
    NewWorktree,
    /// The preview of "Send notes to the agent": the exact message, where it goes and the notes it holds (`change::tellnotes`).
    TellNotes(Box<crate::change::tellnotes::Preview>),
    /// "Search in files" over one space's folder (`toolbox::find_files`; its state is `Rundr.toolbox.find`).
    FindFiles,
    /// A person's own send that was not typed: what rundr sees, and Copy instead, Type anyway (only where it cannot answer anything) and Cancel (`requests::send`, `views::send_refused`); the question is `Rundr.sends.asked`.
    SendRefused,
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
    /// The share of the Walkthrough player's column its code panel takes once the person has dragged its boundary (`change::sizing`), or
    /// none: auto, where the code panel has all the height the diagram and the caption leave.
    #[serde(deserialize_with = "share_or_auto", skip_serializing_if = "Option::is_none")]
    pub walk_code: Option<f32>,
    /// The share of the Change card's width the `next` Walkthrough's code pane takes once the person has dragged the divider between its two panes
    /// (`change::next::play`), or none: the default share.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub walk_split: Option<f32>,
    /// Machine groups folded in the sidebar (`machine:<name>`).
    pub folded: Vec<String>,
    /// Each space's Change view: whether it is open and in front, its mode and its cursor. The app's own, never part of
    /// the layout the core syncs.
    pub change: BTreeMap<String, crate::change::ChangeUi>,
    /// Each space's Files pane (`files`): whether it is open and in front, its tree's width and what is open in it. The app's own, never synced.
    pub files: BTreeMap<String, crate::files::FilesUi>,
    /// Each space's old "Tell the agent" choice (`requests::tell`): the app's own, never synced. Read once to make the automation of that name (`automations`); nothing writes it any more.
    pub tell: BTreeMap<String, crate::requests::tell::Setting>,
    /// The sidebar while a `next` Changes view is in front (`change::next`): it is a rail unless the person opened it there, and the person's last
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

impl Default for Ui {
    fn default() -> Self {
        Ui { sidebar_width: 268.0, wide_width: 268.0, tree_width: crate::change::tree::DEFAULT_W, walk_code: None, walk_split: None, folded: Vec::new(), change: BTreeMap::new(), files: BTreeMap::new(), tell: BTreeMap::new(), changes_sidebar: None, recent: Vec::new(), agents_open: Vec::new() }
    }
}

/// `ui.json`'s `walk_code`: absent or null is "auto" (the code panel takes what the diagram and the caption leave); a number is the share
/// of the column the person dragged it to. What the first versions saved for a person who never dragged, their default 0.35, is auto too:
/// nobody chose it, and it would keep the old layout for everyone who ran them.
fn share_or_auto<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<f32>, D::Error> {
    let share = Option::<f32>::deserialize(d)?;
    Ok(share.filter(|s| s.is_finite() && *s > 0.0 && (*s - crate::change::sizing::OLD_DEFAULT_SHARE).abs() > f32::EPSILON))
}

/// The sidebar is a rail below this width (herdr-app: a rail is anything narrower than 160).
pub const RAIL_BELOW: f32 = 160.0;
pub const RAIL_WIDTH: f32 = 52.0;
/// Clear room between the traffic lights and a rail's edge.
const LIGHTS_GAP: f32 = 4.0;
pub const SIDEBAR_MIN: f32 = 44.0;
pub const SIDEBAR_MAX: f32 = 520.0;

/// The collapsed sidebar's width when the window's controls take `lights` points at the leading edge.
pub fn rail_width(lights: f32) -> f32 {
    if lights > 0.0 { RAIL_WIDTH.max(lights + LIGHTS_GAP) } else { RAIL_WIDTH }
}

pub struct Rundr {
    pub host: Host,
    pub phase: Phase,
    pub core: Option<Arc<Core>>,
    /// Bumped on each (re)connection: work for an older one is dropped.
    pub generation: u64,
    pub model: Model,
    /// One layout document per machine ("" is this one).
    pub documents: BTreeMap<String, Slot>,
    pub documents_watching: bool,
    pub initial_view: Option<View>,
    pub written_view: String,
    /// The core's records of live terminals, by address (`terminal.list` shapes), with
    /// `status` as the word, `report` as core's full status and `program` resolved.
    pub live: HashMap<String, Value>,
    /// The addresses in `live`, for the words terminals turn into links (shared with their resolvers).
    pub live_addresses: std::rc::Rc<RefCell<HashSet<String>>>,
    /// The machines core lists (`machine.list`), for the sidebar and the machines overlay.
    pub machines: Vec<Value>,
    pub cwds: HashMap<String, String>,
    pub folders_checked: HashMap<String, crate::core_sync::FolderCheck>,
    /// The git looks at those folders, run off the UI thread.
    pub folders: crate::folders::Folders,
    pub listed_once: bool,
    /// Which spaces the sidebar shows yet: a new one waits for its git facts (`spaces::Held`).
    pub held: crate::spaces::Held,
    pub born: RefCell<HashMap<String, Instant>>,
    pub changing_terminals: HashSet<String>,
    /// A terminal being kept in a tab of its own, by address: the new tab's id, which the
    /// peek showing it flies into when the tab arrives.
    pub keeping: HashMap<String, String>,
    pub checking_closed: bool,
    pub quitting: bool,
    pub window_active: bool,
    pub system_dark: bool,
    /// `theme::version` the terminals were last coloured for (a preview or a new choice restyles them).
    pub theme_seen: Cell<u64>,
    /// The layout rect `[x, y, w, h]` of each node of the shown tab, from the last layout.
    pub rects: HashMap<String, [f32; 4]>,

    pub settings: Settings,
    /// The program icons rasterised so far, and device pixels per layout point (display scale
    /// times zoom) as the last frame drew at, which they are rasterised for.
    pub icons: Icons,
    pub pixel_scale: Cell<f32>,
    /// Where the scroll of the dialog's body that answers to the keys is: its offset, how far it can go and how tall it shows (`change::fence`).
    pub dialog_scroll: std::rc::Rc<Cell<[f32; 3]>>,
    /// Layout points the window's own controls take at the leading edge (the macOS traffic lights, 0 where
    /// there are none or in full screen), as the last view found them: the rail is as wide as they are.
    pub lights: Cell<f32>,
    /// Each space's avatar colour (`space_colors`).
    pub space_colors: crate::space_colors::SpaceColors,
    /// Per pane, how its frame last flew (`views::main_area::Flight`).
    pub flights: RefCell<HashMap<String, crate::views::main_area::Flight>>,
    /// Flights whose start has been drawn: the next poll lets them go to their spring.
    pub releases: Vec<rune::Live<[f32; 2]>>,
    pub settings_error: Option<String>,
    pub settings_stamp: Option<std::time::SystemTime>,
    pub keymap: Keymap,
    pub keys_problems: Vec<String>,
    pub keys_stamp: Option<std::time::SystemTime>,
    pub ui: Ui,
    pub ui_written: String,
    /// The Change views, by space (`change`): only for spaces on this computer, made when one is opened.
    pub changes: HashMap<String, crate::change::ChangeView>,
    /// Counts the loads of Change views: an answer for an older one is dropped.
    pub change_loads: u64,
    /// The Change view's search input.
    pub change_edit: rune::TextEdit,
    /// The note composer's text, under the line the note is written on.
    pub change_note_edit: rune::TextEdit,
    /// The prompt that asks the agent about lines of the change.
    pub change_ask_edit: rune::TextEdit,
    /// The repository search's input.
    pub change_grep_edit: rune::TextEdit,
    /// The file tree's filter field.
    pub change_tree_edit: rune::TextEdit,
    /// What a view's tree model stands in for where it has none (a `Tree` finds its model by a plain function of the state).
    pub change_tree_none: crate::change::tree::Model,
    /// The tree's width when its hairline was pressed, while it is dragged.
    pub tree_drag_from: Option<f32>,
    /// The height the player's code panel had when its boundary was pressed, while it is dragged.
    pub walk_drag_from: Option<f32>,
    /// The file jump's popover: open or not, its query and the row the keys are on (the kit's `Combobox`).
    pub change_picker: rune_kit::ComboboxState,
    /// The `next` Changes view's file jump (its field and lit row) and the whole-file buffer's fallback document (see `change::next::files`).
    pub next_files: crate::change::next::files::Next,
    /// The source picker's popover (see `change::commitpick`): open or not, its filter and the row the keys are on.
    pub change_commits: crate::change::commitpick::Pick,
    /// The classic Change view's Diff options menu (the kit's `Menu`) is open; the `next` view's menus are `opencode-ui`'s popups (`oc`).
    pub change_options_open: bool,
    /// The `next` Changes view's code view state for a space with no view, so a handler that outlives the view has something to read.
    pub next_none: opencode_code_view::diff::DiffDocState,
    /// The share of the code pane when the pointer went down on the `next` Play divider, while it is dragged.
    pub next_split_from: Option<f32>,
    /// The sub-bar's notices popover (see `change::notices`): closed, or open for a space (`change::notices::popover`).
    pub change_notices: crate::change::notices::popover::State,
    /// When the cursor of the Change view last moved and is not saved yet (`Tx::clock`).
    pub change_dirty: Option<f64>,
    /// What a space shows on its sidebar row of the change it has a session for, where its Change view is not open
    /// (`change::Chip`): read again off the UI thread each time its folder was looked at (`change_looks`).
    pub change_chips: HashMap<String, crate::change::Chip>,
    /// How many times each folder (as `folder_for` names it) of this computer has been looked at by `folders`: bumped by every answer,
    /// which comes when a commit, a checkout or a fetch moved the repository, and as the periodic look. A chip older than it is read again.
    pub change_looks: HashMap<String, u64>,
    /// What the Changes view's "Since…" sources know outside a view: which snapshots are being taken for which space (`change::since`).
    pub since: crate::change::since::Hub,
    /// The spaces that were told this run that files now count as viewed only when they are ticked (`change::ChangeView::unticked_reads`): once each.
    pub change_told_viewed: std::collections::HashSet<String>,
    /// The walkthrough instructions the app knows of: which repository each space is in, what applies to each repository, the dialog's text
    /// (`change::instructions`).
    pub instructions: crate::change::instructions::State,
    /// The review being sent, while its dialog is open (`change::send`).
    pub send: Option<crate::change::send::Sending>,
    /// What does the sending: the real one calls `glab`; a test or a scene holds one that touches nothing (`change::send::default_poster`).
    pub poster: crate::change::send::Poster,
    /// The merge request watcher: the request each space's branch has, found in the background (`requests`).
    pub requests: crate::requests::Watcher,
    /// When the person last typed in each terminal, and what was last typed for a space (`requests::tell`): what a question asked of the agent obeys.
    pub tell: crate::requests::tell::Teller,
    /// A person's own sends (ask the agent, send notes, Rewind's Send): the delivery machine's second origin and the question a refused one asks (`requests::send`).
    pub sends: crate::requests::send::Sends,
    /// What the "what rundr sees in this terminal" panel shows (`why_panel`).
    pub why: crate::why_panel::Panel,
    /// Automations: the engine, once the window opened it (`automations`).
    pub automations: Option<crate::automations::Automations>,
    /// Where the generator looks for `claude` (the whole `PATH` and `HOME` of its environment) instead of this process's: set from
    /// `RUNDR_TEST_CLAUDE_DIR` when the window is made, only for a scene or a test (`scenes::seam`), and by tests directly. `None` is
    /// the real thing, and what a normal launch always has (see `change::generate`).
    pub generate_env: Option<Vec<(String, String)>>,
    /// What a walkthrough run would use, found off the UI thread and kept for the session (`change::plan`): the Walkthrough card says it before a run.
    pub walk_plan: crate::change::plan::WalkPlan,
    /// The failure card's "Details" are open: the part of the reason after its first line (`change::genview::failure_text`).
    pub walk_details: bool,
    /// The voice that speaks a walkthrough's narration (`speech`).
    pub speech: crate::speech::Speech,
    pub tracker: Tracker,
    pub tracker_written: String,
    /// The terminal safety guards and the find bar (`term_safety`, `term_find`).
    pub safety: crate::term_safety::Safety,
    /// The window's tools that belong to no one view: frame rewind, tips, search in files, dictation (`toolbox`).
    pub toolbox: crate::toolbox::Toolbox,

    pub terms: HashMap<String, TermSlot>,
    /// The terminal shown in a pane in place of its own (`terminal.show`), by pane.
    pub swapped: HashMap<String, String>,
    pub overlays: Vec<Overlay>,
    pub palette: crate::views::palette::PaletteState,
    pub prompt: rune::TextEdit,
    pub machine_add: crate::machine_add::MachineAdd,
    /// The New worktree dialog: what it read of the repository, the form, and what git is doing (`worktree_dialog`).
    pub worktree: crate::worktree_dialog::State,
    /// Agent groups folded in the sidebar (`agents::Group::id`); a session's, as in herdr-app.
    pub folded_agents: HashSet<String>,
    /// What the unfolded agent rows count their times by (`activity`).
    pub activity_clock: crate::activity::Clock,
    pub toasts: crate::toasts::Toasts,
    /// What `opencode-ui`'s menu engine and toast stack keep for the window: the `next` Changes view's menus and toasts (`change::next::host`).
    pub oc: crate::change::next::host::OcHost,
    /// The Files panes of the spaces that have one open, and what decodes their pictures (`files`).
    pub files: crate::files::Files,
    /// The keys help's search field (the `next` view's help is a list that is found in by typing: `change::next::dialogs`).
    pub help_search: rune::TextEdit,
    /// The drags of tabs and panes: the machine, and where the last layout put what a drop can land on (`drag`).
    pub drag: crate::drag::Drags,
    /// The narrow window: what the view measured and the sidebar's drawer (`narrow`).
    pub narrow: crate::narrow::Narrow,
    /// Back and forward over the places visited (`nav`).
    pub nav: crate::nav::Nav,
    pub divider_drag: Option<DividerDrag>,
    pub tabs: rune_kit::shell::TabDragState,
    pub reorder: rune_kit::shell::Reorder,
    pub sidebar_drag_from: Option<f32>,
    /// The `where` label last written to the core for each terminal.
    pub written_where: HashMap<String, String>,
    /// What the command just run made, or why not (`run_as` reads it).
    pub reply: Option<Value>,
    /// Settings, the page of the main window (`settings_page`).
    pub page: crate::settings_page::Page,
    /// Automations, the other page of the main window (`autopage`).
    pub autos: crate::autopage::Page,
    /// Counts attaches: an answer for an older one is dropped.
    pub token: u64,
    /// The slot that has the keyboard.
    pub focused_key: Option<String>,
    pub next_poll: Instant,
    pub aged: Instant,
}

impl Rundr {
    pub fn new(host: Host) -> Rundr {
        crate::open_in::detect(&host);
        let settings_path = settings::file("settings.json");
        let (settings, settings_error) = match Settings::load(&settings_path) {
            Ok(s) => (s, None),
            Err(e) => (Settings::default(), Some(e)),
        };
        crate::theme::apply(&settings);
        let (keymap, keys_problems) = crate::keys::load();
        crate::change::keys::use_table(keymap.sequences.clone());
        let read = |name: &str| std::fs::read_to_string(settings::file(name)).ok();
        let mut ui: Ui = settings::load_json("ui.json").unwrap_or_default();
        ui.folded.retain(|id| id.starts_with("machine:"));
        let tracker: Tracker = settings::load_json("agents.json").unwrap_or_default();
        let initial_view = read("view.json").and_then(|s| serde_json::from_str(&s).ok());
        let wake = host.handle.clone();
        let wake_files = host.handle.clone();
        Rundr {
            icons: Icons::new(move || wake.update(|_, _| {})),
            pixel_scale: Cell::new(1.0),
            dialog_scroll: std::rc::Rc::new(Cell::new([0.0; 3])),
            lights: Cell::new(0.0),
            space_colors: crate::space_colors::SpaceColors::load(),
            flights: RefCell::new(HashMap::new()),
            releases: Vec::new(),
            folders: crate::folders::Folders::new(host.clone()),
            host,
            phase: Phase::Connecting,
            core: None,
            generation: 0,
            model: Model::default(),
            documents: {
                let mut local = Slot::default();
                local.connection(true, None, None);
                [(String::new(), local)].into()
            },
            documents_watching: false,
            initial_view,
            written_view: String::new(),
            live: HashMap::new(),
            live_addresses: Default::default(),
            machines: Vec::new(),
            cwds: HashMap::new(),
            folders_checked: HashMap::new(),
            listed_once: false,
            held: crate::spaces::Held::default(),
            born: RefCell::new(HashMap::new()),
            changing_terminals: HashSet::new(),
            keeping: HashMap::new(),
            checking_closed: false,
            quitting: false,
            window_active: true,
            system_dark: true,
            theme_seen: Cell::new(crate::theme::version()),
            rects: HashMap::new(),
            settings_stamp: settings::mtime(&settings_path),
            settings,
            settings_error,
            keys_stamp: settings::mtime(&settings::file("keys.json")),
            keymap,
            keys_problems,
            ui,
            ui_written: String::new(),
            changes: HashMap::new(),
            change_loads: 0,
            change_edit: rune::TextEdit::new(""),
            change_note_edit: rune::TextEdit::new(""),
            change_ask_edit: rune::TextEdit::new(""),
            change_grep_edit: rune::TextEdit::new(""),
            change_tree_edit: rune::TextEdit::new(""),
            change_tree_none: Default::default(),
            tree_drag_from: None,
            walk_drag_from: None,
            change_picker: Default::default(),
            change_commits: Default::default(),
            next_files: Default::default(),
            change_options_open: false,
            next_none: Default::default(),
            next_split_from: None,
            change_notices: Default::default(),
            change_dirty: None,
            change_chips: HashMap::new(),
            change_looks: HashMap::new(),
            since: Default::default(),
            change_told_viewed: Default::default(),
            instructions: Default::default(),
            requests: Default::default(),
            send: None,
            poster: crate::change::send::default_poster(),
            tell: Default::default(),
            sends: Default::default(),
            why: Default::default(),
            automations: None,
            generate_env: crate::change::generate::env_from_process(),
            walk_plan: Default::default(),
            walk_details: false,
            speech: Default::default(),
            tracker,
            tracker_written: String::new(),
            safety: Default::default(),
            toolbox: Default::default(),
            terms: HashMap::new(),
            swapped: HashMap::new(),
            overlays: Vec::new(),
            palette: Default::default(),
            prompt: rune::TextEdit::new(""),
            machine_add: Default::default(),
            worktree: Default::default(),
            folded_agents: HashSet::new(),
            activity_clock: Default::default(),
            toasts: Default::default(),
            oc: Default::default(),
            files: crate::files::Files::new(move || wake_files.update(|_, _| {})),
            help_search: rune::TextEdit::new(""),
            drag: Default::default(),
            narrow: Default::default(),
            nav: Default::default(),
            divider_drag: None,
            tabs: Default::default(),
            reorder: rune_kit::shell::Reorder::new().gap(2.0),
            sidebar_drag_from: None,
            written_where: HashMap::new(),
            reply: None,
            page: Default::default(),
            autos: Default::default(),
            token: 0,
            focused_key: None,
            next_poll: Instant::now(),
            aged: Instant::now(),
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
            rail_width(self.lights.get())
        } else if self.ui.sidebar_width < RAIL_BELOW {
            // Opened over the rail's width by the person (while a `next` Changes view is in front): it opens to the width it had.
            self.ui.wide_width
        } else {
            self.ui.sidebar_width
        }
    }

    /// What the sidebar takes of the window's width: nothing in a narrow window, where it is a drawer over the content.
    pub fn sidebar_taken(&self) -> f32 {
        if self.narrow.is_narrow() { 0.0 } else { self.sidebar_width() }
    }

    /// Whether a `next` Changes view is in front, which owns whether the sidebar is out: the rail unless the person opened it there.
    fn changes_owns_sidebar(&self) -> Option<bool> {
        (self.change_front().is_some() && self.changes_next()).then(|| self.ui.changes_sidebar.unwrap_or(false))
    }

    pub fn rail(&self) -> bool {
        // The drawer of a narrow window shows the whole sidebar.
        if self.narrow.is_narrow() {
            return false;
        }
        // The Settings page has the width: the sidebar is its rail while it is open.
        if self.page.open {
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
        if self.page.open {
            return;
        }
        // With a `next` Changes view in front the person's choice is about that state, and is remembered; the sidebar's usual width is not touched.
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
        self.ui.sidebar_width = width.clamp(SIDEBAR_MIN, SIDEBAR_MAX);
    }

    /// A resize drag ended: a width wider than the rail is the one the rail opens back to.
    pub fn finish_sidebar_drag(&mut self) {
        if !self.rail() {
            self.ui.wide_width = self.ui.sidebar_width;
        }
        self.save_ui();
    }

    pub fn save_ui(&mut self) {
        let text = serde_json::to_string_pretty(&self.ui).unwrap_or_default() + "\n";
        if text != self.ui_written && settings::write_atomic(&settings::file("ui.json"), &text) {
            self.ui_written = text;
        }
    }

    pub fn save_tracker(&mut self) {
        let text = serde_json::to_string_pretty(&self.tracker).unwrap_or_default() + "\n";
        if text != self.tracker_written && settings::write_atomic(&settings::file("agents.json"), &text) {
            self.tracker_written = text;
        }
    }

    pub fn toggle_folded(&mut self, id: &str) {
        if let Some(i) = self.ui.folded.iter().position(|f| f == id) {
            self.ui.folded.remove(i);
        } else {
            self.ui.folded.push(id.to_owned());
        }
        self.save_ui();
    }

    pub fn folded(&self, id: &str) -> bool {
        self.ui.folded.iter().any(|f| f == id)
    }

    pub fn dark(&self) -> bool {
        self.settings.theme.dark(self.system_dark)
    }

    /// Makes `keymap` the one the window answers to: its sequences too, which the Change views' sequencers read (`change::keys::use_table`).
    pub fn set_keymap(&mut self, keymap: crate::keys::Keymap) {
        crate::change::keys::use_table(keymap.sequences.clone());
        self.keymap = keymap;
    }

    pub fn close_overlay(&mut self) {
        self.overlays.pop();
    }

    /// Opens an overlay once (a second palette press doesn't stack another).
    pub fn open_overlay(&mut self, overlay: Overlay) {
        let same = |a: &Overlay, b: &Overlay| std::mem::discriminant(a) == std::mem::discriminant(b);
        if matches!(overlay, Overlay::Palette | Overlay::Help | Overlay::Machines | Overlay::AddMachine | Overlay::PasteGuard | Overlay::LinkConfirm) {
            self.overlays.retain(|o| !same(o, &overlay));
        }
        if matches!(overlay, Overlay::Instructions { .. }) {
            self.overlays.retain(|o| !matches!(o, Overlay::Instructions { .. }));
        }
        if matches!(overlay, Overlay::NewWorktree) {
            self.overlays.retain(|o| !matches!(o, Overlay::NewWorktree));
        }
        if matches!(overlay, Overlay::Peek { .. }) {
            self.overlays.retain(|o| !matches!(o, Overlay::Peek { .. }));
        }
        if matches!(overlay, Overlay::Help) {
            self.help_search = rune::TextEdit::new("");
        }
        self.overlays.push(overlay);
    }

    pub fn is_peeking(&self) -> Option<&str> {
        self.overlays.iter().rev().find_map(|o| match o {
            Overlay::Peek { address } => Some(address.as_str()),
            _ => None,
        })
    }
}
