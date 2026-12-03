//! Test support for the rule "explicit state machines" (`docs/architecture.md`): the transition table of a machine, checked whole.
//!
//! A machine's table test lists representatives of every state and of every event, and one row for every pair of them: what the pair does, written as the
//! state it ends in and the effects it returns. [`check`] fails when a pair has no row, when a row names a state or an event that is not listed, when a
//! variant of the machine has no representative (the machine's own `variant` functions are exhaustive matches, so a new variant does not compile until it is named,
//! and the list of names beside them must grow with it), and when `step` does something else than its row says. A state and an event that do nothing to each
//! other have a row too (the state stays, no effects): ignoring is a decision written down.

use std::collections::{BTreeMap, BTreeSet};

pub struct Spec<'t, S, E> {
    /// What the machine is, for the failure's words.
    pub what: &'static str,
    /// Representatives: a label unique within the list and a value. Several of one variant are welcome (with and without data).
    pub states: Vec<(&'static str, S)>,
    pub events: Vec<(&'static str, E)>,
    /// The variant of a value: an exhaustive `match`, so a new variant fails to compile until it is named here.
    pub state_variant: fn(&S) -> &'static str,
    pub event_variant: fn(&E) -> &'static str,
    /// Every variant's name; the representatives must cover all of them.
    pub state_variants: &'static [&'static str],
    pub event_variants: &'static [&'static str],
    /// One step from a state and an event: what the state became and what was asked, as one line (`describe`).
    pub run: fn(S, E) -> String,
    /// `(state label, event label, outcome)`: every pair, once.
    pub table: &'t [(&'static str, &'static str, &'static str)],
}

pub fn check<S: Clone, E: Clone>(spec: Spec<'_, S, E>) {
    let mut problems: Vec<String> = Vec::new();
    let covered = |names: BTreeSet<&str>, all: &[&str], kind: &str, problems: &mut Vec<String>| {
        for n in all {
            if !names.contains(n) {
                problems.push(format!("no {kind} representative of the variant {n}"));
            }
        }
        for n in &names {
            if !all.contains(n) {
                problems.push(format!("a {kind} of the variant {n}, which the list of variants does not name"));
            }
        }
    };
    covered(spec.states.iter().map(|(_, s)| (spec.state_variant)(s)).collect(), spec.state_variants, "state", &mut problems);
    covered(spec.events.iter().map(|(_, e)| (spec.event_variant)(e)).collect(), spec.event_variants, "event", &mut problems);
    let mut rows: BTreeMap<(&str, &str), (&str, usize)> = BTreeMap::new();
    for (s, e, outcome) in spec.table {
        if !spec.states.iter().any(|(l, _)| l == s) {
            problems.push(format!("a row names the state {s:?}, which is not listed"));
        }
        if !spec.events.iter().any(|(l, _)| l == e) {
            problems.push(format!("a row names the event {e:?}, which is not listed"));
        }
        let entry = rows.entry((s, e)).or_insert((outcome, 0));
        entry.1 += 1;
    }
    for ((s, e), (_, n)) in &rows {
        if *n > 1 {
            problems.push(format!("{s} x {e} has {n} rows"));
        }
    }
    for (sl, s) in &spec.states {
        for (el, e) in &spec.events {
            let got = (spec.run)(s.clone(), e.clone());
            match rows.get(&(*sl, *el)) {
                None => problems.push(format!("no row for {sl} x {el} (it does: {got})")),
                Some((want, _)) if *want != got => problems.push(format!("{sl} x {el}: the table says {want:?}, step does {got:?}")),
                Some(_) => {}
            }
        }
    }
    assert!(problems.is_empty(), "the transition table of {}:\n  {}", spec.what, problems.join("\n  "));
}

/// The row text of a pair that changes nothing: the state is what it was and nothing is asked.
pub const IGNORED: &str = "ignored";

/// What a step did, as a table row says it: [`IGNORED`], or the state it ended in and, in brackets, the effects it returned.
pub fn outcome(before: &str, after: &str, effects: &[String]) -> String {
    match (before == after, effects.is_empty()) {
        (true, true) => IGNORED.to_owned(),
        (_, true) => after.to_owned(),
        (_, false) => format!("{after} [{}]", effects.join(", ")),
    }
}

/// A table written as a matrix: one line per state, its outcomes in the order of `events` (the labels the spec lists them under), so no pair's label is typed twice.
pub fn matrix(events: &[&'static str], rows: &[(&'static str, &[&'static str])]) -> Vec<(&'static str, &'static str, &'static str)> {
    let mut table = Vec::new();
    for (state, outcomes) in rows {
        assert_eq!(outcomes.len(), events.len(), "{state}: {} outcomes for {} events", outcomes.len(), events.len());
        for (event, outcome) in events.iter().zip(outcomes.iter()) {
            table.push((*state, *event, *outcome));
        }
    }
    table
}
