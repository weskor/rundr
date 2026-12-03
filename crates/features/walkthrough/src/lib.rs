//! The Walkthrough mode of the Changes view: a lesson over the change, read (the Read layout: one page a step, its excerpts, the notes under their lines) or played (the Play layout: the narration, the code
//! pane and the figure), its steps and rest, the figures it draws, and what makes one: the run of the model CLI and the person's own instructions for it.
//!
//! What this crate is: the layouts' own state ([`View`] for each view, [`State`] for the window), their keys and polls, how they are drawn, the generation's driver and its dialog, and the scenes. What
//! it reads is the model (`rundr_change::Change`: the lesson, the player's clock, the coverage). What belongs to the window, or to Review, is asked through [`WalkHost`]: the keyboard's focus, the
//! speech, the menus, the cards under a line of code and showing a step's code in Review.
//!
//! The crate depends on the model, the UI foundation and the vendored OpenCode crates, and on no other feature.

#![forbid(unsafe_code)]

pub mod diagram;
pub mod excerpt;
pub mod generate;
pub mod instructions;
pub mod pan;
pub mod plan;
pub mod play;
pub mod playback;
pub mod read;
pub mod readview;
pub mod rest;
pub mod scenes;
pub mod stale;
pub mod state;
pub mod states;
pub mod stepsview;
pub mod view;
pub mod walkview;

use rundr_change::Change;
use rundr_settings::SettingsHost;
use rundr_ui::dialog::DialogHost;
use rundr_ui::mermaid_view::DiagramHost;
use opencode_ui::popup::PopupHost;
use rundr_kernel::command::{Arg, cmd, opt, req, unkeyed};
use rundr_kernel::registry::Area;
use rundr_ui::story::Registry;
use rune::Tx;
pub use state::State;
pub use view::View;

/// What the window keeps beside the model of each view for the Walkthrough, and what the model asks of it (`rundr_change::Views`).
pub trait WalkViews: rundr_change::Views {
    fn walk(&self) -> &View;
    fn walk_mut(&mut self) -> &mut View;
    /// The zoom of each diagram drawn from a fence of a step's narration or the description.
    fn mermaid(&self) -> &rundr_ui::mermaid_view::Panes;
    fn mermaid_mut(&mut self) -> &mut rundr_ui::mermaid_view::Panes;
    /// How long a manually arrived step is shown before its lines count as seen (a test seam of the window: `rundr_change::walk::dwell_from`).
    fn dwell_secs(&self) -> f64;
}

/// The Change view of a host.
pub type CV<H> = Change<<H as WalkHost>::Views>;

/// What the Walkthrough asks of the window, besides the settings, the toast and the dialogs. Each method is there for a call site of this crate.
pub trait WalkHost: SettingsHost + DialogHost + DiagramHost + PopupHost + Sized + 'static {
    type Views: WalkViews;

    /// The window-level state of the Walkthrough.
    fn walk(&self) -> &State;
    fn walk_mut(&mut self) -> &mut State;
    /// The Change view of `space` (only for a space on this computer, made when its Changes view is opened).
    fn view(&self, space: &str) -> Option<&CV<Self>>;
    fn view_mut(&mut self, space: &str) -> Option<&mut CV<Self>>;
    /// Every Change view, by space.
    fn views(&self) -> impl Iterator<Item = (&String, &CV<Self>)>;
    fn views_mut(&mut self) -> impl Iterator<Item = (&String, &mut CV<Self>)>;

    /// The space whose Change view is in front.
    fn change_front(&self) -> Option<&str>;
    /// The space is on another machine: its repository is not read here.
    fn change_is_remote(&self, space: &str) -> bool;
    /// This run is a headless scene (`--scene`): it starts no model CLI and waits for a simulated run.
    fn scene_run(&self) -> bool;
    /// Whether the window is active and nothing floats over the view (a dialog, a menu, a picker): what lets a dwell run and rows count as read.
    fn view_is_free(&self) -> bool;
    /// The space the sidebar has selected, and whether the model of spaces lists `space`.
    fn active_space(&self) -> Option<String>;
    fn space_exists(&self, space: &str) -> bool;

    /// A button runs a command of the table (`change.walk`, `change.generate`, `app.settings`).
    fn run(&mut self, command: &str, args: serde_json::Value, tx: &mut Tx);
    /// The front view's cursor and mode are written into `ui.json`, to be saved a moment later.
    fn change_remember(&mut self, tx: &mut Tx);
    /// What `ui.json` keeps of the Play divider (the share of the code pane), and saving it.
    fn walk_split(&self) -> Option<f32>;
    fn set_walk_split(&mut self, share: Option<f32>);
    fn save_ui(&mut self);
    /// The mode `ui.json` keeps for `space` (what its view restores to) is `mode`, and it is saved.
    fn remember_mode(&mut self, space: &str, mode: rundr_change::Mode);
    /// Writes `settings.json` (the layout, the map, the narration are remembered).
    fn write_settings(&mut self);
    /// The note composer's text field, which the excerpts' composer shares with Review's.
    fn note_edit(&self) -> &rune::TextEdit;
    fn note_edit_mut(&mut self) -> &mut rune::TextEdit;

    /// The narration's voice: the speech follows the player (`speech_sync`) and says whether the system can speak at all.
    fn speech_sync(&mut self, tx: &mut Tx);
    fn speech_available(&self) -> bool;
    /// Whether this system speaks at all (macOS only: the narration's speaker button is drawn only where it does).
    fn speech_supported(&self) -> bool;

    /// Opens `menu` under the element keyed `anchor`; `pick` gets the id of the row chosen, or none.
    fn show_menu(&mut self, menu: opencode_ui::popup::Menu, anchor: &str, tx: &mut Tx, pick: impl FnOnce(&mut Self, Option<&str>, &mut Tx) + 'static);
    /// Runs `work` on a thread of its own, named `name` (the model CLI is started there); it is given the way back to the window's thread.
    fn spawn(&self, name: &str, work: rundr_ui::post::Work<Self>);

    /// The dialogs the Walkthrough opens on the window's overlay stack: the replace confirmation and the instructions of a repository.
    fn open_replace_confirm(&mut self);
    fn open_instructions_dialog(&mut self, name: String, repo_key: String);
    fn finish_instructions_dialog(&mut self);
    /// Escape or Cancel in the instructions dialog: it closes and writes nothing.
    fn cancel_instructions_dialog(&mut self);

    /// What the Walkthrough asks Review to show (Review moves its own cursor): the first line of step `n`'s excerpt, the header of file `f`, the rest's first file, the step the player is on, and excerpt `i`
    /// of step `n`. They say why they could not.
    fn show_step(&mut self, space: &str, n: usize, tx: &mut Tx) -> bool;
    fn open_file_in_review(&mut self, space: &str, f: usize, now: f64, tx: &mut Tx) -> bool;
    fn open_rest_in_review(&mut self, space: &str, now: f64, tx: &mut Tx) -> Result<(), String>;
    fn open_in_review(&mut self, space: &str, now: f64, tx: &mut Tx) -> Result<(), String>;
    fn open_excerpt_in_review(&mut self, space: &str, n: usize, i: usize, now: f64, tx: &mut Tx) -> Result<(), String>;
    /// A step was chosen in a list (Review shows it, Walkthrough mode goes to it), a commit's step (Walkthrough on a commit's view), the view goes to `mode`, and the closing summary opens.
    fn change_step(&mut self, n: usize, tx: &mut Tx);
    fn change_commit_step(&mut self, n: usize, tx: &mut Tx);
    fn change_mode(&mut self, mode: rundr_change::Mode, tx: &mut Tx);
    fn open_summary(&mut self, tx: &mut Tx);
    /// "Ask the agent" about a step's words (Review's prompt): the question text and whether it has a reference.
    fn ask_the_agent(&mut self, space: &str, text: String, with_words: bool, tx: &mut Tx);
    /// The code view's state of excerpt `i` of the view of `space`; where there is none, an empty one (the window keeps it: a borrow of the view and of the empty one are two fields of it).
    fn excerpt_doc(&self, space: &str, i: usize) -> &opencode_code_view::diff::DiffDocState;
    fn excerpt_doc_mut(&mut self, space: &str, i: usize) -> &mut opencode_code_view::diff::DiffDocState;
    /// The cards that hang under a line of an excerpt (the composer, a saved note, a thread): Review draws them, as it draws them under a line of the diff.
    fn line_card(&self, p: &opencode_ui::palette::Pal, space: &str, at: rundr_change::rows::Row) -> rune::El;
    /// Puts the window in the state of a Walkthrough scene (`rundr --scene change-walk…`).
    fn scene(&mut self, scene: scenes::Scene);
}

/// The traits whose methods the Walkthrough's files (and the window that composes it) call: import it with `use rundr_feature_walkthrough::prelude::*`.
/// The extension traits whose methods the window calls on its state and on a view (the host traits themselves are the window's to import where it implements them: two features' hosts share method names).
pub mod traits {
    pub use crate::excerpt::ExcerptExt;
    pub use crate::generate::GenerateActs;
    pub use crate::instructions::InstructionsActs;
    pub use crate::pan::{PanActs, PanExt};
    pub use crate::plan::PlanActs;
    pub use crate::play::PlayActs;
    pub use crate::playback::{PlaybackActs, PlaybackExt};
    pub use crate::read::{ReadActs, ReadExt};
    pub use crate::rest::{RailExt, RestActs, RestActs2};
    pub use crate::stale::StaleActs;
    pub use crate::stepsview::StepsviewActs;
    pub use rundr_change::Views as _;
}

/// Everything the crate's own files use: the traits and the host.
pub mod prelude {
    pub use crate::traits::*;
    pub use crate::excerpt::ExcerptExt;
    pub use crate::generate::GenerateActs;
    pub use crate::instructions::InstructionsActs;
    pub use crate::pan::{PanActs, PanExt};
    pub use crate::plan::PlanActs;
    pub use crate::play::PlayActs;
    pub use crate::playback::{PlaybackActs, PlaybackExt};
    pub use crate::read::{ReadActs, ReadExt};
    pub use crate::rest::{RailExt, RestActs, RestActs2};
    pub use crate::stale::StaleActs;
    pub use crate::stepsview::StepsviewActs;
    pub use crate::{CV, WalkHost, WalkViews};
    pub use rundr_change::{Change, Views as _};
}

const SPACE: &[Arg] = &[opt("space")];
const CONFIRMED: &[Arg] = &[opt("confirmed")];
const TO: &[Arg] = &[req("to")];

/// Lists the feature: its commands and their palette entries, its scenes and its `look.sh` areas.
pub fn register<H: WalkHost + rundr_kernel::host::SceneHost>(r: &mut Registry<H>) {
    scenes::register(r);
    r.area(Area { name: "diagrams", about: "the walkthrough's diagrams: the stage, the pan, the caps", paths: &["crates/features/walkthrough/src/diagram", "crates/features/walkthrough/src/pan.rs", "crates/rundr-ui/src/mermaid"], scenes: &["*-read-diagram*", "*-overview-diagram"], stories: &[] });
    r.area(Area {
        name: "walkthrough",
        about: "the walkthrough: player, steps, read, rest, generating, stale and failed",
        paths: &["crates/features/walkthrough/", "crates/rundr-change/src/walk", "crates/rundr-change/src/steps.rs", "crates/rundr-change/src/rest.rs", "crates/rundr-change/src/generate", "crates/rundr-change/src/plan", "app/src/speech/"],
        scenes: &["change-walk*", "change-read*", "change-rest", "change-steps*", "change-spaces-steps", "change-generating", "change-plan", "change-stale-walk", "change-auth-failed", "change-replace-confirm", "read-rich-*"],
        stories: &[],
    });
    r.command(cmd("change.instructions", SPACE, "Open the dialog for the walkthrough instructions of a space's repository (default: the selected space), your own text for how its walkthroughs are written: emphasis and ordering only, never the layout or which files are covered. It is kept in rundr's own folder, never in the repository, and replaces the global instructions of the Settings page for this repository. No key is bound to it; nothing here makes a walkthrough."));
    r.command(unkeyed("change.generate", CONFIRMED, "In the Change view: make the walkthrough of the change with claude (a subscription login). With one already there it asks first; it is replaced only if the new one passes its checks. No key is bound to it."));
    r.command(cmd("change.walk", TO, "In the Walkthrough: \"layout\" (the layout of Walkthrough mode, Read or Play; `v`; \"layout-read\" and \"layout-play\" choose one; remembered), \"map\" (the Read layout's Map opens or folds; `d`, remembered), \"steps\" (the steps' dropdown where the card is too narrow for the rail; `s`), \"up\" and \"down\" (the arrows: a step inside the list the Read page's cursor is in; in the player they scroll the code), \"play\" (play or pause; in Read, speak the step or pause it, where the system speaks), \"next\" and \"previous\" step (in Read, page), \"replay\" the step, \"faster\" and \"slower\" (\"speed\": the next speed), \"mute\" (speak the narration or not; `m` does it in the player), \"open\" the step in Review (in Read, what has the cursor: an excerpt, an also-file), \"pan-left\", \"pan-right\", \"pan-up\" and \"pan-down\" (move the diagram 64 points when it is larger than its stage), \"recentre\" (back to the step's focus), \"code-grow\" and \"code-shrink\" (the code panel three rows taller or shorter; `=` and `-`) and \"code-auto\" (the code panel as the layout gives it, `\\`); in Review \"here\": back to the step that owns the hunk under the cursor."));
    r.palette("Walkthrough instructions for this repository\u{2026}", "change.instructions", Some("change.close"));
    r.palette("Generate walkthrough", "change.generate", Some("change.instructions"));
    r.palette("Toggle Read and Play layout", "change.walk:layout", Some("change.discussion"));
    r.palette("Read layout", "change.walk:layout-read", Some("change.walk:layout"));
    r.palette("Play layout", "change.walk:layout-play", Some("change.walk:layout-read"));
    r.palette("Toggle the map in the Read layout", "change.walk:map", Some("change.walk:layout-play"));
}
