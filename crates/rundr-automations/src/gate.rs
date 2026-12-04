//! Why a message is not sent, in words and in kinds, and what a refusal offers.
//!
//! herdr-core does the sending (`terminal.send`: it waits for the person's draft, holds keys pressed during the delivery, refuses a program that is blocked, and with `if` refuses one that is not
//! at rest); rundr's part is what it says about a refusal. A refusal has a [`Cause`], and what the page and the dialogs offer depends only on it ([`Cause::offers`], [`options`]):
//!
//! * an **automation** that is refused waits for the terminal to be at rest and says why in its row;
//! * a **person's** send that is refused sends nothing and asks: the answer is what [`options`] offers for that cause (copy the text, send it anyway where rundr merely cannot tell what the
//!   terminal is, cancel). Never `force`: a program that is blocked is refused, whoever asked.
//!
//! Why "send anyway" exists at all, and when: a typed character can answer what is on screen (a `2` picks the second option of a numbered dialog, a `y` confirms), so it is never offered where
//! something asks the person. It is offered where rundr merely cannot tell (a program that never reported a status to the core, a terminal that is not a known agent): those are the cases where
//! the core has no word to go by.
//!
//! No I/O.

use serde::{Deserialize, Serialize};

/// What a terminal that asks the person is asking.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ask {
    /// The agent reported `blocked` for a permission.
    Permission,
    /// ... for a question.
    Question,
    /// ... for a sign-in.
    SignIn,
    /// ... with no kind.
    Answer,
    /// The agent reported an error and may be waiting.
    Failed,
    /// The screen shows options to choose from.
    Choice,
    /// The screen shows a question to confirm.
    Confirm,
    /// The screen asks for a password or a code.
    Secret,
    Pager,
    Editor,
}

/// Why a message is not sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cause {
    /// Something on the terminal asks the person: sent text could answer it.
    Asks(Ask),
    /// The agent is working (the core's status word), or `done` rather than idle.
    Working,
    /// rundr cannot tell what the terminal is doing: the core has no status word for it, or one rundr does not know.
    Unknown,
    /// The terminal is not a known agent.
    NotAgent,
    /// An automation's minute between messages has not passed.
    Gap,
    /// A call failed: trying again may work.
    Retry,
    /// The terminal cannot be reached (its machine is not connected, the core is not, there is no agent terminal).
    Away,
}

/// Why a message is not sent, and in the words of a row ("Claude Code is asking a question").
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Why {
    pub cause: Cause,
    pub words: String,
    /// What to do about it, where rundr knows (a terminal that never reports: [`crate::integration`]).
    pub hint: Option<String>,
}

impl Why {
    pub fn new(cause: Cause, words: impl Into<String>) -> Why {
        Why { cause, words: words.into(), hint: None }
    }

    pub fn hinted(mut self, hint: Option<String>) -> Why {
        self.hint = hint;
        self
    }
}

impl std::fmt::Display for Why {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.words)
    }
}

/// What a person's send may be answered with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// Copy the text to the clipboard instead.
    pub copy: bool,
    /// Send it anyway.
    pub anyway: bool,
}

/// What a refusal of a person's send offers, by why it was refused.
pub const fn options(cause: Cause) -> Options {
    Options {
        copy: true,
        anyway: match cause {
            // Sending cannot answer anything: rundr only cannot tell.
            Cause::Unknown | Cause::NotAgent => true,
            Cause::Asks(_) | Cause::Working | Cause::Gap | Cause::Retry | Cause::Away => false,
        },
    }
}

/// What the Automations page offers for a message that waits, by why it waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offers {
    /// "Deliver now": delivery could succeed if it were tried again right now.
    pub deliver_now: bool,
    /// "Show terminal": the person can do something there (answer, look).
    pub show_terminal: bool,
}

impl Cause {
    pub const fn offers(self) -> Offers {
        match self {
            Cause::Gap | Cause::Retry | Cause::Working => Offers { deliver_now: true, show_terminal: false },
            Cause::Asks(_) | Cause::Unknown | Cause::NotAgent => Offers { deliver_now: false, show_terminal: true },
            Cause::Away => Offers { deliver_now: false, show_terminal: false },
        }
    }
}

impl Ask {
    /// The one thing the terminal is asking, as a predicate: "is asking a question".
    pub const fn predicate(self) -> &'static str {
        match self {
            Ask::Permission => "is asking for permission",
            Ask::Question => "is asking a question",
            Ask::SignIn => "needs you to sign in",
            Ask::Answer => "is waiting for your answer",
            Ask::Failed => "reported an error and may be waiting for you",
            Ask::Choice => "is asking you to choose",
            Ask::Confirm => "is asking you to confirm",
            Ask::Secret => "is asking for a password",
            Ask::Pager => "is showing a pager",
            Ask::Editor => "is showing an editor",
        }
    }
}

impl Cause {
    /// The first line of the dialog a refused send asks: what rundr sees, in plain words. `subject` is who it is about ("Claude Code in herdr-core", "This terminal").
    pub fn headline(self, subject: &str) -> String {
        match self {
            Cause::Asks(ask) => format!("{subject} {}", ask.predicate()),
            Cause::Working => format!("{subject} is working"),
            Cause::Unknown => "herdr-core has no status for this terminal, so rundr cannot tell what it is doing".to_owned(),
            Cause::NotAgent => "This terminal is not a known agent".to_owned(),
            Cause::Gap => "A message was sent less than a minute ago".to_owned(),
            Cause::Retry => "Sending did not work a moment ago".to_owned(),
            Cause::Away => "This terminal cannot be reached".to_owned(),
        }
    }

    /// The second line: what was done about it, and what the person can do.
    pub fn detail(self) -> &'static str {
        match self {
            Cause::Asks(_) => "Nothing was sent: it would answer what the agent asks. Answer it in the terminal, then send again, or copy the text.",
            Cause::Unknown | Cause::NotAgent => "Nothing was sent yet. If you can see that the terminal is waiting for input, you can send the text anyway.",
            _ => "Nothing was sent.",
        }
    }
}

/// Who a dialog's first line is about: "Claude Code in herdr-core" (just the program where the workspace is not known).
pub fn headline_subject(who: &str, workspace: &str) -> String {
    if workspace.is_empty() { who.to_owned() } else { format!("{who} in {workspace}") }
}
