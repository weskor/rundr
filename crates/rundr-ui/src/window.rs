//! What a feature asks the window to start or keep, as the features that draw the Changes view share it: run a command of the table, open a menu under an element, start a thread, write
//! `ui.json` and `settings.json`. Each is an effect: the feature says what it wants, the window does it (and says nothing back but through the thread's way home or the pick's callback).

use crate::post::Work;
use opencode_ui::popup::Menu;
use rune::Tx;

/// Runs a command of the window's table: what a button, a key or a row of a feature does when the work is the window's (`change.walk`, `requests.refresh`, `app.settings`).
pub trait Commands {
    fn run(&mut self, command: &str, args: serde_json::Value, tx: &mut Tx);
}

/// The rest of what a feature asks the window to start or keep.
pub trait Effects: Commands + Sized + 'static {
    /// Opens `menu` under the element keyed `anchor`; `pick` gets the id of the row chosen, or none when the menu closed some other way.
    fn show_menu(&mut self, menu: Menu, anchor: &str, tx: &mut Tx, pick: impl FnOnce(&mut Self, Option<&str>, &mut Tx) + 'static);
    /// Runs `work` on a thread of its own, named `name` (git, a forge's CLI, the model CLI are started there); it is given the way back to the window's thread.
    fn spawn(&self, name: &str, work: Work<Self>);
    /// Writes `ui.json` (a moment later, once): what the view remembers of the person's place.
    fn save_ui(&mut self);
    /// Writes `settings.json`.
    fn write_settings(&mut self);
}
