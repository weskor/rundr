//! The transitions of the skills' follower: every state against every event (the table, checked whole by `machine_table`).

use crate::launch::Mode;
use crate::wire::*;
use rundr_testkit::machine_table::{self, IGNORED, Spec, outcome};

fn mode(m: Mode) -> &'static str {
    match m {
        Mode::Off => "off",
        Mode::Started => "started",
        Mode::Installed => "installed",
    }
}

fn show(s: &State) -> String {
    match s {
        State::Idle { seen: None } => "Idle(-)".to_owned(),
        State::Idle { seen: Some(m) } => format!("Idle({})", mode(*m)),
        State::Working { ask, seen, then: None } => format!("Working({}, {})", ask.words(), mode(*seen)),
        State::Working { ask, seen, then: Some(m) } => format!("Working({}, {}, then {})", ask.words(), mode(*seen), mode(*m)),
    }
}

fn variant(s: &State) -> &'static str {
    match s {
        State::Idle { .. } => "Idle",
        State::Working { .. } => "Working",
    }
}

fn event_variant(e: &Event) -> &'static str {
    match e {
        Event::Setting(_) => "Setting",
        Event::Done => "Done",
    }
}

fn run(mut s: State, e: Event) -> String {
    let before = show(&s);
    let effects = step(&mut s, e);
    outcome(&before, &show(&s), &effects.iter().map(|e| format!("{e:?}")).collect::<Vec<_>>())
}

#[test]
fn every_state_meets_every_event() {
    let table = machine_table::matrix(
        &["off", "started", "installed", "done"],
        &[
            ("start", &["Working(release, off) [Run(Release)]", "Working(release, started) [Run(Release)]", "Working(keep, installed) [Run(Keep)]", IGNORED]),
            ("idle-off", &[IGNORED, "Idle(started)", "Working(install, installed) [Run(Install)]", IGNORED]),
            ("idle-started", &["Idle(off)", IGNORED, "Working(install, installed) [Run(Install)]", IGNORED]),
            ("idle-installed", &["Working(uninstall, off) [Run(Uninstall)]", "Working(uninstall, started) [Run(Uninstall)]", IGNORED, IGNORED]),
            ("working", &["Working(install, installed, then off)", "Working(install, installed, then started)", "Working(install, installed, then installed)", "Idle(installed)"]),
            ("queued", &["Working(install, installed, then off)", IGNORED, "Working(install, installed, then installed)", "Working(uninstall, started) [Run(Uninstall)]"]),
        ],
    );
    machine_table::check(Spec {
        what: "the skills' follower",
        states: vec![
            ("start", State::Idle { seen: None }),
            ("idle-off", State::Idle { seen: Some(Mode::Off) }),
            ("idle-started", State::Idle { seen: Some(Mode::Started) }),
            ("idle-installed", State::Idle { seen: Some(Mode::Installed) }),
            ("working", State::Working { ask: Ask::Install, seen: Mode::Installed, then: None }),
            ("queued", State::Working { ask: Ask::Install, seen: Mode::Installed, then: Some(Mode::Started) }),
        ],
        events: vec![("off", Event::Setting(Mode::Off)), ("started", Event::Setting(Mode::Started)), ("installed", Event::Setting(Mode::Installed)), ("done", Event::Done)],
        state_variant: variant,
        event_variant,
        state_variants: &["Idle", "Working"],
        event_variants: &["Setting", "Done"],
        run,
        table: &table,
    });
}
