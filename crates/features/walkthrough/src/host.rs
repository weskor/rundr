//! What the Walkthrough asks of the window, as traits named for what each is. [`WalkHost`] is what the window is to the Walkthrough (its state, the keyboard's rule, the note field it shares with
//! Review); the rest is a capability of its own: showing the code in Review ([`WalkReview`]), the narration's voice ([`WalkSpeech`]), the dialogs on the overlay stack ([`WalkDialogs`]) and, for
//! a scene only, [`WalkScenes`]. What it shares with Review and the Overview is declared once, below the features: the Change views (`rundr_change::host::ChangeHost`) and the effects
//! (`rundr_ui::window`).

use crate::State;
use rundr_change::host::ChangeHost;
use rundr_change::rows::Row;
use opencode_ui::palette::Pal;
use opencode_ui::popup::PopupHost;
use rundr_settings::SettingsHost;
use rundr_ui::dialog::DialogHost;
use rundr_ui::mermaid_view::DiagramHost;
use rundr_ui::window::Effects;
use rune::Tx;

/// What the window keeps beside the model of each view for the Walkthrough, and what the model asks of it (`rundr_change::Views`).
pub trait WalkViews: rundr_change::Views {
    fn walk(&self) -> &crate::View;
    fn walk_mut(&mut self) -> &mut crate::View;
    /// The zoom of each diagram drawn from a fence of a step's narration or the description.
    fn mermaid(&self) -> &rundr_ui::mermaid_view::Panes;
    fn mermaid_mut(&mut self) -> &mut rundr_ui::mermaid_view::Panes;
    /// How long a manually arrived step is shown before its lines count as seen (a test seam of the window: `rundr_change::walk::dwell_from`).
    fn dwell_secs(&self) -> f64;
}

/// What the window is to the Walkthrough. Each method is there for a call site of this crate.
pub trait WalkHost: ChangeHost<Views: WalkViews> + Effects + WalkReview + WalkSpeech + WalkDialogs + SettingsHost + DialogHost + DiagramHost + PopupHost {
    /// The window-level state of the Walkthrough.
    fn walk(&self) -> &State;
    fn walk_mut(&mut self) -> &mut State;
    /// Whether the window is active and nothing floats over the view (a dialog, a menu, a picker): what lets a dwell run and rows count as read.
    fn view_is_free(&self) -> bool;
    /// The Play divider is at `share` of the width (`None`: where it started), and `ui.json` keeps it.
    fn set_walk_split(&mut self, share: Option<f32>);
    /// The note composer's text field, which the excerpts' composer shares with Review's.
    fn note_edit(&self) -> &rune::TextEdit;
    fn note_edit_mut(&mut self) -> &mut rune::TextEdit;
}

/// What the Walkthrough asks Review to show (Review moves its own cursor and draws what hangs under a line of code): the first line of step `n`'s excerpt, the header of file `f`, the rest's first
/// file, the step the player is on, excerpt `i` of step `n`, the cards under a line of an excerpt, and the prompt of "Ask the agent". They say why they could not.
pub trait WalkReview {
    fn show_step(&mut self, space: &str, n: usize, tx: &mut Tx) -> bool;
    fn open_file_in_review(&mut self, space: &str, f: usize, now: f64, tx: &mut Tx) -> bool;
    fn open_rest_in_review(&mut self, space: &str, now: f64, tx: &mut Tx) -> Result<(), String>;
    fn open_in_review(&mut self, space: &str, now: f64, tx: &mut Tx) -> Result<(), String>;
    fn open_excerpt_in_review(&mut self, space: &str, n: usize, i: usize, now: f64, tx: &mut Tx) -> Result<(), String>;
    /// A step was chosen in a list (Review shows it, Walkthrough mode goes to it), a commit's step (Walkthrough on a commit's view), and the closing summary opens.
    fn change_step(&mut self, n: usize, tx: &mut Tx);
    fn change_commit_step(&mut self, n: usize, tx: &mut Tx);
    fn open_summary(&mut self, tx: &mut Tx);
    /// "Ask the agent" about a step's words (Review's prompt): the question text and whether it has a reference.
    fn ask_the_agent(&mut self, space: &str, text: String, with_words: bool, tx: &mut Tx);
    /// The cards that hang under a line of an excerpt (the composer, a saved note, a thread): Review draws them, as it draws them under a line of the diff.
    fn line_card(&self, p: &Pal, space: &str, at: Row) -> rune::El;
}

/// What the system can say of the narration's voice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Voice {
    /// This system speaks at all (macOS only: the narration's speaker button is drawn only where it does).
    pub supported: bool,
    /// The voice is ready now.
    pub available: bool,
}

/// The narration's voice: the speech follows the player (AVSpeech stays in the window).
pub trait WalkSpeech {
    fn speech_sync(&mut self, tx: &mut Tx);
    fn voice(&self) -> Voice;
}

/// The dialogs the Walkthrough opens on the window's overlay stack: the replace confirmation and the instructions of a repository.
pub trait WalkDialogs {
    fn open_replace_confirm(&mut self);
    fn open_instructions_dialog(&mut self, name: String, repo_key: String);
    fn finish_instructions_dialog(&mut self);
    /// Escape or Cancel in the instructions dialog: it closes and writes nothing.
    fn cancel_instructions_dialog(&mut self);
}

/// What a scene arranges of the Walkthrough's window (`rundr --scene change-walk…`). Never part of the runtime host.
pub trait WalkScenes {
    fn scene(&mut self, scene: crate::scenes::Scene);
}
