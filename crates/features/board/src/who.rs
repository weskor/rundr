//! How the Board names an agent: the program, and what tells two of one program apart. "Claude Code" alone is every Claude terminal, and "Proposed by Claude Code, text by Claude Code" would hide the
//! one fact that line is for: that an agent made a task of what another agent wrote. So a name is the program and, in brackets, what the sidebar's row calls that terminal
//! ([`rundr_core::titles::agent_label`]: its title, else its tab) while the terminal is in a space of this window, else the number the actor's id carries (`claude-t3`: "Claude Code (t3)"); its
//! help carries the whole id. Two actors the words would not tell apart are told apart by their ids ([`apart`]).

use rundr_board::plain::plain;
use rundr_board::{Actor, ActorKind, TaskRow};

use crate::BoardHost;

/// How long what an agent is doing may be in its name.
const LABEL_CAP: usize = 28;

/// A profile as a person says the program: "Claude Code" for `claude` (or `claude-t1`), the profile as written for a program rundr does not know.
pub fn agent_name(profile: &str) -> String {
    rundr_core::programs::name_of(profile).unwrap_or_else(|| plain(profile).into_owned())
}

/// The number an agent's profile ends in (`claude-t3`: `t3`).
fn number_of(profile: &str) -> Option<&str> {
    profile.rsplit_once("-t").filter(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())).map(|(_, n)| &profile[profile.len() - n.len() - 1..])
}

/// An actor as a person says it, `label` being what its terminal is doing where it is in a space: a person or the engine as written, an agent as "Claude Code (label)", else "Claude Code (t3)".
pub fn words(a: &Actor, label: Option<&str>) -> String {
    if a.kind != ActorKind::Agent {
        return plain(&a.name).into_owned();
    }
    let profile = a.profile().unwrap_or(&a.name);
    let program = agent_name(profile);
    match label.map(str::trim).filter(|l| !l.is_empty() && *l != program).or_else(|| number_of(profile)) {
        Some(tell) => format!("{program} ({tell})"),
        None => program,
    }
}

/// The agent as its id tells it apart, with no look at its terminal: "Claude Code (t3)", or for an id with no number "Claude Code (julian)": the person it works for.
pub fn apart(a: &Actor) -> String {
    if a.kind != ActorKind::Agent {
        return plain(&a.name).into_owned();
    }
    let profile = a.profile().unwrap_or(&a.name);
    match number_of(profile) {
        Some(n) => format!("{} ({n})", agent_name(profile)),
        None => format!("{} ({})", agent_name(profile), plain(a.person_id().rsplit(':').next().unwrap_or(&a.id))),
    }
}

/// What the agent in the actor's terminal is doing, cut short, where the terminal is in a space of this window.
fn label_of(s: &dyn BoardHost, a: &Actor) -> Option<String> {
    let seat = s.terminal_seat(a.terminal.as_deref()?)?;
    Some(rundr_core::titles::safe(&seat.label, LABEL_CAP))
}

/// The actor as the window names it: [`words`] with what its terminal is doing.
pub fn of(s: &dyn BoardHost, a: &Actor) -> String {
    words(a, label_of(s, a).as_deref())
}

/// Two actors' names for one sentence: never the same words for two actors.
fn pair(a: &Actor, a_label: Option<&str>, b: &Actor, b_label: Option<&str>) -> (String, String) {
    let (x, y) = (words(a, a_label), words(b, b_label));
    if x == y && a.id != b.id { (apart(a), apart(b)) } else { (x, y) }
}

/// `Proposed by claude-t1`, or `Proposed by claude-t2, text by claude-t1` when the task was made of a message another actor wrote: whose act and whose text the person lets through.
pub fn proposed_words(s: &dyn BoardHost, task: &TaskRow) -> String {
    let label = |a: &Actor| label_of(s, a);
    proposed_with(task, label(&task.owner).as_deref(), task.text_by.as_ref().and_then(label).as_deref())
}

/// [`proposed_words`] for the labels of the owner's and the author's terminals.
pub fn proposed_with(task: &TaskRow, owner_label: Option<&str>, author_label: Option<&str>) -> String {
    match &task.text_by {
        Some(author) => {
            let (who, by) = pair(&task.owner, owner_label, author, author_label);
            format!("Proposed by {who}, text by {by}")
        }
        None => format!("Proposed by {}", words(&task.owner, owner_label)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{agent, claimed, task, HOUR, MIN};
    use rundr_board::TaskState;

    fn proposed(owner: Actor, author: Option<Actor>) -> TaskRow {
        let mut t = task("14", "Fix it", TaskState::Waiting, HOUR, MIN);
        t.owner = owner;
        t.proposed = true;
        t.text_by = author;
        t
    }

    #[test]
    fn a_task_one_agent_proposed_with_another_agents_text_never_reads_as_one_name_twice() {
        let (a, b) = (agent("claude-t1", "t1"), agent("claude-t3", "t3"));
        let cases: [(Option<&str>, Option<&str>); 4] = [(None, None), (Some("Fix the tests"), Some("Fix the tests")), (Some("Claude Code"), Some("Claude Code")), (Some("Fix the tests"), None)];
        for (x, y) in cases {
            let said = proposed_with(&proposed(a.clone(), Some(b.clone())), x, y);
            let (who, by) = said.strip_prefix("Proposed by ").and_then(|r| r.split_once(", text by ")).expect("both are named");
            assert_ne!(who, by, "{said}");
        }
        // Where the ids carry no number, the person they work for tells them apart.
        let (c, d) = (Actor::agent("ann", "claude", None), Actor::agent("bob", "claude", None));
        let said = proposed_with(&proposed(c, Some(d)), None, None);
        assert_eq!(said, "Proposed by Claude Code (ann), text by Claude Code (bob)");
    }

    #[test]
    fn two_claims_in_one_space_read_differently() {
        let (a, b) = (agent("claude-t1", "t1"), agent("claude-t3", "t3"));
        let (x, y) = (claimed("1", "A", a, HOUR, MIN), claimed("2", "B", b, HOUR, MIN));
        assert_eq!(words(x.holder.as_ref().unwrap(), None), "Claude Code (t1)");
        assert_ne!(words(x.holder.as_ref().unwrap(), None), words(y.holder.as_ref().unwrap(), None));
        // What a terminal is doing, where it is known, is what tells them apart.
        assert_eq!(words(x.holder.as_ref().unwrap(), Some("Fix the tests")), "Claude Code (Fix the tests)");
    }
}
