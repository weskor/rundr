//! The first-quit notice, as one explicit machine (OpenCode's `background-notice-machine`): the first time the window is closed while automations run on in the background, the person is told that
//! they keep running and where to turn that off. Pending until it is shown, owed when the window was closed in a way that could not hold it, showing while its dialog is open, done once it was.
//!
//! * The **Quit command** (`app.quit`) can be held: the dialog is shown and the quit waits for its button.
//! * The window's **close button** cannot be held (rune has no veto for it): the window goes, the notice is *owed*, and it is shown the next time the window opens.
//! * A person who has already turned "Keep automations running when rundr is closed" off has nothing to be told.
//! * Nothing to tell either where no engine runs or no automation is active: the quit goes on and the notice stays for another time.
//!
//! Pure: the setting and what runs are in the events. `Persist` is the driver's cue to write `ui.json`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum State {
    #[default]
    Pending,
    /// The window was closed with the notice due and could not hold it: it is shown at the next launch.
    Owed,
    /// The dialog is open.
    Showing,
    Done,
}

/// What the person has to be told, as the events say it: the setting is on, an engine runs (`engine`), an automation is active.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facts {
    pub keep: bool,
    pub engine: bool,
    pub active: bool,
}

impl Facts {
    fn due(self) -> bool {
        self.keep && self.engine && self.active
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The person quit with the Quit command.
    Quit(Facts),
    /// The window was closed without it (the close button).
    Closed(Facts),
    /// The window opened.
    Launch(Facts),
    /// The dialog's button that quits.
    Answered,
    /// The dialog's button that leaves it (shown at launch, nothing to hold).
    Dismissed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Show the dialog; `holds_quit`: the quit waits for it.
    Show { holds_quit: bool },
    /// Write `ui.json`.
    Persist,
    /// Quit now.
    Quit,
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    let (next, effects) = match (*state, event) {
        // Someone who turned it off has nothing to be told.
        (State::Pending | State::Owed, Event::Quit(f) | Event::Launch(f)) if !f.keep => (State::Done, vec![Effect::Persist]),
        (State::Pending | State::Owed, Event::Quit(f)) if f.due() => (State::Showing, vec![Effect::Show { holds_quit: true }]),
        (State::Owed, Event::Launch(f)) if f.due() => (State::Showing, vec![Effect::Show { holds_quit: false }]),
        (State::Pending, Event::Closed(f)) if f.due() => (State::Owed, vec![Effect::Persist]),
        // The quit that came while the dialog is open (or after it was dismissed without a button) is the person insisting: it goes.
        (State::Showing, Event::Quit(_) | Event::Answered) => (State::Done, vec![Effect::Persist, Effect::Quit]),
        (State::Showing, Event::Dismissed) => (State::Done, vec![Effect::Persist]),
        (other, _) => (other, Vec::new()),
    };
    *state = next;
    effects
}
