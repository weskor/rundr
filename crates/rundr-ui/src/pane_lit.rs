//! Which pane headers have their revealed group (zoom, split, "Pane menu": `pane::header`) built, as one explicit state machine (the rule in `docs/architecture.md`): **Rest**, the
//! pointer in a header (**Pointer**), the keyboard in one (**Keys**), both (**Both**), and **Menu**: a pane's menu is open, and that pane's group stays built until it closes, whatever
//! the pointer and the keys do. The menu is placed by key on the group's "Pane menu" button and rune presents an overlay whose anchor is not in the tree nowhere; the pointer leaves
//! the header on its way to the menu's rows, and the keyboard moves into the menu, so without **Menu** the anchor would go the moment the menu opened.
//!
//! Rune gives a hidden `group_opacity(0)` member the presses of its group's rect (it ties hits to the group's rect, not to what is drawn), so a press aimed at a header's title would land on a
//! button nobody could see: the group is built only for a header that is lit, and a header at rest has none.
//!
//! The pointer and the keys go on being tracked under an open menu (`Menu::under`), so the header is as it was, for where they are then, when the menu closes. [`step`] has no effects: the
//! view asks [`State::shows`] while it is built, and a handler's change to the state is what builds it again.

/// What lights the headers.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum State {
    #[default]
    Rest,
    /// The pointer is in the header of this pane.
    Pointer(String),
    /// The keyboard is in the header of this pane (the focus is on, or inside, it).
    Keys(String),
    /// The pointer is in one header and the keyboard in one (the same, or two).
    Both { pointer: String, keys: String },
    /// The menu of `pane` is open; `under` is what the pointer and the keys light as they go on (never a `Menu`).
    Menu { pane: String, under: Box<State> },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The pointer entered (`inside`) or left the header of `pane`. A leave of a header the pointer is no longer in is not news (a pointer moved to another header first).
    Pointer { pane: String, inside: bool },
    /// The keyboard entered or left the header of `pane`; likewise.
    Keys { pane: String, inside: bool },
    /// The menu of `pane` opened (from its "Pane menu" button).
    MenuOpened(String),
    /// The menu of `pane` closed, by a pick or any other way. A close of a menu that is not the one open is not news.
    MenuClosed(String),
}

impl State {
    /// Whether the header of pane `id` builds its revealed group.
    pub fn shows(&self, id: &str) -> bool {
        match self {
            State::Rest => false,
            State::Pointer(p) | State::Keys(p) => p == id,
            State::Both { pointer, keys } => pointer == id || keys == id,
            State::Menu { pane, under } => pane == id || under.shows(id),
        }
    }

    /// The pointer's header and the keyboard's, of a state that is not a `Menu`.
    fn parts(self) -> (Option<String>, Option<String>) {
        match self {
            State::Rest | State::Menu { .. } => (None, None),
            State::Pointer(p) => (Some(p), None),
            State::Keys(k) => (None, Some(k)),
            State::Both { pointer, keys } => (Some(pointer), Some(keys)),
        }
    }

    fn of(pointer: Option<String>, keys: Option<String>) -> State {
        match (pointer, keys) {
            (None, None) => State::Rest,
            (Some(p), None) => State::Pointer(p),
            (None, Some(k)) => State::Keys(k),
            (Some(pointer), Some(keys)) => State::Both { pointer, keys },
        }
    }
}

/// One transition: the new state is written to `state`.
pub fn step(state: &mut State, event: Event) {
    match (std::mem::take(state), event) {
        (State::Menu { pane, mut under }, moved @ (Event::Pointer { .. } | Event::Keys { .. })) => {
            // `under` is never a `Menu`: this recursion is one level deep.
            step(&mut under, moved);
            *state = State::Menu { pane, under };
        }
        (State::Menu { under, .. }, Event::MenuOpened(pane)) => *state = State::Menu { pane, under },
        (State::Menu { pane, under }, Event::MenuClosed(closed)) => *state = if pane == closed { *under } else { State::Menu { pane, under } },
        (rest, Event::MenuOpened(pane)) => *state = State::Menu { pane, under: Box::new(rest) },
        (rest, Event::MenuClosed(_)) => *state = rest,
        (rest, Event::Pointer { pane, inside }) => {
            let (pointer, keys) = rest.parts();
            let pointer = if inside { Some(pane) } else { pointer.filter(|p| *p != pane) };
            *state = State::of(pointer, keys);
        }
        (rest, Event::Keys { pane, inside }) => {
            let (pointer, keys) = rest.parts();
            let keys = if inside { Some(pane) } else { keys.filter(|k| *k != pane) };
            *state = State::of(pointer, keys);
        }
    }
}

#[cfg(test)]
#[path = "pane_lit_tests.rs"]
mod tests;
