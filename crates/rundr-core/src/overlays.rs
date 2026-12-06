//! The window's overlays as one explicit state machine (the rule in `docs/architecture.md`): what is open, in what order, and who gets the keyboard when each one
//! closes. The palette, the keys help, the machines, the confirm and rename dialogs, the peek, the walkthrough instructions, the send review and the other previews
//! are layers of one stack; the last holds the keyboard.
//!
//! Opening a layer records where the keyboard was: **a control that holds it** ([`Back::To`]), **nothing** ([`Back::Nothing`]) or, once that control has gone from the
//! window, **the view's root** ([`Back::Root`]: [`SINK`], the element focus rests on, which takes no key). Closing one that was on top leaves a return owed to its
//! opener ([`Left`]), and it is made when the turn ends ([`Event::Turn`]), so
//!
//! - an overlay that opens in the turn that closed another (a command of the palette that asks to confirm) goes back to what the first one went back to, not to
//!   the first one's own field, which is gone by then;
//! - one opened from a drawn menu goes back to where the menu itself was opened: the menu hands the keyboard to the root before the pick runs, and what the pick
//!   opens remembers that;
//! - a layer that closes because its work was done ([`How::Done`]: a command ran, a send ended, a terminal went away) asks for nothing: where the keyboard goes
//!   is that work's to say, and a late request of ours would take it from a pane the command just focused;
//! - a control that is not in the window any more ([`Event::Gone`], heard from the view that draws the window) is not asked for: its layers go back to the root,
//!   never to a neighbour that happens to take Enter or Space.
//!
//! No state here is a flag beside the stack: `Open` cannot be empty, and a return that is owed is part of the state that owes it.

/// The element focus rests on when a menu closes: 1 pt, never in the Tab order, no ring, and with no handler of its own, so a key goes on to the view's.
pub const SINK: &str = "oc-focus-sink";

/// Which overlay, apart from what it holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Palette,
    Help,
    Machines,
    AddMachine,
    Confirm,
    Prompt,
    Peek,
    Instructions,
    SendReview,
    PasteGuard,
    LinkConfirm,
    NewWorktree,
    TellNotes,
    FindFiles,
    SendRefused,
    HeldEdit,
    Queue,
    WhyTerminal,
}

impl Kind {
    /// Whether a second one stacks over the first: two questions can be asked in turn (a confirmation, then another). Every other overlay is one of a kind: opening it
    /// again brings it to the top and it keeps the opener it had.
    pub fn stacks(self) -> bool {
        matches!(self, Kind::Confirm | Kind::Prompt)
    }
}

/// Where the keyboard goes when a layer closes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Back {
    /// The layer opened in this turn: what held the keyboard is read when the turn ends.
    Unseen,
    /// The layer was drawn before a turn read its opener (the keyboard may be in it already): not known, and nothing is asked of it when it closes.
    Lost,
    /// A control held it (the element's key).
    To(String),
    /// Nothing held it.
    Nothing,
    /// What held it is gone, or has no key to ask for: the view's root.
    Root,
}

#[derive(Clone, Debug)]
pub struct Layer<O> {
    pub overlay: O,
    pub back: Back,
}

/// How a layer closed: whether anything was done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// Escape, the cross, a press outside, a Cancel: nothing was done, so the keyboard is the opener's again.
    Cancelled,
    /// Its work was done (a button ran a command, a send ended, a terminal went away): the work decides where the keyboard goes.
    Done,
}

/// The layer on top that closed in this turn: the opener it had, and whether it is owed the keyboard. What opens before the turn ends takes over the opener.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Left {
    pub back: Back,
    pub how: How,
}

#[derive(Clone, Debug)]
pub enum State<O> {
    /// Nothing is open.
    Closed { left: Option<Left> },
    /// One or more layers, `top` holding the keyboard over `below` (the first is the oldest). `left` as above: a layer over `top` has just closed.
    Open { below: Vec<Layer<O>>, top: Layer<O>, left: Option<Left> },
}

impl<O> Default for State<O> {
    fn default() -> State<O> {
        State::Closed { left: None }
    }
}

#[derive(Clone, Debug)]
pub enum Event<O> {
    /// An overlay opens, on top.
    Open(O),
    /// The topmost overlay of `kind` closes (its owner says which: a press on its own Cancel, a send that ended).
    Close { kind: Kind, how: How },
    /// Escape, the cross or a press outside while no owner of its own was asked: the layer on top closes.
    Dismiss,
    /// The control `key` is not in the window any more (the view that draws it looked and it is not there).
    Gone(String),
    /// The layers that opened in this turn go back to `Back`, known without asking what holds the keyboard (a drawn menu's pick: the view's root).
    From(Back),
    /// The view drew the overlays (the layers whose opener is not read yet were drawn before any turn could).
    Drawn,
    /// The end of the turn (the window's poll): which control holds the keyboard now. A layer opened in this turn learns its opener, and a return that is owed is made.
    Turn { focused: Option<String> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// The keys help opens with its search empty.
    ResetHelp,
    /// The keyboard goes back to the control with this key.
    Return(String),
    /// The keyboard goes back to nobody: nothing held it.
    Blur,
    /// The keyboard goes to the view's root ([`SINK`]).
    Root,
}

impl<O> State<O>
where
    for<'a> Kind: From<&'a O>,
{
    pub fn is_empty(&self) -> bool {
        matches!(self, State::Closed { .. })
    }

    /// The layers, the oldest first.
    pub fn layers(&self) -> impl DoubleEndedIterator<Item = &Layer<O>> {
        let (below, top): (&[Layer<O>], Option<&Layer<O>>) = match self {
            State::Closed { .. } => (&[], None),
            State::Open { below, top, .. } => (below, Some(top)),
        };
        below.iter().chain(top)
    }

    /// The overlays, the oldest first; the last holds the keyboard.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &O> {
        self.layers().map(|l| &l.overlay)
    }

    /// Whether the end of a turn has anything to do: a layer that has not seen its opener, or a return that is owed.
    pub fn wants_turn(&self) -> bool {
        let owed = match self {
            State::Closed { left } | State::Open { left, .. } => left.is_some(),
        };
        owed || self.unseen()
    }

    /// A layer is open whose opener no turn has read yet.
    pub fn unseen(&self) -> bool {
        self.layers().any(|l| l.back == Back::Unseen)
    }

    pub fn last(&self) -> Option<&O> {
        match self {
            State::Closed { .. } => None,
            State::Open { top, .. } => Some(&top.overlay),
        }
    }

    /// The window starts over: every overlay goes and nothing is owed (a scene, a test).
    pub fn clear(&mut self) {
        *self = State::default();
    }

    /// The controls the layers will return the keyboard to, for the view's look at whether they are still in the window.
    pub fn openers(&self) -> Vec<&str> {
        let owed = match self {
            State::Closed { left } | State::Open { left, .. } => left.as_ref().map(|l| &l.back),
        };
        self.layers().map(|l| &l.back).chain(owed).filter_map(|b| if let Back::To(key) = b { Some(key.as_str()) } else { None }).collect()
    }

    /// The control the layer that has just closed gives the keyboard back to, if it was a control: what a command that the closed question runs asks about the question's own opener
    /// (never about a layer that is still open: [`Self::openers`] has those too).
    pub fn owed_opener(&self) -> Option<&str> {
        match self {
            State::Closed { left } | State::Open { left, .. } => left.as_ref().and_then(|l| if let Back::To(key) = &l.back { Some(key.as_str()) } else { None }),
        }
    }

    /// The layers, the oldest first, to change what one holds.
    pub fn layers_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut Layer<O>> {
        let layers: Vec<&mut Layer<O>> = match self {
            State::Closed { .. } => Vec::new(),
            State::Open { below, top, .. } => below.iter_mut().chain(std::iter::once(top)).collect(),
        };
        layers.into_iter()
    }

    /// Hears `event`; what it asks for.
    pub fn send(&mut self, event: Event<O>) -> Vec<Effect> {
        step(self, event)
    }

    fn into_parts(self) -> (Vec<Layer<O>>, Option<Left>) {
        match self {
            State::Closed { left } => (Vec::new(), left),
            State::Open { mut below, top, left } => {
                below.push(top);
                (below, left)
            }
        }
    }

    fn from_parts(mut layers: Vec<Layer<O>>, left: Option<Left>) -> State<O> {
        match layers.pop() {
            None => State::Closed { left },
            Some(top) => State::Open { below: layers, top, left },
        }
    }
}

/// What a control that held the keyboard is as an opener: a keyed control to ask for by key, or the root where it has no key (`#n`: an unkeyed element) or is the root.
pub fn opener_of(focused: Option<String>) -> Back {
    match focused {
        None => Back::Nothing,
        Some(key) if key == SINK || key.starts_with('#') => Back::Root,
        Some(key) => Back::To(key),
    }
}

pub fn step<O>(state: &mut State<O>, event: Event<O>) -> Vec<Effect>
where
    for<'a> Kind: From<&'a O>,
{
    let (mut layers, mut left) = std::mem::take(state).into_parts();
    let mut effects = Vec::new();
    match event {
        Event::Open(overlay) => {
            let kind = Kind::from(&overlay);
            if kind == Kind::Help {
                effects.push(Effect::ResetHelp);
            }
            // A second of a kind that does not stack takes the first one's place and its opener; an overlay opened in the turn that closed another takes that one's.
            let was = if kind.stacks() { None } else { layers.iter().rposition(|l| Kind::from(&l.overlay) == kind).map(|i| layers.remove(i).back) };
            let back = was.or_else(|| left.take().map(|l| l.back)).unwrap_or(Back::Unseen);
            left = None;
            layers.push(Layer { overlay, back });
        }
        Event::Close { kind, how } => {
            if let Some(i) = layers.iter().rposition(|l| Kind::from(&l.overlay) == kind) {
                let top = i + 1 == layers.len();
                let closed = layers.remove(i);
                if top {
                    left = Some(Left { back: closed.back, how });
                }
            }
        }
        Event::Dismiss => {
            if let Some(closed) = layers.pop() {
                left = Some(Left { back: closed.back, how: How::Cancelled });
            }
        }
        Event::Gone(key) => {
            let gone = |back: &mut Back| {
                if *back == Back::To(key.clone()) {
                    *back = Back::Root;
                }
            };
            layers.iter_mut().for_each(|l| gone(&mut l.back));
            left.iter_mut().for_each(|l| gone(&mut l.back));
        }
        Event::From(back) => layers.iter_mut().filter(|l| l.back == Back::Unseen).for_each(|l| l.back = back.clone()),
        // The view drew the layers before any turn read their opener: the keyboard may be in them already, so what held it before is not known.
        Event::Drawn => layers.iter_mut().filter(|l| l.back == Back::Unseen).for_each(|l| l.back = Back::Lost),
        Event::Turn { focused } => {
            for layer in layers.iter_mut().filter(|l| l.back == Back::Unseen) {
                layer.back = opener_of(focused.clone());
            }
            if let Some(Left { back, how: How::Cancelled }) = left.take() {
                match back {
                    Back::To(key) => effects.push(Effect::Return(key)),
                    Back::Nothing => effects.push(Effect::Blur),
                    Back::Root => effects.push(Effect::Root),
                    // Never shown, or the keyboard was already in it when the poll came: there is nothing to give back that rune's own return does not.
                    Back::Unseen | Back::Lost => {}
                }
            }
        }
    }
    *state = State::from_parts(layers, left);
    effects
}

#[cfg(test)]
#[path = "overlays_tests.rs"]
mod tests;
