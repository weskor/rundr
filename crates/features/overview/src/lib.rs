//! The Overview of the Changes view (STUDY 4.7): one page that says what a change is and where it stands: the request (its title, who and when, labels and reviewers, the state it is in), its checks, what people said
//! about the code (the review threads), its description and the commits of the change, and the change by kind of file. For every change, with a request or without one.
//!
//! What this crate is: the page's own state ([`State`]: the row with the cursor, the section the keys went to, the checks the person opened, a jump that waits for the layout), its keys ([`keys`]), how it is drawn
//! ([`view`]) and its scenes. What it reads is the model (`rundr_change::Change`: the commits, the threads, the load) and the request the window's watcher found; what a row opens in Review (a thread, a commit,
//! the uncommitted changes) and the system's opener are the window's, through [`OverviewHost`]. The rules for text that comes from a forge (the description, a thread's body, an address) are `rundr_change::safe`'s.
//!
//! The crate depends on the model, the UI foundation and the vendored OpenCode crates, and on no other feature.

#![forbid(unsafe_code)]

mod poses;
pub mod checks;
pub mod keys;
pub mod layout;
pub mod needs;
pub mod parts;
pub mod rail;
pub mod scenes;
pub mod state;
pub mod view;

use rundr_change::host::ChangeHost;
use rundr_change::request::RequestFacts;
use rundr_kernel::command::{internal, req};
use rundr_kernel::host::{Opener, SceneHost};
use rundr_kernel::registry::Area;
use rundr_settings::SettingsHost;
use rundr_ui::mermaid_view::{DiagramHost, Panes};
use rundr_ui::story::Registry;
use rundr_ui::window::Commands;
use rune::Tx;
pub use state::{Frame, Item, Section, State};

/// What the window keeps beside the model of each view for the Overview: the page's own state (the row with the cursor, the section the keys went to, where the last frame drew the page), and the
/// zoom of the diagrams of the description (the Read layout's are the same kind of state, in the same place).
pub trait OverviewViews: rundr_change::Views {
    fn overview(&self) -> &State;
    fn overview_mut(&mut self) -> &mut State;
    fn mermaid(&self) -> &Panes;
}

/// What the Overview asks of the window: what a row opens in Review (a thread, a commit, the uncommitted changes). The Change views come from `rundr_change::host::ChangeHost`, what the request
/// watcher found as data from `rundr_change::request::RequestFacts`, the request in the browser and "Try again" are commands (`rundr_ui::window::Commands`), an address that may be opened goes
/// to `rundr_kernel::host::Opener`, and the settings (the keymap, whether requests are watched) and the toast come with `SettingsHost`.
pub trait OverviewHost: ChangeHost<Views: OverviewViews> + RequestFacts + Commands + Opener + SettingsHost + DiagramHost + 'static {
    /// A thread of the discussion was pressed: shows it in Review, under its line.
    fn goto_thread(&mut self, space: &str, thread: usize, tx: &mut Tx);
    /// A commit was pressed: shows it as the view's source. The message says why it could not.
    fn pick_commit(&mut self, space: &str, sha: String, tx: &mut Tx) -> Result<(), String>;
    /// The uncommitted changes' row was pressed: shows them as the view's source.
    fn open_worktree(&mut self, space: &str, tx: &mut Tx);
}

/// What a scene arranges of the Overview's window (`rundr --scene change-overview…`): a Change view of the three-commit change, a request that is fixed data, and what the variant adds.
/// Never part of the runtime host.
pub trait OverviewScenes {
    fn scene_overview(&mut self, scene: scenes::Scene);
}

/// The page's own state and the diagrams' zoom for a space, which the window keeps in the view.
pub trait Pages: OverviewHost {
    fn overview(&self, space: &str) -> Option<&State> {
        self.view(space).map(|v| v.views.overview())
    }
    fn overview_mut(&mut self, space: &str) -> Option<&mut State> {
        self.view_mut(space).map(|v| v.views.overview_mut())
    }
    fn mermaid(&self, space: &str) -> Option<&Panes> {
        self.view(space).map(|v| v.views.mermaid())
    }
}
impl<H: OverviewHost> Pages for H {}

const SECTION: &[rundr_kernel::command::Arg] = &[req("section")];

/// Lists the feature: the command that scrolls the page to a section, and its scenes and its `look.sh` area.
pub fn register<H: OverviewScenes + SceneHost>(r: &mut Registry<H>) {
    r.poses_from(poses::POSES);
    r.command(internal("change.overview", SECTION, "In the Change view: show the overview scrolled to its \"description\", \"discussion\", \"checks\" or \"commits\", with the cursor on the first thread, check or commit. In the overview j and k scroll the page (or move the cursor once ]c has put it on a row), gg and G go to its ends, ]c and [c jump between the sections that are on the page, ] d and [ d move the cursor over the threads of the discussion, Enter acts on the row with the cursor (a thread on a line of the change shows it in Review, a check opens its page, a commit shows it in Review) and o opens the request in the browser."));
    scenes::register(r);
    r.area(Area {
        name: "overview",
        about: "the Changes view's Overview: the request, its checks, the discussion, the description and the commits",
        paths: &["crates/features/overview/"],
        scenes: &["change-overview", "change-overview-*", "change-discussion-overview", "change-caveats-overview", "overview-rich"],
        stories: &[],
    });
}
