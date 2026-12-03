//! The range's drift: every state against every event, and the failure the flags allowed.

use super::*;
use rundr_testkit::machine_table::{self, IGNORED, Spec, outcome};

fn newer(commits: usize) -> Newer {
    Newer { base: "0".repeat(40), head: "f".repeat(40), commits }
}

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Settled { .. } => "Settled",
        State::Checking { .. } => "Checking",
        State::Refreshing { .. } => "Refreshing",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Look => "Look",
        Event::Found(_) => "Found",
        Event::Unchanged => "Unchanged",
        Event::LookFailed => "LookFailed",
        Event::Refresh => "Refresh",
        Event::Refreshed => "Refreshed",
        Event::RefreshFailed => "RefreshFailed",
    }
}

fn show(s: &State) -> String {
    let name = state_variant(s);
    match s.newer() {
        Some(n) => format!("{name}(newer {})", n.commits),
        None => name.to_owned(),
    }
}

fn run(mut s: State, e: Event) -> String {
    let before = show(&s);
    let effects = step(&mut s, e);
    outcome(&before, &show(&s), &effects.iter().map(|e| format!("{e:?}")).collect::<Vec<_>>())
}

const I: &str = IGNORED;

#[test]
fn every_state_meets_every_event() {
    let labels = ["look", "found a newer range", "unchanged", "look failed", "refresh", "refreshed", "refresh failed"];
    // A look is one at a time and only where nothing is out; a refresh needs a newer range, replaces a look that is out, and is one at a time; an answer counts only to the
    // thing it answers.
    let table = machine_table::matrix(
        &labels,
        &[
            ("current", &["Checking [Resolve]", I, I, I, "Settled [Declined]", I, I]),
            ("behind", &["Checking(newer 3) [Resolve]", I, I, I, "Refreshing(newer 3) [Load]", I, I]),
            ("looking, current", &[I, "Settled(newer 5)", "Settled", "Settled", "Checking [Declined]", I, I]),
            ("looking, behind", &[I, "Settled(newer 5)", "Settled", "Settled(newer 3)", "Refreshing(newer 3) [Load]", I, I]),
            ("refreshing", &[I, I, I, I, "Refreshing(newer 3) [Declined]", "Settled", "Settled(newer 3)"]),
        ],
    );
    machine_table::check(Spec {
        what: "a view's range against the repository's",
        states: vec![
            ("current", State::Settled { newer: None }),
            ("behind", State::Settled { newer: Some(newer(3)) }),
            ("looking, current", State::Checking { newer: None }),
            ("looking, behind", State::Checking { newer: Some(newer(3)) }),
            ("refreshing", State::Refreshing { newer: newer(3) }),
        ],
        events: labels.into_iter().zip([Event::Look, Event::Found(newer(5)), Event::Unchanged, Event::LookFailed, Event::Refresh, Event::Refreshed, Event::RefreshFailed]).collect(),
        state_variant,
        event_variant,
        state_variants: &["Settled", "Checking", "Refreshing"],
        event_variants: &["Look", "Found", "Unchanged", "LookFailed", "Refresh", "Refreshed", "RefreshFailed"],
        run,
        table: &table,
    });
}

#[test]
fn a_refresh_that_fails_over_a_look_that_was_out_leaves_the_view_free_to_look_again() {
    // The look was dropped by its load id when the refresh began, so its answer never came; the refresh failing must not leave the view believing it is still looking.
    let mut s = State::Checking { newer: Some(newer(2)) };
    assert_eq!(step(&mut s, Event::Refresh), [Effect::Load]);
    assert!(!s.is_checking());
    assert_eq!(step(&mut s, Event::RefreshFailed), []);
    assert_eq!(s.newer(), Some(&newer(2)), "the notice stays");
    assert_eq!(step(&mut s, Event::Look), [Effect::Resolve], "and the view looks again");
}
