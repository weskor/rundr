//! The one-line texts of the old "Tell the agent" switch, moved here from the app so the migrated automations type exactly what it typed: a clause per event
//! (`check failed: "test" (stage test)`, `alice approved`) and `[rundr] !565: <clauses>. See Overview.` Every name is cut to [`crate::text::NAME_MAX`], the message to
//! [`crate::text::MESSAGE_MAX`]. This is the one place forge text is put in instruction text: the migration promised the same effect, and these names are short and cleaned.

use rundr_explain::forge::ReviewState;
use rundr_explain::forge::events::{Event, Job};
use rundr_explain::model::Forge;

use crate::text::{MESSAGE_MAX, NAME_MAX, clean};

/// How many clauses one message holds.
pub const LINES_MAX: usize = 4;

/// `"unit" (stage test)`, for each of the first two, then `and N more` (the line says `check failed:` before them).
fn jobs_text(jobs: &[Job], forge: Forge) -> String {
    let group = match forge {
        Forge::Gitlab => "stage",
        Forge::Github => "workflow",
    };
    let one = |j: &Job| match j.stage.as_deref().map(|s| clean(s, NAME_MAX)).filter(|s| !s.is_empty()) {
        Some(stage) => format!("\"{}\" ({group} {stage})", clean(&j.name, NAME_MAX)),
        None => format!("\"{}\"", clean(&j.name, NAME_MAX)),
    };
    let mut text = jobs.iter().take(2).map(one).collect::<Vec<_>>().join(", ");
    if jobs.len() > 2 {
        text.push_str(&format!(" and {} more", jobs.len() - 2));
    }
    text
}

/// One event as a short clause: `check failed: "test" (stage test)`, `checks passed`, `alice approved`. Plain text, built from the event's fields after [`clean`].
pub fn line_of(event: &Event, forge: Forge) -> String {
    match event {
        Event::ChecksFailed { jobs } if jobs.is_empty() => "check failed".to_owned(),
        Event::ChecksFailed { jobs } => format!("check failed: {}", jobs_text(jobs, forge)),
        Event::ChecksPassed { .. } => "checks passed".to_owned(),
        Event::ChecksFinished { failing, .. } => format!("every check has finished, {} still failing", failing.len()),
        Event::Comment { logins, .. } => match logins.first().map(|l| clean(l, NAME_MAX)) {
            Some(first) if logins.len() > 1 => format!("comment from {first} and {} more", logins.len() - 1),
            Some(first) => format!("comment from {first}"),
            None => "new comment".to_owned(),
        },
        Event::Review { login, state } => {
            let who = clean(login, NAME_MAX);
            match state {
                ReviewState::Approved => format!("{who} approved"),
                ReviewState::ChangesRequested => format!("{who} asked for changes"),
                _ => format!("review from {who}"),
            }
        }
        Event::Conflicts => "the branch now has conflicts".to_owned(),
        Event::Ended { merged: true } => "merged".to_owned(),
        Event::Ended { merged: false } => "closed without merging".to_owned(),
    }
}

/// The line typed: `[rundr] !565: check failed: "test" (stage test). See Overview.`
pub fn message(reference: &str, lines: &[String]) -> String {
    let body = lines.iter().take(LINES_MAX).cloned().collect::<Vec<_>>().join("; ");
    clean(&format!("[rundr] {reference}: {body}. See Overview."), MESSAGE_MAX)
}
