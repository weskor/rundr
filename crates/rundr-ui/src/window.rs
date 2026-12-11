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

/// The three panels of a space's side region (`app/src/side`): the Changes view, the Files pane and what an agent shows (`docs/agent-panel.md`). They open beside the terminals; a space has one region, holding at most one of each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Panel {
    Changes,
    Files,
    Agent,
}

impl Panel {
    /// Every panel, in the order the region's strip draws their tabs.
    pub const ALL: [Panel; 3] = [Panel::Changes, Panel::Files, Panel::Agent];

    /// The word a command or a script uses for it.
    pub fn word(self) -> &'static str {
        match self {
            Panel::Changes => "changes",
            Panel::Files => "files",
            Panel::Agent => "agent",
        }
    }

    pub fn parse(word: &str) -> Option<Panel> {
        Panel::ALL.into_iter().find(|p| p.word() == word)
    }
}

/// What a panel's feature asks of the side region the window keeps (`app/src/side`): whether its panel is the one shown, whether the keyboard is in the region, and the two verbs that open
/// it and close it. The region is the window's (one machine for every panel); a panel never sets its own state.
pub trait Panels {
    /// The selected space, when `panel` is the panel in front of its region and the region is shown (beside the terminals or maximised).
    fn panel_front(&self, panel: Panel) -> Option<&str>;
    /// The keyboard is in the region: the panel in front takes the keys, no terminal does.
    fn panel_keys(&self) -> bool;
    /// How wide the panel in front is laid out, in points (0 before its first layout): what its own breakpoints are measured against.
    fn panel_width(&self) -> f32;
    /// Opens `panel` for `space` (the selected one) in the region and brings it in front, with the keyboard.
    fn panel_show(&mut self, panel: Panel, space: &str, tx: &mut Tx);
    /// Closes `panel`'s tab of the selected space (the region too, when it was the last).
    fn panel_close(&mut self, panel: Panel, tx: &mut Tx);
}
