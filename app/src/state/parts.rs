//! The parts of the window's state that belong together and to nothing smaller. Each is a field of `Rundr`; what needs no window is in `rundr-shell` (`link`, `known`).

use crate::terms::TermSlot;
use crate::views::main_area::Flight;
use rundr_settings::keys::Keymap;
use rundr_settings::space_colors::SpaceColors;
use rundr_ui::program_icons::Icons;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::{Instant, SystemTime};

/// The window itself: in front or not, the look and the scale it was drawn in, and when its own turn is due.
pub struct Look {
    pub window_active: bool,
    /// The system's look as the last build was told it (`views::view` sets it first thing, so every view of a build reads the one `dark()`).
    pub system_dark: Cell<bool>,
    /// `theme::version` the terminals were last coloured for (a preview or a new choice restyles them).
    pub theme_seen: Cell<u64>,
    /// The program icons rasterised so far.
    pub icons: Icons,
    /// Device pixels per layout point (display scale times zoom) as the last frame drew at, which the icons are rasterised for.
    pub pixel_scale: Cell<f32>,
    /// Layout points the window's own controls take at the leading edge (the macOS traffic lights, 0 where there are none or in full screen), as the last view found them: the rail is as wide as they are.
    pub lights: Cell<f32>,
    /// When the once-a-second work is due (`sync::watch_files`).
    pub next_poll: Instant,
    /// When the agents list's ages last moved on.
    pub aged: Instant,
}

impl Look {
    pub fn new(icons: Icons) -> Look {
        Look {
            window_active: true,
            system_dark: Cell::new(true),
            theme_seen: Cell::new(rundr_ui::theme::version()),
            icons,
            pixel_scale: Cell::new(1.0),
            lights: Cell::new(0.0),
            next_poll: Instant::now(),
            aged: Instant::now(),
        }
    }
}

/// The sidebar's lists: what they hold back, fold and count by.
pub struct Lists {
    /// Which spaces the sidebar shows yet: a new one waits for its git facts (`rundr_shell::spaces::Held`).
    pub held: rundr_shell::spaces::Held,
    /// Each space's avatar colour (`space_colors`).
    pub colors: SpaceColors,
    /// Agent groups folded in the sidebar (`agents::Group::id`); a session's, as in herdr-app.
    pub folded_agents: HashSet<String>,
    /// What the unfolded agent rows count their times by (`activity`).
    pub clock: rundr_shell::activity::Clock,
}

impl Lists {
    pub fn new(colors: SpaceColors) -> Lists {
        Lists { held: Default::default(), colors, folded_agents: HashSet::new(), clock: Default::default() }
    }
}

/// What is on screen of the terminals.
#[derive(Default)]
pub struct Panes {
    pub terms: HashMap<String, TermSlot>,
    /// Counts attaches: an answer for an older one is dropped.
    pub token: u64,
    /// The slot that has the keyboard.
    pub focused_key: Option<String>,
    /// The terminal shown in a pane in place of its own (`terminal.show`), by pane.
    pub swapped: HashMap<String, String>,
    /// The layout rect `[x, y, w, h]` of each node of the shown tab, from the last layout.
    pub rects: HashMap<String, [f32; 4]>,
    /// Per pane, how its frame last flew.
    pub flights: RefCell<HashMap<String, Flight>>,
    /// Flights whose start has been drawn: the next poll lets them go to their spring.
    pub releases: Vec<rune::Live<[f32; 2]>>,
}

/// The overlays over the window, and what the ones the window draws itself hold.
pub struct Over {
    /// The overlays, in order, and where the keyboard goes when each closes (`overlay::machine`).
    pub overlays: crate::overlay::machine::State,
    /// The controls an overlay would return the keyboard to that the view found are not in the window: the next turn hears of them (`Rundr::overlays_turn`).
    pub gone: RefCell<Vec<String>>,
    /// The view drew overlays whose opener no turn had read yet (`Event::Drawn`).
    pub drawn: Cell<bool>,
    pub palette: crate::views::palette::PaletteState,
    pub prompt: rune::TextEdit,
    /// The keys help's search field (the Changes view's help is a list that is found in by typing: `views::dialogs`).
    pub help_search: rune::TextEdit,
    pub machine_add: crate::machine_add::MachineAdd,
    /// The New worktree dialog: what it read of the repository, the form, and what git is doing (`rundr_feature_worktree::dialog`).
    pub worktree: rundr_feature_worktree::dialog::State,
    /// Where the scroll of the dialog's body that answers to the keys is: its offset, how far it can go and how tall it shows (`change::fence`).
    pub dialog_scroll: Rc<Cell<[f32; 3]>>,
}

impl Over {
    pub fn new() -> Over {
        Over {
            overlays: Default::default(),
            gone: Default::default(),
            drawn: Default::default(),
            palette: Default::default(),
            prompt: rune::TextEdit::new(""),
            help_search: rune::TextEdit::new(""),
            machine_add: Default::default(),
            worktree: rundr_feature_worktree::dialog::State::new(crate::hosts::default_git()),
            dialog_scroll: Default::default(),
        }
    }
}

/// The tab strip: the drag of its tabs, and the card over one under the pointer.
#[derive(Default)]
pub struct Strip {
    pub tabs: rune_kit::shell::TabDragState,
    pub preview: rundr_ui::tab_preview::Machine,
}

/// settings.json as it was last read: why it was not applied, and its stamp.
pub struct SettingsFile {
    pub error: Option<String>,
    pub stamp: Option<SystemTime>,
}

/// keys.json as it was last read: the keymap the window answers to, its problems, and its stamp.
pub struct Keys {
    pub map: Keymap,
    pub problems: Vec<String>,
    pub stamp: Option<SystemTime>,
}

/// What was last written of the window's own files: the same text is not written again.
#[derive(Default)]
pub struct Written {
    pub ui: String,
    pub tracker: String,
}
