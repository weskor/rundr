//! What Review asks of the window, as traits named for what each is. [`ReviewHost`] is what the window is to Review (its state, the Change views' map, the keys of the view, Open in); the rest
//! of what Review needs is a capability of its own: the request watcher ([`ReviewRequests`], and the facts it holds as data: `rundr_change::request::RequestFacts`), the agents a question
//! reaches ([`ReviewAgents`]), the dialogs on the overlay stack ([`ReviewDialogs`]), the other two modes of the view ([`ReviewModes`]) and, for a scene only, [`ReviewScenes`]. What
//! Review shares with the Walkthrough and the Overview is declared once, below the features: the Change views (`rundr_change::host::ChangeHost`), the effects (`rundr_ui::window`), the
//! system's opener (`rundr_kernel::host::Opener`).

use crate::{CV, State};
use rundr_automations::ask::{Agent, Choice, Payload};
use rundr_change::host::ChangeHost;
use rundr_change::request::RequestFacts;
use rundr_change::tellnotes::Preview;
use rundr_kernel::host::Opener;
use rundr_settings::SettingsHost;
use opencode_ui::popup::PopupHost;
use rundr_ui::dialog::DialogHost;
use rundr_ui::window::Effects;
use rune::Tx;

/// Where a right-click in the Changes view is, for the Open in menu: a file's header in the diff (by its number), a file or folder of the tree (by its path), or what the pointer is on in the code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenSpot {
    File(usize),
    Path(String),
    Pointer,
}

/// What the window keeps beside the model of each view for Review (the code view's documents), and what the model asks of it (`rundr_change::Views`).
pub trait ReviewViews: rundr_change::Views {
    fn review(&self) -> &crate::codeview::State;
    fn review_mut(&mut self) -> &mut crate::codeview::State;
    /// Whether the test seams are honoured (a scene, or the window's own tests): a snapshot's time reads the same on every machine then.
    fn seams_allowed(&self) -> bool;
    /// The Overview's cursor is on a check or a commit (its page is Overview's: Review only needs to know, and to let go of it).
    fn overview_has_cursor(&self) -> bool;
    fn clear_overview_cursor(&mut self);
}

/// What the window is to Review. Each method is there for a call site of this crate.
pub trait ReviewHost:
    ChangeHost<Views: ReviewViews> + RequestFacts + ReviewRequests + ReviewAgents + crate::sends::ReviewSends + ReviewDialogs + ReviewModes + Effects + Opener + SettingsHost + DialogHost + PopupHost
{
    /// The window-level state of Review.
    fn review(&self) -> &State;
    fn review_mut(&mut self) -> &mut State;
    /// The whole map of the Change views: a view of a commit takes the place of the range's (see `commits`), and an option reaches every view.
    fn views_map(&mut self) -> &mut std::collections::HashMap<String, CV<Self>>;
    /// A view made for a load (`load_id`) as the window makes them: its remembered mode and cursor, its options.
    fn change_fresh_view(&self, load_id: u64) -> CV<Self>;
    /// Counts a load of a Change view and gives its number: an answer for an older one is dropped.
    fn next_load(&mut self) -> u64;
    /// The sidebar's chips of the spaces whose view is not open were counted under a setting that changed: they are read again.
    fn forget_chips(&mut self);
    /// The folder of a space on this computer (the folder its focused terminal is in, else the one the space was made in).
    fn folder_for(&self, space: &str) -> String;
    /// Something floats over the view (an overlay, the header's menu, the notices): the keys and the dwell are not the view's.
    fn window_floats(&self) -> bool;
    /// The menu of what Open in offers for a place in the Changes view, at the press.
    fn open_in_menu(&mut self, spot: OpenSpot, at: [f32; 2], tx: &mut Tx);
    /// The view closes, or takes a key (the list of the notes popover has the keys of the view), and the sequencer reads a key.
    fn close_change(&mut self, tx: &mut Tx);
    fn change_key(&mut self, ev: &rune::KeyEvent, tx: &mut Tx) -> bool;
    fn change_sequence(&mut self, space: &str, ev: &rune::KeyEvent, tx: &mut Tx) -> bool;
}

/// What sending a review needs of the request watcher besides its facts: read the request's details now, read every request again, who the account is on a forge.
pub trait ReviewRequests {
    /// Wants the space's details read (`unread`: nothing has asked for them yet) and starts the reads that are due.
    fn read_request_details(&mut self, space: &str, unread: bool);
    /// `requests.refresh`: look at every space now; the words say why it could not.
    fn refresh_requests(&mut self) -> Result<(), String>;
    /// The account's login on `host`, once it was asked for (the first read of a request on it asks).
    fn request_viewer(&self, host: &str) -> Option<String>;
}

/// The agents of a space and how a text reaches one (typed into its terminal, copied where it has none): Ask and telling the agent about the notes share them with the Files pane.
pub trait ReviewAgents {
    fn ask_agents(&self, space: &str) -> Vec<Agent>;
    fn ask_deliver(&mut self, space: &str, agent: &Agent, text: String, payload: Payload, tx: &mut Tx);
    fn ask_deliver_as(&mut self, space: &str, agent: &Agent, text: String, payload: Payload, copied: &str, tx: &mut Tx);
    fn ask_unreachable(&mut self, choice: &Choice, text: String, tx: &mut Tx);
    fn ask_unreachable_as(&mut self, choice: &Choice, text: String, copied: &str, tx: &mut Tx);
    fn set_main_agent(&mut self, space: &str, agent: &Agent);
    /// A toast with one button, "Show terminal", for the terminal at `address`.
    fn toast_open(&mut self, title: &str, body: &str, address: Option<String>);
    /// The icon of an agent's program, as the window draws it.
    fn agent_icon(&self, nk: &rune_kit::Kit, name: &str, tint: bool, size: f32, color: rune::Color) -> rune::El;
}

/// The dialogs Review opens on the window's overlay stack: the preview of telling the agent about the notes, and the review being sent.
pub trait ReviewDialogs {
    fn open_tell_notes(&mut self, preview: Box<Preview>);
    fn tell_notes(&self) -> Option<&Preview>;
    fn tell_notes_mut(&mut self) -> Option<&mut Preview>;
    fn finish_tell_notes(&mut self);
    fn cancel_tell_notes(&mut self);
    fn open_send_dialog(&mut self);
    fn finish_send_dialog(&mut self);
    fn cancel_send_dialog(&mut self);
}

/// What Review asks of the other two modes of the view: the Walkthrough's player goes to a step, says whether it is the Read layout and where that page's cursor is; the Overview scrolls to its
/// discussion and opens an address from the forge's text.
pub trait ReviewModes {
    fn walk_goto(&mut self, n: usize, tx: &mut Tx);
    fn walk_read(&self) -> WalkRead;
    fn change_jump_step(&mut self, n: usize, tx: &mut Tx);
    fn goto_discussion(&mut self, space: &str, tx: &mut Tx);
    fn change_open_link(&mut self, url: &str, host: &str);
}

/// What the Walkthrough's Read layout says of itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WalkRead {
    /// The front view shows the Read layout of the Walkthrough.
    pub reading: bool,
    /// The excerpt and the line in it that the Read page's cursor is on.
    pub line: Option<(usize, u32)>,
}

/// What a scene arranges of Review's window (`rundr --scene change-review`): the window builds the state (it owns the model of spaces, the fixtures' views, the request watcher and the agents
/// these scenes put data in). Never part of the runtime host.
pub trait ReviewScenes {
    fn scene(&mut self, scene: crate::scenes::Scene);
}
