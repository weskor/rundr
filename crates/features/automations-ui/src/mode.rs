//! What the Automations page is doing, as one explicit state machine (the rule in `docs/architecture.md`): **Closed** (not in front), **Browsing** the list and the inspector, **Editing** one automation (a new one
//! has no id), asking whether to **Discard** an edit that was changed, asking to **Delete**, to **Run** one now (with a sample event), **Trying** one (what it would do, nothing sent), **Describing** a new one to an agent, showing a run's whole **Output**, or asking to
//! **Forget** a workspace's overrides and state. [`step`] reads no clock and does no I/O: the page turns what a person did into an [`Event`] and carries out the [`Effect`]s that come back.
//!
//! Whether the form was changed is not kept here: the page reads it off the draft and says it in [`Event::Close`], so it is never a second copy that can drift.

/// What the page is doing.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum State {
    /// The page is not in front (Settings, the panes or the Changes view are).
    #[default]
    Closed,
    Browsing,
    /// The editor is open: for the automation `id`, or a new one.
    Editing { id: Option<String> },
    /// Closing a changed form: keep editing, or throw the changes away.
    Discarding { id: Option<String> },
    /// "Delete automation": waiting for the confirmation.
    Deleting { id: String },
    /// "Run now": which sample event, and which workspace (a global automation is in several).
    Running { id: String, sample: usize, workspace: Option<String> },
    /// A run's whole last output, in a dialog.
    Output { id: String },
    /// "Forget this workspace's automation data": waiting for the confirmation.
    Forgetting { workspace: String },
    /// "Try it": what the automation would do on a sample of its event, shown. Nothing is sent.
    Trying { id: String, sample: usize },
    /// "New automation": the person says in words what they want, for an agent to make.
    Describing,
    /// "Resume" of an automation that presses Enter: waiting for the person to confirm that the agent then acts without them.
    Resuming { id: String },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// "New automation": it is described to an agent.
    Describe,
    /// The description was sent to the agent.
    Described,
    /// "Set up by hand": the empty form.
    New,
    /// "Try it" on an automation.
    AskTry { id: String },
    /// "Edit" on an automation.
    Edit { id: String },
    /// The editor was asked to close (Cancel, Escape, the back button): `dirty` is whether the form differs from what it was opened with.
    Close { dirty: bool },
    /// "Keep editing" in the discard question.
    Keep,
    /// "Discard changes".
    Discard,
    /// The form was saved.
    Saved,
    AskDelete { id: String },
    ConfirmDelete,
    AskRun { id: String, workspace: Option<String> },
    PickSample(usize),
    PickWorkspace(String),
    ConfirmRun,
    ShowOutput { id: String },
    AskForget { workspace: String },
    ConfirmForget,
    /// "Resume" on an automation that presses Enter: asked first, since the agent then acts without the person.
    AskResume { id: String },
    ConfirmResume,
    /// Escape or the scrim of a question: nothing is done.
    Dismiss,
    /// The page was opened (from the sidebar, the palette, a menu, a key): it starts on the list.
    Open,
    /// The page was closed: a question is forgotten and so is an edit that was not saved.
    Leave,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Open the form for this automation (none: a new one).
    OpenEditor(Option<String>),
    CloseEditor,
    /// Send what the person described to the agent they chose.
    AskAgent,
    /// Work out what the automation would do on this sample.
    Try { id: String, sample: usize },
    Delete(String),
    RunNow { id: String, sample: usize, workspace: Option<String> },
    Forget(String),
    /// Resume an automation that presses Enter, after the person said they know what that means.
    Resume(String),
    /// Give the keyboard back to this element.
    Focus(String),
}

/// The element a closed editor or dialog hands the keyboard back to: the row of the automation it was about, else the page's "New automation".
fn back_to(id: Option<&str>) -> Effect {
    Effect::Focus(match id {
        Some(id) => format!("auto-row-{id}"),
        None => "automations-new".to_owned(),
    })
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    let taken = std::mem::take(state);
    let (next, effects) = match (taken, event) {
        (State::Browsing, Event::Describe) => (State::Describing, Vec::new()),
        (State::Describing, Event::Described) => (State::Browsing, vec![Effect::AskAgent, back_to(None)]),
        (State::Describing, Event::Dismiss) => (State::Browsing, vec![back_to(None)]),
        (State::Browsing, Event::AskTry { id }) => (State::Trying { id: id.clone(), sample: 0 }, vec![Effect::Try { id, sample: 0 }]),
        (State::Trying { id, .. }, Event::PickSample(sample)) => (State::Trying { id: id.clone(), sample }, vec![Effect::Try { id, sample }]),
        (State::Trying { id, .. }, Event::Dismiss) => {
            let focus = back_to(Some(&id));
            (State::Browsing, vec![focus])
        }
        (State::Browsing | State::Describing, Event::New) => (State::Editing { id: None }, vec![Effect::OpenEditor(None)]),
        (State::Browsing, Event::Edit { id }) => (State::Editing { id: Some(id.clone()) }, vec![Effect::OpenEditor(Some(id))]),
        (State::Editing { id }, Event::Close { dirty: false }) => {
            let focus = back_to(id.as_deref());
            (State::Browsing, vec![Effect::CloseEditor, focus])
        }
        (State::Editing { id }, Event::Close { dirty: true }) => (State::Discarding { id }, Vec::new()),
        (State::Editing { id }, Event::Saved) => {
            let focus = back_to(id.as_deref());
            (State::Browsing, vec![Effect::CloseEditor, focus])
        }
        (State::Discarding { id }, Event::Keep | Event::Dismiss) => (State::Editing { id }, Vec::new()),
        (State::Discarding { id }, Event::Discard) => {
            let focus = back_to(id.as_deref());
            (State::Browsing, vec![Effect::CloseEditor, focus])
        }
        (State::Browsing, Event::AskDelete { id }) => (State::Deleting { id }, Vec::new()),
        (State::Deleting { id }, Event::ConfirmDelete) => (State::Browsing, vec![Effect::Delete(id), Effect::Focus("auto-list".to_owned())]),
        (State::Deleting { id }, Event::Dismiss) => {
            let focus = back_to(Some(&id));
            (State::Browsing, vec![focus])
        }
        (State::Browsing, Event::AskRun { id, workspace }) => (State::Running { id, sample: 0, workspace }, Vec::new()),
        (State::Running { id, workspace, .. }, Event::PickSample(sample)) => (State::Running { id, sample, workspace }, Vec::new()),
        (State::Running { id, sample, .. }, Event::PickWorkspace(w)) => (State::Running { id, sample, workspace: Some(w) }, Vec::new()),
        (State::Running { id, sample, workspace }, Event::ConfirmRun) => {
            let focus = back_to(Some(&id));
            (State::Browsing, vec![Effect::RunNow { id, sample, workspace }, focus])
        }
        (State::Running { id, .. }, Event::Dismiss) => {
            let focus = back_to(Some(&id));
            (State::Browsing, vec![focus])
        }
        (State::Browsing, Event::ShowOutput { id }) => (State::Output { id }, Vec::new()),
        (State::Output { id }, Event::Dismiss) => {
            let focus = back_to(Some(&id));
            (State::Browsing, vec![focus])
        }
        (State::Browsing, Event::AskForget { workspace }) => (State::Forgetting { workspace }, Vec::new()),
        (State::Forgetting { workspace }, Event::ConfirmForget) => (State::Browsing, vec![Effect::Forget(workspace)]),
        (State::Forgetting { .. }, Event::Dismiss) => (State::Browsing, Vec::new()),
        (State::Browsing, Event::AskResume { id }) => (State::Resuming { id }, Vec::new()),
        (State::Resuming { id }, Event::ConfirmResume) => {
            let focus = back_to(Some(&id));
            (State::Browsing, vec![Effect::Resume(id), focus])
        }
        (State::Resuming { id }, Event::Dismiss) => {
            let focus = back_to(Some(&id));
            (State::Browsing, vec![focus])
        }
        (_, Event::Open) => (State::Browsing, Vec::new()),
        (_, Event::Leave) => (State::Closed, Vec::new()),
        (other, _) => (other, Vec::new()),
    };
    *state = next;
    effects
}
