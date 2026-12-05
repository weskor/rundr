//! What an alert is about: each kind is a row of Settings › Notifications with its own switches (`Settings::alert_kinds`, by [`Kind::id`]). What is sent for it (the sound, the system
//! notification, the toast) is the window's (`alerts` of the app).

use rundr_core::model::Alert;

/// What an alert is about. Each kind is a row of Settings › Notifications with its own switches (`Settings::alert_kinds`, by [`Kind::id`]) and a Test button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// An agent is waiting for you (core's `blocked`).
    NeedsYou,
    /// An agent finished while you were not looking.
    Finished,
    /// A space's request has failing checks (also: the checks finished with some still failing).
    ChecksFailed,
    ChecksPassed,
    /// Someone else commented on a space's request.
    Comment,
    /// Someone reviewed a space's request (approved, asked for changes, or commented in a review).
    Review,
    Conflicts,
    /// A space's request was merged or closed.
    Ended,
    /// An automation typed a message into an agent (or started one).
    AutomationTyped,
    /// An automation that only notifies.
    AutomationNotice,
    /// An automation paused itself and needs the person.
    AutomationPaused,
}

impl Kind {
    pub const ALL: [Kind; 11] = [Kind::NeedsYou, Kind::Finished, Kind::ChecksFailed, Kind::ChecksPassed, Kind::Comment, Kind::Review, Kind::Conflicts, Kind::Ended, Kind::AutomationTyped, Kind::AutomationNotice, Kind::AutomationPaused];

    /// The name `settings.json` keeps the kind's switches under.
    pub fn id(self) -> &'static str {
        match self {
            Kind::NeedsYou => "needs_you",
            Kind::Finished => "finished",
            Kind::ChecksFailed => "checks_failed",
            Kind::ChecksPassed => "checks_passed",
            Kind::Comment => "comment",
            Kind::Review => "review",
            Kind::Conflicts => "conflicts",
            Kind::Ended => "ended",
            Kind::AutomationTyped => "automation_typed",
            Kind::AutomationNotice => "automation_notice",
            Kind::AutomationPaused => "automation_paused",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Kind::NeedsYou => "Agent needs you",
            Kind::Finished => "Agent finished",
            Kind::ChecksFailed => "Checks failed",
            Kind::ChecksPassed => "Checks passed",
            Kind::Comment => "New comment",
            Kind::Review => "Review",
            Kind::Conflicts => "Conflicts",
            Kind::Ended => "Merged or closed",
            Kind::AutomationTyped => "Automation sent or holds a message",
            Kind::AutomationNotice => "Automation notice",
            Kind::AutomationPaused => "Automation paused",
        }
    }

    pub fn detail(self) -> &'static str {
        match self {
            Kind::NeedsYou => "An agent is waiting for an answer or a decision",
            Kind::Finished => "An agent finished while you were not looking at it",
            Kind::ChecksFailed => "A check of a space\u{2019}s request is failing",
            Kind::ChecksPassed => "The checks of a space\u{2019}s request passed",
            Kind::Comment => "Someone else commented on a space\u{2019}s request",
            Kind::Review => "Someone reviewed a space\u{2019}s request",
            Kind::Conflicts => "A space\u{2019}s request has conflicts with its target branch",
            Kind::Ended => "A space\u{2019}s request was merged or closed",
            Kind::AutomationTyped => "An automation sent a message to an agent, holds one for you to send, or started an agent",
            Kind::AutomationNotice => "An automation that only notifies had something to say",
            Kind::AutomationPaused => "An automation paused itself and needs you: a failure, a terminal that stayed busy, the limit",
        }
    }

    /// The sound the kind has: the two an agent makes. The requests' kinds are silent.
    pub fn sound(self) -> Option<Alert> {
        match self {
            Kind::NeedsYou => Some(Alert::Blocked),
            Kind::Finished => Some(Alert::Done),
            _ => None,
        }
    }

    pub fn of_alert(alert: Alert) -> Kind {
        match alert {
            Alert::Blocked => Kind::NeedsYou,
            Alert::Done => Kind::Finished,
        }
    }

    /// The kind of a request's event.
    pub fn of_event(event: &rundr_explain::forge::events::Event) -> Kind {
        use rundr_explain::forge::events::Event;
        match event {
            Event::ChecksFailed { .. } | Event::ChecksFinished { .. } => Kind::ChecksFailed,
            Event::ChecksPassed { .. } => Kind::ChecksPassed,
            Event::Comment { .. } => Kind::Comment,
            Event::Review { .. } => Kind::Review,
            Event::Conflicts => Kind::Conflicts,
            Event::Ended { .. } => Kind::Ended,
        }
    }
}

/// What a Test sends: the title and body the real thing would have, with a place that is plainly an example.
pub fn sample(kind: Kind) -> (String, String) {
    match kind {
        Kind::NeedsYou => (words(Alert::Blocked, "Claude Code").0, "example space / tab".to_owned()),
        Kind::Finished => (words(Alert::Done, "Claude Code").0, "example space / tab".to_owned()),
        Kind::AutomationTyped => ("example: Pipeline failed sent a message".to_owned(), "A sample notification from Settings".to_owned()),
        Kind::AutomationNotice => ("example: Weekly summary".to_owned(), "A sample notification from Settings".to_owned()),
        Kind::AutomationPaused => ("example: Pipeline failed paused".to_owned(), "A sample notification from Settings".to_owned()),
        _ => {
            let what = match kind {
                Kind::ChecksFailed => "checks failing",
                Kind::ChecksPassed => "checks passed",
                Kind::Comment => "comment from alice",
                Kind::Review => "review from alice",
                Kind::Conflicts => "conflicts",
                _ => "merged",
            };
            (format!("example: !12 {what}"), "A sample notification from Settings".to_owned())
        }
    }
}

/// What the person reads: "Claude Code needs you" and where it is.
pub fn words(alert: Alert, name: &str) -> (String, bool) {
    match alert {
        Alert::Blocked => (format!("{name} needs you"), true),
        Alert::Done => (format!("{name} finished"), false),
    }
}
