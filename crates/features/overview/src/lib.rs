//! The Overview of the Changes view (STUDY 4.7): one page that says what a change is and where it stands: the request (its title, who and when, labels and reviewers, the state it is in), its checks, what people said
//! about the code (the review threads), its description and the commits of the change, and the change by kind of file. For every change, with a request or without one.
//!
//! What this crate is: the page's own state ([`State`]: the row with the cursor, the section the keys went to, the checks the person opened, a jump that waits for the layout), its keys ([`keys`]), how it is drawn
//! ([`view`]) and its scenes. What it reads is the model (`rundr_change::Change`: the commits, the threads, the load) and the request the window's watcher found; what a row opens in Review (a thread, a commit,
//! the uncommitted changes) and the system's opener are the window's, through [`OverviewHost`]. The rules for text that comes from a forge (the description, a thread's body, an address) are `rundr_change::safe`'s.
//!
//! The crate depends on the model, the UI foundation and the vendored OpenCode crates, and on no other feature.

#![forbid(unsafe_code)]

pub mod checks;
pub mod keys;
pub mod scenes;
pub mod state;
pub mod view;

use rundr_change::commitpick::Entry;
use rundr_change::request::Fetch;
use rundr_change::{Change, Mode};
use rundr_explain::forge::{ForgeError, RequestDetails, RequestInfo};
use rundr_kernel::command::{internal, req};
use rundr_kernel::host::SceneHost;
use rundr_kernel::registry::Area;
use rundr_settings::SettingsHost;
use rundr_ui::mermaid_view::{DiagramHost, Panes};
use rundr_ui::story::Registry;
use rune::Tx;
use std::time::Duration;
pub use state::{Frame, Item, Section, State};

/// Where a space's request stands as the window's watcher has it: what the last read of its details said, and the details it brought.
pub struct Facts<'a> {
    pub fetch: &'a Fetch,
    pub details: Option<&'a RequestDetails>,
}

/// What the Overview asks of the window, besides the settings (the keymap, whether requests are watched) and the toast.
pub trait OverviewHost: SettingsHost + DiagramHost + 'static {
    /// What the window keeps beside the model of each view (`rundr_change::Views`): not the Overview's business, but the model's type has it.
    type Views: rundr_change::Views;

    /// The Change view of `space`: the model the page lists the commits, the threads and the load of.
    fn change(&self, space: &str) -> Option<&Change<Self::Views>>;
    /// The page's own state for `space`, which the window keeps in the view.
    fn overview(&self, space: &str) -> Option<&State>;
    fn overview_mut(&mut self, space: &str) -> Option<&mut State>;
    /// The zoom of the diagrams of the description (the Read layout's are the same kind of state, in the same place).
    fn mermaid(&self, space: &str) -> Option<&Panes>;
    /// The commits as rows of the page: the picker's own entries without "All changes" and the snapshots (which are not commits).
    fn commit_rows(&self, space: &str, now_ms: u64) -> Vec<Entry>;

    /// What the last read of `space`'s request said and brought (`None`: nothing is known of the space).
    fn request_detail(&self, space: &str) -> Option<Facts<'_>>;
    /// The details of the request, when they were read.
    fn request_details_of(&self, space: &str) -> Option<&RequestDetails>;
    /// What the sidebar knows of the space's request.
    fn request_info(&self, space: &str) -> Option<&RequestInfo>;
    /// The words of the latest event of the request, while they are shown, and how long ago it happened.
    fn request_event(&self, space: &str) -> Option<(&str, Duration)>;
    /// The watcher's own trouble with the space (a rate limit, a login), if any.
    fn request_problem(&self, space: &str) -> Option<&ForgeError>;
    /// The request was not read 8 times in a row: it is not watched until a refresh asks again.
    fn request_given_up(&self, space: &str) -> bool;
    /// "Try again": reads the request once more (`requests.refresh`).
    fn refresh_requests(&mut self, tx: &mut Tx);

    /// A thread of the discussion was pressed: shows it in Review, under its line.
    fn goto_thread(&mut self, space: &str, thread: usize, tx: &mut Tx);
    /// A commit was pressed: shows it as the view's source. The message says why it could not.
    fn pick_commit(&mut self, space: &str, sha: String, tx: &mut Tx) -> Result<(), String>;
    /// Shows the view in `mode`.
    fn show_mode(&mut self, mode: Mode, tx: &mut Tx);
    /// The request's number in the header was pressed: opens it in the browser (`request.open`).
    fn open_request(&mut self, space: &str, tx: &mut Tx);
    /// The uncommitted changes' row was pressed: shows them as the view's source.
    fn open_worktree(&mut self, space: &str, tx: &mut Tx);
    /// Hands an address to the system's opener, as a link in a terminal is. The caller has decided that it may be opened (`rundr_change::safe::open_rule`).
    fn open_url(&mut self, url: &str);

    /// Puts the window in the state of an Overview scene (`rundr --scene change-overview…`): a Change view of the three-commit change, a request that is fixed data, and what the variant adds.
    fn scene_overview(&mut self, scene: scenes::Scene);
}

const SECTION: &[rundr_kernel::command::Arg] = &[req("section")];

/// Lists the feature: the command that scrolls the page to a section, and its scenes and its `look.sh` area.
pub fn register<H: OverviewHost + SceneHost>(r: &mut Registry<H>) {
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
