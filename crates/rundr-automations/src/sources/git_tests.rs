//! The git-events machine: every state against every look.

use rundr_testkit::machine_table::{self, Spec, outcome};
use crate::sources::git::{Effect, Event, Facts, State, step};

fn facts(target: Option<&str>, sha: Option<&str>, behind: Option<u32>, dirty: u32) -> Facts {
    Facts { head: "h1".into(), branch: "feat".into(), target: target.map(str::to_owned), target_sha: sha.map(str::to_owned), behind, dirty }
}

fn label(s: &State) -> String {
    match s {
        State::Unseen => "Unseen".into(),
        State::Seen { target, target_sha, behind, dirty } => format!("Seen({}@{}, behind {}, {})", target.as_deref().unwrap_or("-"), target_sha.as_deref().unwrap_or("-"), behind.map_or("?".to_owned(), |b| b.to_string()), if *dirty { "dirty" } else { "clean" }),
    }
}

fn effect(e: &Effect) -> String {
    let Effect::Emit(ev) = e;
    match ev.event.as_str() {
        "behind" => format!("behind {} (was {})", ev.data["behind"], ev.data["previous"]),
        other => other.to_owned(),
    }
}

fn run(mut state: State, event: Event) -> String {
    let before = label(&state);
    let effects = step(&mut state, event);
    outcome(&before, &label(&state), &effects.iter().map(effect).collect::<Vec<_>>())
}

fn state_variant(s: &State) -> &'static str {
    match s {
        State::Unseen => "Unseen",
        State::Seen { .. } => "Seen",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Look { .. } => "Look",
        Event::Forget => "Forget",
    }
}

#[test]
fn every_state_meets_every_event() {
    let seen = |sha: &str, behind: u32, dirty: bool| State::Seen { target: Some("origin/main".into()), target_sha: Some(sha.into()), behind: Some(behind), dirty };
    let states = vec![("unseen", State::Unseen), ("seen-clean", seen("aaa", 0, false)), ("seen-dirty", seen("aaa", 0, true)), ("seen-behind", seen("aaa", 3, false))];
    let look = |f: Facts| Event::Look { now: 5_000, facts: f };
    let events = vec![
        ("same", look(facts(Some("origin/main"), Some("aaa"), Some(0), 0))),
        ("target-moved", look(facts(Some("origin/main"), Some("bbb"), Some(0), 0))),
        ("fell-behind", look(facts(Some("origin/main"), Some("aaa"), Some(5), 0))),
        ("got-dirty", look(facts(Some("origin/main"), Some("aaa"), Some(0), 2))),
        ("got-clean", look(facts(Some("origin/main"), Some("aaa"), Some(3), 0))),
        ("another-target", look(facts(Some("origin/develop"), Some("ccc"), Some(9), 0))),
        ("git-cannot-say", look(facts(None, None, None, 0))),
        ("forget", Event::Forget),
    ];
    let order = ["same", "target-moved", "fell-behind", "got-dirty", "got-clean", "another-target", "git-cannot-say", "forget"];
    let table = machine_table::matrix(&order, TABLE);
    machine_table::check(Spec {
        what: "the git events machine",
        states,
        events,
        state_variant,
        event_variant,
        state_variants: &["Unseen", "Seen"],
        event_variants: &["Look", "Forget"],
        run: |s, e| run(s, e),
        table: &table,
    });
}

const I: &str = "ignored";
const MAIN_0: &str = "Seen(origin/main@aaa, behind 0, clean)";
const MAIN_B: &str = "Seen(origin/main@bbb, behind 0, clean)";
const MAIN_5: &str = "Seen(origin/main@aaa, behind 5, clean)";
const MAIN_3: &str = "Seen(origin/main@aaa, behind 3, clean)";
const DEV: &str = "Seen(origin/develop@ccc, behind 9, clean)";
const NONE: &str = "Seen(-@-, behind ?, clean)";

/// One line per state, its outcomes in the order of the events. A first look, and a look at another target, only fill in: they are not news.
const TABLE: &[(&str, &[&str])] = &[
    ("unseen", &[MAIN_0, MAIN_B, MAIN_5, "Seen(origin/main@aaa, behind 0, dirty)", MAIN_3, DEV, NONE, I]),
    ("seen-clean", &[I, "Seen(origin/main@bbb, behind 0, clean) [target.moved]", "Seen(origin/main@aaa, behind 5, clean) [behind 5 (was 0)]", "Seen(origin/main@aaa, behind 0, dirty) [tree.dirty]", "Seen(origin/main@aaa, behind 3, clean) [behind 3 (was 0)]", DEV, NONE, "Unseen"]),
    ("seen-dirty", &["Seen(origin/main@aaa, behind 0, clean) [tree.clean]", "Seen(origin/main@bbb, behind 0, clean) [target.moved, tree.clean]", "Seen(origin/main@aaa, behind 5, clean) [behind 5 (was 0), tree.clean]", I, "Seen(origin/main@aaa, behind 3, clean) [behind 3 (was 0), tree.clean]", "Seen(origin/develop@ccc, behind 9, clean) [tree.clean]", "Seen(-@-, behind ?, clean) [tree.clean]", "Unseen"]),
    ("seen-behind", &["Seen(origin/main@aaa, behind 0, clean) [behind 0 (was 3)]", "Seen(origin/main@bbb, behind 0, clean) [target.moved, behind 0 (was 3)]", "Seen(origin/main@aaa, behind 5, clean) [behind 5 (was 3)]", "Seen(origin/main@aaa, behind 0, dirty) [behind 0 (was 3), tree.dirty]", I, DEV, NONE, "Unseen"]),
];
