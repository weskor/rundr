//! What the two ways of asking for typing differ in, as the tables say it: what a refused send offers, what a waiting row offers, the words of the dialog, and how the report and the screen are
//! weighed together.

use crate::gate::{Ask, Cause, Origin, Pass, Why, from_screen, headline_subject, judge, options, rules};
use crate::screen::Screen;

const CLAUDE_IDLE: &str = include_str!("fixtures/screens/claude-idle.txt");
const CLAUDE_DRAFT: &str = include_str!("fixtures/screens/claude-draft.txt");
const CLAUDE_PERMISSION: &str = include_str!("fixtures/screens/claude-permission.txt");
const CLAUDE_WORKING: &str = include_str!("fixtures/screens/claude-working.txt");

/// Every cause, once. `index` is an exhaustive match, so a new cause does not compile until it is placed here and in the tables below.
const ALL: [Cause; 21] = [
    Cause::Asks(Ask::Permission),
    Cause::Asks(Ask::Question),
    Cause::Asks(Ask::SignIn),
    Cause::Asks(Ask::Answer),
    Cause::Asks(Ask::Failed),
    Cause::Asks(Ask::Choice),
    Cause::Asks(Ask::Confirm),
    Cause::Asks(Ask::Secret),
    Cause::Asks(Ask::Pager),
    Cause::Asks(Ask::Editor),
    Cause::Asks(Ask::FullScreen),
    Cause::TextOnLine,
    Cause::Working,
    Cause::Unknown,
    Cause::NotAgent,
    Cause::Changing,
    Cause::Scrolled,
    Cause::Gap,
    Cause::Quiet,
    Cause::Retry,
    Cause::Away,
];

fn index(c: Cause) -> usize {
    match c {
        Cause::Asks(Ask::Permission) => 0,
        Cause::Asks(Ask::Question) => 1,
        Cause::Asks(Ask::SignIn) => 2,
        Cause::Asks(Ask::Answer) => 3,
        Cause::Asks(Ask::Failed) => 4,
        Cause::Asks(Ask::Choice) => 5,
        Cause::Asks(Ask::Confirm) => 6,
        Cause::Asks(Ask::Secret) => 7,
        Cause::Asks(Ask::Pager) => 8,
        Cause::Asks(Ask::Editor) => 9,
        Cause::Asks(Ask::FullScreen) => 10,
        Cause::TextOnLine => 11,
        Cause::Working => 12,
        Cause::Unknown => 13,
        Cause::NotAgent => 14,
        Cause::Changing => 15,
        Cause::Scrolled => 16,
        Cause::Gap => 17,
        Cause::Quiet => 18,
        Cause::Retry => 19,
        Cause::Away => 20,
    }
}

#[test]
fn the_list_of_causes_is_complete_and_in_order() {
    for (i, c) in ALL.iter().enumerate() {
        assert_eq!(index(*c), i, "{c:?}");
    }
}

/// What a person's own send offers for each reason it is not typed: copying always; typing anyway only where rundr merely cannot tell. Something that asks the person (a prompt, a dialog,
/// the agent's own question, a pager, an editor) never offers it, and neither does text on the input line.
#[test]
fn a_refused_send_offers_copy_and_only_where_typing_cannot_answer_anything_type_anyway() {
    for cause in ALL {
        let o = options(Origin::Explicit, cause);
        let anyway = matches!(cause, Cause::Unknown | Cause::NotAgent);
        assert!(o.copy, "{cause:?}: copying is always there");
        assert_eq!(o.anyway, anyway, "{cause:?}");
    }
}

#[test]
fn an_automation_is_never_asked_anything() {
    for cause in ALL {
        let o = options(Origin::Automation, cause);
        assert!(!o.copy && !o.anyway, "{cause:?}");
    }
}

/// A row that waits offers "Deliver now" only where trying again right now could work (a minute that has passed, a typing that failed, a screen that moved, an agent that is merely busy and may
/// have finished); where something is waiting for the person (a prompt, a draft, a blocked or unknown agent) it offers "Show terminal"; where nothing can be done from the terminal (the connection
/// is down, nobody was typing for a moment) neither.
#[test]
fn a_waiting_row_offers_deliver_now_only_where_trying_again_could_work() {
    let table: [(Cause, bool, bool); 21] = [
        (Cause::Asks(Ask::Permission), false, true),
        (Cause::Asks(Ask::Question), false, true),
        (Cause::Asks(Ask::SignIn), false, true),
        (Cause::Asks(Ask::Answer), false, true),
        (Cause::Asks(Ask::Failed), false, true),
        (Cause::Asks(Ask::Choice), false, true),
        (Cause::Asks(Ask::Confirm), false, true),
        (Cause::Asks(Ask::Secret), false, true),
        (Cause::Asks(Ask::Pager), false, true),
        (Cause::Asks(Ask::Editor), false, true),
        (Cause::Asks(Ask::FullScreen), false, true),
        (Cause::TextOnLine, false, true),
        (Cause::Working, true, false),
        (Cause::Unknown, false, true),
        (Cause::NotAgent, false, true),
        (Cause::Changing, true, false),
        (Cause::Scrolled, false, true),
        (Cause::Gap, true, false),
        (Cause::Quiet, false, false),
        (Cause::Retry, true, false),
        (Cause::Away, false, false),
    ];
    for (cause, deliver_now, show_terminal) in table {
        let o = cause.offers();
        assert_eq!((o.deliver_now, o.show_terminal), (deliver_now, show_terminal), "{cause:?}");
        assert!(!(o.deliver_now && o.show_terminal), "{cause:?}: the two are for different situations");
    }
}

/// The words of the dialog's first line, for each reason.
#[test]
fn the_dialog_says_what_rundr_sees_in_plain_words() {
    let subject = headline_subject("Claude Code", "herdr-core");
    assert_eq!(subject, "Claude Code in herdr-core");
    for (cause, words) in [
        (Cause::Asks(Ask::Question), "Claude Code in herdr-core is asking a question"),
        (Cause::Asks(Ask::Permission), "Claude Code in herdr-core is asking for permission"),
        (Cause::Asks(Ask::SignIn), "Claude Code in herdr-core needs you to sign in"),
        (Cause::Asks(Ask::Answer), "Claude Code in herdr-core is waiting for your answer"),
        (Cause::Asks(Ask::Failed), "Claude Code in herdr-core reported an error and may be waiting for you"),
        (Cause::Asks(Ask::Choice), "Claude Code in herdr-core is asking you to choose"),
        (Cause::Asks(Ask::Confirm), "Claude Code in herdr-core is asking you to confirm"),
        (Cause::Asks(Ask::Secret), "Claude Code in herdr-core is asking for a password"),
        (Cause::Asks(Ask::Pager), "Claude Code in herdr-core is showing a pager"),
        (Cause::Asks(Ask::Editor), "Claude Code in herdr-core is showing an editor"),
        (Cause::Asks(Ask::FullScreen), "Claude Code in herdr-core is running a full-screen program"),
        (Cause::TextOnLine, "There is already text on the input line"),
        (Cause::NotAgent, "This terminal is not a known agent"),
        (Cause::Unknown, "rundr cannot tell what this terminal is doing"),
        (Cause::Changing, "The screen is still changing"),
    ] {
        assert_eq!(cause.headline(&subject), words, "{cause:?}");
    }
    for cause in ALL {
        assert!(!cause.headline(&subject).is_empty() && !cause.detail(Origin::Explicit).is_empty(), "{cause:?}");
    }
}

#[test]
fn what_differs_between_the_origins_is_data() {
    let (auto, person) = (rules(Origin::Automation), rules(Origin::Explicit));
    assert!(auto.minute && !person.minute, "only an automation is held to one message a minute");
    assert!(!auto.working && person.working, "a person may talk to a working agent");
    assert!(!auto.asks && person.asks, "a refusal asks a person and makes an automation wait");
    assert!(auto.trim && !person.trim, "a person's text keeps its trailing space");
}

// ---- the evidence, weighed ---------------------------------------------------------------------------------------------------------------------

fn screen(text: &str) -> Screen {
    Screen::from_text(text)
}

fn why(cause: Cause, words: &str) -> Option<Why> {
    Some(Why::new(cause, words))
}

fn cause_of(r: &Result<Pass, Why>) -> Option<Cause> {
    r.as_ref().err().map(|w| w.cause)
}

/// Report against screen: what each origin does, and which refusal is the one that is said when both refuse.
#[test]
fn the_report_and_the_screen_are_weighed_together() {
    let idle = screen(CLAUDE_IDLE);
    let draft = screen(CLAUDE_DRAFT);
    let asks = screen(CLAUDE_PERMISSION);
    let working = screen(CLAUDE_WORKING);
    let shell = screen("wes@box ~/work/rundr $");
    let password = screen("[sudo] password for dev:");
    let blocked = || why(Cause::Asks(Ask::Permission), "Claude Code is asking for permission");
    let silent = || why(Cause::Unknown, "Claude Code has not reported a status");
    let busy = || why(Cause::Working, "Claude Code is working");
    // (what is looked at, the report, the screen, what an automation is refused for, what a person's own send is refused for)
    type Case<'a> = (&'a str, Option<Why>, &'a Screen, Option<Cause>, Option<Cause>);
    let rows: Vec<Case> = vec![
        ("idle, empty line", None, &idle, None, None),
        ("idle, a draft on the line", None, &draft, Some(Cause::TextOnLine), Some(Cause::TextOnLine)),
        ("idle, a dialog on screen", None, &asks, Some(Cause::Asks(Ask::Choice)), Some(Cause::Asks(Ask::Choice))),
        ("blocked, empty line", blocked(), &idle, Some(Cause::Asks(Ask::Permission)), Some(Cause::Asks(Ask::Permission))),
        ("blocked, a dialog on screen", blocked(), &asks, Some(Cause::Asks(Ask::Permission)), Some(Cause::Asks(Ask::Permission))),
        ("no report, empty line", silent(), &idle, Some(Cause::Unknown), Some(Cause::Unknown)),
        ("no report, a dialog on screen", silent(), &asks, Some(Cause::Asks(Ask::Choice)), Some(Cause::Asks(Ask::Choice))),
        ("no report, a draft", silent(), &draft, Some(Cause::TextOnLine), Some(Cause::TextOnLine)),
        ("working, empty line", busy(), &idle, Some(Cause::Working), None),
        ("working, mid-turn screen", busy(), &working, Some(Cause::Working), None),
        ("working, a draft", busy(), &draft, Some(Cause::TextOnLine), Some(Cause::TextOnLine)),
        ("working, a dialog on screen", busy(), &asks, Some(Cause::Asks(Ask::Choice)), Some(Cause::Asks(Ask::Choice))),
        ("idle, mid-turn screen", None, &working, Some(Cause::Working), None),
        ("idle, a shell", None, &shell, Some(Cause::Unknown), Some(Cause::Unknown)),
        ("not an agent, a shell", why(Cause::NotAgent, "this terminal is not a known agent"), &shell, Some(Cause::NotAgent), Some(Cause::NotAgent)),
        ("not an agent, a password prompt", why(Cause::NotAgent, "this terminal is not a known agent"), &password, Some(Cause::Asks(Ask::Secret)), Some(Cause::Asks(Ask::Secret))),
    ];
    for (label, report, screen, automation, explicit) in rows {
        assert_eq!(cause_of(&judge(Origin::Automation, report.clone(), screen, "Claude Code")), automation, "{label}: an automation");
        assert_eq!(cause_of(&judge(Origin::Explicit, report, screen, "Claude Code")), explicit, "{label}: a person's send");
    }
}

#[test]
fn a_person_types_to_a_working_agent_without_a_second_look() {
    let working = screen(CLAUDE_WORKING);
    let busy = Some(Why::new(Cause::Working, "Claude Code is working"));
    assert_eq!(judge(Origin::Explicit, busy.clone(), &working, "Claude Code"), Ok(Pass::Working));
    assert_eq!(judge(Origin::Explicit, None, &screen(CLAUDE_IDLE), "Claude Code"), Ok(Pass::AtRest));
    assert!(judge(Origin::Automation, busy, &working, "Claude Code").is_err());
}

#[test]
fn text_on_the_line_is_a_cause_and_a_faint_placeholder_is_not() {
    assert_eq!(from_screen(&screen(CLAUDE_DRAFT), "Claude Code").map(|w| (w.cause, w.words)), Some((Cause::TextOnLine, "there is text on Claude Code's input line already".to_owned())));
    assert_eq!(from_screen(&screen(CLAUDE_IDLE), "Claude Code"), None);
}
