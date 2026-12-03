//! The history's transitions: every state against every event (the tables below say where the cursor ends and what the app is asked to show).

use super::*;
use rundr_testkit::machine_table::{self, IGNORED, Spec, outcome};

fn tab(space: &str, id: &str) -> Place {
    Place { space: space.into(), at: Where::Tab(id.into()), detail: Detail::None }
}

fn state_variant(s: &Nav) -> &'static str {
    match s {
        Nav::Resting { .. } => "Resting",
        Nav::Going { .. } => "Going",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Observed { .. } => "Observed",
        Event::Back => "Back",
        Event::Forward => "Forward",
    }
}

fn name(p: &Place) -> String {
    match &p.at {
        Where::Tab(id) => format!("{}/{id}", p.space),
        Where::Changes => format!("{}/changes", p.space),
        Where::Files => format!("{}/files", p.space),
    }
}

fn show(s: &Nav) -> String {
    let named = |stack: &[Place], mark: usize| stack.iter().enumerate().map(|(i, p)| format!("{}{}", name(p), if i == mark { "*" } else { "" })).collect::<Vec<_>>().join(" ");
    match s {
        Nav::Resting { stack, at, pending } => format!("Resting [{}]{}", named(stack, *at), if pending.is_some() { " holding a jump" } else { "" }),
        Nav::Going { stack, from, target } => format!("Going [{}] from {from}", named(stack, *target)),
    }
}

fn run(s: Nav, e: Event) -> String {
    let before = show(&s);
    let (after, effects) = step(s, e, &|_: &Place| true);
    outcome(&before, &show(&after), &effects.iter().map(|Effect::Go(p)| format!("Go {}", name(p))).collect::<Vec<_>>())
}

const I: &str = IGNORED;

#[test]
fn every_state_meets_every_event() {
    let three = || vec![tab("a", "1"), tab("a", "2"), tab("a", "3")];
    let labels = ["observe the second", "observe a new tab", "observe the third", "observe the first", "back", "forward"];
    // Looking at a new place is an entry and drops what was ahead; looking at the one the cursor is on is nothing; Back and Forward ask the app to go and the next
    // look settles it; a look somewhere that is not the target is an ordinary visit from where the traversal began; a jump that was held counts as made.
    let table = machine_table::matrix(
        &labels,
        &[
            ("nothing seen", &["Resting [a/2*]", "Resting [a/9*]", "Resting [a/3*]", "Resting [a/1*]", I, I]),
            ("resting in the middle", &[I, "Resting [a/1 a/2 a/9*]", "Resting [a/1 a/2 a/3*]", "Resting [a/1 a/2 a/1*]", "Going [a/1* a/2 a/3] from 1 [Go a/1]", "Going [a/1 a/2 a/3*] from 1 [Go a/3]"]),
            ("resting at the end", &["Resting [a/1 a/2 a/3 a/2*]", "Resting [a/1 a/2 a/3 a/9*]", I, "Resting [a/1 a/2 a/3 a/1*]", "Going [a/1 a/2* a/3] from 2 [Go a/2]", I]),
            ("resting at the start", &["Resting [a/1 a/2*]", "Resting [a/1 a/9*]", "Resting [a/1 a/3*]", I, I, "Going [a/1 a/2* a/3] from 0 [Go a/2]"]),
            ("resting, a jump held", &["Resting [a/changes a/2*]", "Resting [a/changes a/9*]", "Resting [a/changes a/3*]", "Resting [a/changes a/1*]", "Going [a/changes* a/changes] from 1 [Go a/changes]", "Resting [a/changes a/changes*]"]),
            ("going back to the first", &["Resting [a/1 a/2* a/3]", "Resting [a/1 a/2 a/9*]", "Resting [a/1 a/2 a/3*]", "Resting [a/1* a/2 a/3]", I, "Going [a/1 a/2* a/3] from 1 [Go a/2]"]),
            ("going forward to the last", &["Resting [a/1 a/2* a/3]", "Resting [a/1 a/2 a/9*]", "Resting [a/1 a/2 a/3*]", "Resting [a/1 a/2 a/1*]", "Going [a/1 a/2* a/3] from 1 [Go a/2]", I]),
        ],
    );
    machine_table::check(Spec {
        what: "the back and forward history",
        states: vec![
            ("nothing seen", Nav::default()),
            ("resting in the middle", Nav::Resting { stack: three(), at: 1, pending: None }),
            ("resting at the end", Nav::Resting { stack: three(), at: 2, pending: None }),
            ("resting at the start", Nav::Resting { stack: three(), at: 0, pending: None }),
            ("resting, a jump held", Nav::Resting { stack: vec![Place { space: "a".into(), at: Where::Changes, detail: Detail::Review { file: "f".into(), ord: 0 } }], at: 0, pending: Some(Pending { detail: Detail::Review { file: "g".into(), ord: 9 }, since: 1.0 }) }),
            ("going back to the first", Nav::Going { stack: three(), from: 1, target: 0 }),
            ("going forward to the last", Nav::Going { stack: three(), from: 1, target: 2 }),
        ],
        events: labels
            .into_iter()
            .zip([Event::Observed { place: tab("a", "2"), now: 5.0 }, Event::Observed { place: tab("a", "9"), now: 5.0 }, Event::Observed { place: tab("a", "3"), now: 5.0 }, Event::Observed { place: tab("a", "1"), now: 5.0 }, Event::Back, Event::Forward])
            .collect(),
        state_variant,
        event_variant,
        state_variants: &["Resting", "Going"],
        event_variants: &["Observed", "Back", "Forward"],
        run,
        table: &table,
    });
}
