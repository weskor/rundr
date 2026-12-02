//! What may be typed into a terminal, and what the differences between the two ways of asking are, as data.
//!
//! Text reaches an agent's terminal in two ways: an **automation** has it typed when its moment comes, and a **person** asks for it (ask the agent about a selection or a step, send notes,
//! the Rewind "Send"). Both go through the same delivery machine ([`crate::deliver`]) and are judged by the same evidence: the agent's own report ([`crate::report`]) and the screen
//! ([`crate::screen`]). A refusal has a [`Cause`], and what happens next depends only on the cause and on the [`Origin`], through two tables here ([`rules`], [`options`], [`Cause::offers`]):
//!
//! * an automation **waits** for the terminal to be back at an empty input line, and says why;
//! * a person's send **types nothing** and asks: the answer is what [`options`] offers for that cause (copy the text, type it anyway where typing cannot answer anything, cancel).
//!
//! Why "type anyway" exists at all, and when: a typed character can answer what is on screen (a `2` picks the second option of a numbered dialog, a `y` confirms, any key closes a pager), so
//! it is never offered where something asks the person, and never when text is on the input line (it would be appended to someone's draft). It is offered where rundr merely cannot tell
//! (a report that never came, a screen it does not know, a terminal that is not an agent), because those are the cases where rundr's own tables may be wrong.
//!
//! No I/O.

use crate::report::{self, Report};
use crate::screen::{self, Kind, Screen, Verdict};

/// Who asked for the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// An automation: typed when its moment comes.
    Automation,
    /// A person's own press (ask the agent, send notes, Rewind's Send).
    Explicit,
}

/// What differs between the origins, as data (the machine reads nothing else about who asked).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules {
    /// Held to one message a minute per workspace ([`crate::deliver::MIN_GAP`]).
    pub minute: bool,
    /// An agent that reports `working` (or whose screen says it is mid-turn) is typed to: a message sent while it works is how a person talks to it. The screen must still show an empty
    /// input line and no prompt.
    pub working: bool,
    /// A refusal asks the person what to do; nothing waits.
    pub asks: bool,
    /// The text is made one line of plain text with its spaces collapsed and trimmed ([`crate::deliver::typed_text`]). A person's text is plain already (`tell::clean`) and may end in a
    /// space on purpose (a question with no words yet), so only its control characters are removed.
    pub trim: bool,
}

pub const fn rules(origin: Origin) -> Rules {
    match origin {
        Origin::Automation => Rules { minute: true, working: false, asks: false, trim: true },
        Origin::Explicit => Rules { minute: false, working: true, asks: true, trim: false },
    }
}

/// What a terminal that asks the person is asking.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    /// Another full-screen program.
    FullScreen,
}

/// Why a text is not typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// Something on the terminal asks the person: typed text could answer it.
    Asks(Ask),
    /// There is text on the input line already (a draft, or an earlier message).
    TextOnLine,
    /// The agent is working (its report, or a mid-turn screen).
    Working,
    /// rundr cannot tell what the terminal is doing: no report, an old or unknown one, a screen that shows no known input line.
    Unknown,
    /// The terminal is not a known agent.
    NotAgent,
    /// The screen changed between two looks.
    Changing,
    /// The viewport shows history, not the live screen.
    Scrolled,
    /// An automation's minute between messages has not passed.
    Gap,
    /// The person typed in that terminal a moment ago.
    Quiet,
    /// A look or a typing failed: trying again may work.
    Retry,
    /// The terminal cannot be reached (its machine is not connected, the core is not, there is no agent terminal).
    Away,
}

/// Why a text is not typed, and in the words of a row ("Claude Code is asking a question").
#[derive(Clone, Debug, PartialEq, Eq)]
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
    /// Type it anyway.
    pub anyway: bool,
}

/// What a refusal offers, by who asked and why it was refused. An automation never asks: it waits.
pub const fn options(origin: Origin, cause: Cause) -> Options {
    match origin {
        Origin::Automation => Options { copy: false, anyway: false },
        Origin::Explicit => Options {
            copy: true,
            anyway: match cause {
                // Typing cannot answer anything: rundr only cannot tell.
                Cause::Unknown | Cause::NotAgent => true,
                Cause::Asks(_) | Cause::TextOnLine | Cause::Working | Cause::Changing | Cause::Scrolled | Cause::Gap | Cause::Quiet | Cause::Retry | Cause::Away => false,
            },
        },
    }
}

/// What the Automations page offers for a message that waits, by why it waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offers {
    /// "Deliver now": delivery could succeed if it were tried again right now.
    pub deliver_now: bool,
    /// "Show terminal": the person can do something there (answer, clear the line, look).
    pub show_terminal: bool,
}

impl Cause {
    pub const fn offers(self) -> Offers {
        match self {
            Cause::Gap | Cause::Retry | Cause::Changing | Cause::Working => Offers { deliver_now: true, show_terminal: false },
            Cause::Asks(_) | Cause::TextOnLine | Cause::Unknown | Cause::NotAgent | Cause::Scrolled => Offers { deliver_now: false, show_terminal: true },
            Cause::Quiet | Cause::Away => Offers { deliver_now: false, show_terminal: false },
        }
    }

    /// Which of two evidences wins when both refuse: what could be answered by a key first, then text on the line, then the rest.
    const fn rank(self) -> u8 {
        match self {
            Cause::Asks(_) => 0,
            Cause::TextOnLine => 1,
            Cause::Scrolled => 2,
            Cause::Unknown | Cause::NotAgent => 3,
            Cause::Changing => 4,
            Cause::Working => 5,
            Cause::Gap | Cause::Quiet | Cause::Retry | Cause::Away => 6,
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
            Ask::FullScreen => "is running a full-screen program",
        }
    }
}

impl Cause {
    /// The first line of the dialog a refused send asks: what rundr sees, in plain words. `subject` is who it is about ("Claude Code in herdr-core", "This terminal").
    pub fn headline(self, subject: &str) -> String {
        match self {
            Cause::Asks(ask) => format!("{subject} {}", ask.predicate()),
            Cause::TextOnLine => "There is already text on the input line".to_owned(),
            Cause::Working => format!("{subject} is working"),
            Cause::Unknown => "rundr cannot tell what this terminal is doing".to_owned(),
            Cause::NotAgent => "This terminal is not a known agent".to_owned(),
            Cause::Changing => "The screen is still changing".to_owned(),
            Cause::Scrolled => "The terminal is scrolled back, so rundr cannot see its screen".to_owned(),
            Cause::Gap => "A message was typed less than a minute ago".to_owned(),
            Cause::Quiet => "You typed in this terminal a moment ago".to_owned(),
            Cause::Retry => "Typing did not work a moment ago".to_owned(),
            Cause::Away => "This terminal cannot be reached".to_owned(),
        }
    }

    /// The second line: what was done about it, and what the person can do.
    pub fn detail(self, origin: Origin) -> &'static str {
        match (origin, self) {
            (Origin::Explicit, Cause::Asks(_)) => "Nothing was typed: any key could answer it. Answer it in the terminal, then ask again, or copy the text.",
            (Origin::Explicit, Cause::TextOnLine) => "Nothing was typed: it would be mixed into what is there. Clear the line, then ask again, or copy the text.",
            (Origin::Explicit, Cause::Unknown) => "Nothing was typed. If you can see that the terminal is waiting for input, you can type the text anyway.",
            (Origin::Explicit, Cause::NotAgent) => "Nothing was typed. If you can see that the terminal is waiting for input, you can type the text anyway.",
            (Origin::Explicit, Cause::Changing) => "Nothing was typed: what it shows moved while rundr looked. Ask again in a moment, or copy the text.",
            (Origin::Explicit, Cause::Scrolled) => "Nothing was typed: scroll the terminal back to the bottom, then ask again, or copy the text.",
            _ => "Nothing was typed.",
        }
    }
}

/// Who a dialog's first line is about: "Claude Code in herdr-core" (just the program where the workspace is not known).
pub fn headline_subject(who: &str, workspace: &str) -> String {
    if workspace.is_empty() { who.to_owned() } else { format!("{who} in {workspace}") }
}

/// Why the terminal's screen does not allow typing, or nothing when it shows an empty input line of a known agent. `who` is the program's name ("Claude Code").
pub fn from_screen(screen: &Screen, who: &str) -> Option<Why> {
    match screen::check(screen) {
        Verdict::Refuse(r) => Some(Why::new(r.cause(), r.words(who))),
        Verdict::Input(input) if !input.is_empty() => Some(Why::new(Cause::TextOnLine, format!("there is text on {who}'s input line already"))),
        Verdict::Input(_) => None,
    }
}

/// Why the agent's own report does not put it at its input line, or nothing when it does.
pub fn from_report(report: &Report) -> Option<Why> {
    report::unready(report)
}

/// What the evidence allowed: the agent is at rest, or it is working and the origin types to a working agent ([`Rules::working`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pass {
    AtRest,
    Working,
}

/// The weighed evidence: `Ok` when `origin` may type now, else why not. `report`: [`from_report`] (or a refusal of the terminal's kind: not an agent). Both refusals are looked at and the one a key
/// could make worse wins ([`Cause::rank`]); an agent that is working passes where the origin's [`Rules::working`] says so, and only then.
pub fn judge(origin: Origin, report: Option<Why>, screen: &Screen, who: &str) -> Result<Pass, Why> {
    let seen = from_screen(screen, who);
    let worst = [report, seen].into_iter().flatten().min_by_key(|w| w.cause.rank());
    match worst {
        None => Ok(Pass::AtRest),
        Some(why) if why.cause == Cause::Working && rules(origin).working => Ok(Pass::Working),
        Some(why) => Err(why),
    }
}

/// Whether a refusal of this cause can be settled by looking at the screen, or is already final (the report says an agent is blocked: no look at the screen could change that).
pub const fn needs_screen(cause: Cause) -> bool {
    !matches!(cause, Cause::Asks(_) | Cause::Away)
}

impl screen::Refusal {
    /// What this refusal is, as a cause.
    pub const fn cause(&self) -> Cause {
        match self.kind {
            Kind::Choice => Cause::Asks(Ask::Choice),
            Kind::Confirm => Cause::Asks(Ask::Confirm),
            Kind::Secret => Cause::Asks(Ask::Secret),
            Kind::Pager => Cause::Asks(Ask::Pager),
            Kind::Editor => Cause::Asks(Ask::Editor),
            Kind::FullScreen => Cause::Asks(Ask::FullScreen),
            Kind::Busy => Cause::Working,
            Kind::Scrolled => Cause::Scrolled,
            Kind::Unseen => Cause::Unknown,
        }
    }
}
