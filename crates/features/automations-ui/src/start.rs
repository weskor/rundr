//! Starting the automation engine from the window, as one explicit machine: idle, starting (a worker is asking herdr-core for one), failed (and why).
//!
//! The window **ensures** an engine at launch (starts one if none runs, hands over from an older build) and the page's "Start the engine" does the same by hand. One ask at a time: a second while one
//! is being made is the same ask. A failure says why once, in a toast, and stays on the page until the engine runs.
//!
//! Pure: what the page saw (`needed`: no engine runs, or an older build does) and what the worker answered are in the events.

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Idle,
    /// A worker is starting (or handing over to) an engine.
    Starting,
    /// The last start failed: why.
    Failed { why: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The window (at launch, on the page's button, when it saw the engine gone) asks for an engine. `needed`: none runs, or the one that runs is an older build.
    Ask { needed: bool },
    /// The worker's answer: what it did, or why it could not.
    Answered(Result<String, String>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Start the worker that ensures the engine.
    Begin,
    /// Say it once.
    Toast(String),
}

impl State {
    pub fn is_starting(&self) -> bool {
        matches!(self, State::Starting)
    }

    pub fn failure(&self) -> Option<&str> {
        match self {
            State::Failed { why } => Some(why),
            _ => None,
        }
    }
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    let (next, effects) = match (state.clone(), event) {
        (State::Idle | State::Failed { .. }, Event::Ask { needed: true }) => (State::Starting, vec![Effect::Begin]),
        // It runs: a failure of before is forgotten.
        (State::Failed { .. }, Event::Ask { needed: false }) => (State::Idle, Vec::new()),
        (State::Starting, Event::Answered(Ok(_))) => (State::Idle, Vec::new()),
        (State::Starting, Event::Answered(Err(why))) => (State::Failed { why: why.clone() }, vec![Effect::Toast(format!("The automation engine could not be started: {why}"))]),
        (other, _) => (other, Vec::new()),
    };
    *state = next;
    effects
}
