//! How the Board names an agent: the program, and what tells two of one program apart. "Claude Code" alone is every Claude terminal, and "Proposed by Claude Code, text by Claude Code" would hide the
//! one fact that line is for: that an agent made a task of what another agent wrote. So a name is the program and, in brackets, what the sidebar's row calls that terminal
//! ([`rundr_core::titles::agent_label`]: its title, else its tab) while the terminal is in a space of this window, else the number the actor's id carries (`claude-t3`: "Claude Code (t3)"); its
//! help carries the whole id. Two actors the words would not tell apart are told apart by their ids ([`apart`]).

use rundr_board::plain::plain;
use rundr_board::{Actor, ActorKind, Ms, TaskRow};

use crate::{BoardHost, Seat};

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

/// What the agent in the actor's terminal is doing, cut short: only when that terminal is live here, runs the actor's program and is the terminal the actor wrote from. An address is reused after the core
/// restarts, so what is at it now may be another program, or another session of the same program: it is the actor's only when the core created it no later than `at`, the time the actor wrote or claimed
/// (a terminal made since is not the one it wrote from). Where that cannot be told the actor is told by its program and the number its id carries.
fn label_of(s: &dyn BoardHost, a: &Actor, at: Ms) -> Option<String> {
    let seat = s.terminal_seat(a.terminal.as_deref()?)?;
    label_in(&seat, a, at)
}

/// [`label_of`] for the seat of the actor's terminal.
fn label_in(seat: &Seat, a: &Actor, at: Ms) -> Option<String> {
    let profile = a.profile().unwrap_or(&a.name);
    let runs = seat.program.as_deref().is_some_and(|p| p.eq_ignore_ascii_case(&agent_name(profile)));
    (runs && made_by(seat, at)).then(|| rundr_core::titles::safe(&seat.label, LABEL_CAP))
}

/// Whether the core created the terminal no later than `at`; where its record does not say, it cannot be told, and it is not.
fn made_by(seat: &Seat, at: Ms) -> bool {
    seat.created.is_some_and(|created| created <= at)
}

/// The actor as the window names it: [`words`] with what its terminal is doing, `at` being the time it wrote (the terminal must be no newer).
pub fn of(s: &dyn BoardHost, a: &Actor, at: Ms) -> String {
    words(a, label_of(s, a, at).as_deref())
}

/// When the holder of a claimed task made the claim, as far as its terminal may be told: only a claim the engine recorded as made from a live terminal of this machine (`rundr.folder`, which it
/// writes for no other) has a time, the claim's own (`claimed_at`: not the last renewal, which moves for as long as the holder works). The actor carries no machine, so for a claim with no such record an
/// unqualified address may be another machine's.
fn claim_time(task: &TaskRow) -> Option<Ms> {
    task.labels.contains_key("rundr.folder").then_some(task.claimed_at).flatten()
}

/// The terminal of a claimed task's holder: where it is and the way to it (the space's words, "Go to terminal"). Unlike the title ([`holder_of`], which needs proof that it is the same terminal), this holds
/// unless there is proof that it is not ([`other_than_the_claims`]): where a claim has no folder, no time, or the record no creation time, the address has a seat and the seat is the holder's, as it was
/// before any of those were known.
pub fn holder_seat(s: &dyn BoardHost, task: &TaskRow) -> Option<Seat> {
    claimed_from(task, s.terminal_seat(crate::terminal_of(task)?))
}

/// [`holder_seat`] for the seat the holder's address has now.
fn claimed_from(task: &TaskRow, seat: Option<Seat>) -> Option<Seat> {
    seat.filter(|seat| !other_than_the_claims(task, seat))
}

/// Proof that the terminal at the holder's address is not the one the claim was made from: the core created it after the claim, it runs another program than the holder's, or it is in a space of another
/// machine (an actor's address is its own machine's, and means nothing there). What is not known proves nothing.
fn other_than_the_claims(task: &TaskRow, seat: &Seat) -> bool {
    let later = task.claimed_at.zip(seat.created).is_some_and(|(claimed, created)| created > claimed);
    let program = task.holder.as_ref().map(|h| agent_name(h.profile().unwrap_or(&h.name)));
    let other = seat.program.as_deref().is_some_and(|p| program.as_deref().is_some_and(|mine| !p.eq_ignore_ascii_case(mine)));
    later || other || seat.remote
}

/// The holder of a claimed task as the window names it: [`words`] with what its terminal is doing where [`claim_time`] says it may be told.
pub fn holder_of(s: &dyn BoardHost, task: &TaskRow, holder: &Actor) -> String {
    words(holder, claim_time(task).and_then(|at| label_of(s, holder, at)).as_deref())
}

/// The assignee of a task as the window names it: its program and number, never what a terminal says; an assignment is somebody else's act, with no terminal it was made from.
pub fn assigned(a: &Actor) -> String {
    words(a, None)
}

/// Two actors' names for one sentence: never the same words for two actors.
fn pair(a: &Actor, a_label: Option<&str>, b: &Actor, b_label: Option<&str>) -> (String, String) {
    let (x, y) = (words(a, a_label), words(b, b_label));
    if x == y && a.id != b.id { (apart(a), apart(b)) } else { (x, y) }
}

/// The ids behind [`proposed_words`] for a tooltip: the words name an agent by its program and what it does, the ids are who it was.
pub fn proposed_help(task: &TaskRow) -> String {
    match &task.text_by {
        Some(author) => format!("Proposed by {}, text by {}", task.owner.id, author.id),
        None => format!("Proposed by {}", task.owner.id),
    }
}

/// `Proposed by claude-t1`, or `Proposed by claude-t2, text by claude-t1` when the task was made of a message another actor wrote: whose act and whose text the person lets through.
pub fn proposed_words(s: &dyn BoardHost, task: &TaskRow) -> String {
    let label = |a: &Actor| label_of(s, a, task.created_at);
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

    /// An address is reused after a core restart: the terminal at an actor's address may run another program, or none, or another session of the same program, and its title is then not the actor's.
    #[test]
    fn a_terminal_that_is_not_the_one_the_actor_wrote_from_never_lends_its_title() {
        let actor = agent("claude-t3", "t3");
        let wrote = 1_000;
        let seat = |program: Option<&str>, created: Option<Ms>| Seat { space: "work".into(), label: "Reading my bank statements".into(), program: program.map(str::to_owned), created, remote: false };
        assert_eq!(label_in(&seat(Some("Claude Code"), Some(wrote - 1)), &actor, wrote).as_deref(), Some("Reading my bank statements"));
        // Another program, none, another session of the same program (made after the actor wrote), and a record that does not say when it was made.
        for other in [seat(Some("Codex"), Some(1)), seat(Some("zsh"), Some(1)), seat(None, Some(1)), seat(Some("Claude Code"), Some(wrote + 1)), seat(Some("Claude Code"), None)] {
            let label = label_in(&other, &actor, wrote);
            assert_eq!(label, None, "{other:?}", other = (other.program, other.created));
            assert_eq!(words(&actor, label.as_deref()), "Claude Code (t3)");
        }
    }

    /// A claim lends its terminal's title only when the engine recorded the terminal as one of this machine's: an actor from another machine has an address that means nothing here.
    #[test]
    fn only_a_claim_recorded_from_a_terminal_of_this_machine_has_a_time_to_lend_by() {
        let (here, elsewhere) = (crate::fixtures::labelled(claimed("1", "A", agent("claude-t3", "t3"), HOUR, MIN), &[("rundr.folder", "/work")]), claimed("2", "B", agent("claude-t3", "t3"), HOUR, MIN));
        assert_eq!(claim_time(&here), here.claimed_at);
        assert!(claim_time(&here).is_some());
        assert_eq!(claim_time(&elsewhere), None);
    }

    /// The title needs proof that the terminal is the claim's; the place and the way to it hold unless there is proof it is not. A claim an older engine wrote (no folder, no time) or a record with no
    /// creation time still has its terminal, and a terminal made after the claim, another program, no terminal and another machine's do not.
    #[test]
    fn the_holders_terminal_holds_unless_it_is_proven_to_be_another() {
        let claim = |folder: bool, at: bool| {
            let mut t = claimed("1", "A", agent("claude-t3", "t3"), HOUR, MIN);
            if folder {
                t = crate::fixtures::labelled(t, &[("rundr.folder", "/work")]);
            }
            if !at {
                t.claimed_at = None;
            }
            t
        };
        let made = claim(true, true).claimed_at.expect("a claim has its time");
        let seat = |program: Option<&str>, created: Option<Ms>, remote: bool| Seat { space: "work".into(), label: "Reading my bank statements".into(), program: program.map(str::to_owned), created, remote };
        let known = || seat(Some("Claude Code"), Some(made), false);
        // (what is known, the seat at the address, whether the terminal is the holder's)
        let table: [(&str, TaskRow, Option<Seat>, bool); 8] = [
            ("everything known and matching", claim(true, true), Some(known()), true),
            ("no rundr.folder", claim(false, true), Some(known()), true),
            ("no claimed_at", claim(true, false), Some(known()), true),
            ("no created_ms", claim(true, true), Some(seat(Some("Claude Code"), None, false)), true),
            ("a terminal made after the claim", claim(true, true), Some(seat(Some("Claude Code"), Some(made + 1), false)), false),
            ("another program at the address", claim(true, true), Some(seat(Some("Codex"), Some(made), false)), false),
            ("another machine's space", claim(false, true), Some(seat(None, None, true)), false),
            ("no terminal at the address", claim(true, true), None, false),
        ];
        for (what, task, seat, holds) in table {
            assert_eq!(claimed_from(&task, seat).is_some(), holds, "{what}");
        }
        // Where the title cannot be proven it is the number the id carries, though the terminal is there.
        let (old, there) = (claim(false, false), seat(Some("Claude Code"), None, false));
        assert!(claimed_from(&old, Some(there)).is_some());
        assert_eq!(claim_time(&old), None);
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
