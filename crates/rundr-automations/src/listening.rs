//! Whether an automation is **listening right now**: the one answer every surface asks (the Automations page's rows and detail, the sidebar's mark, `rundr automation why`). Nothing says "Live", "Active"
//! in green or "next run" for an automation unless this says yes, because an automation that is on but whose engine is not running, is an older build, is handing over, has lost its core or has a
//! source that is down does not fire: a statement that it does would be wrong.
//!
//! Pure: the engine's state ([`EngineState`]), the automation's own status and the health of its source go in, a verdict comes out.

use crate::engine::live::{CoreFact, EngineState};
use crate::model::Status;

/// What an automation listens to, as far as its health goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// A timer: the engine's own clock.
    Timer,
    /// The merge request's poll (`forge`).
    Forge,
    /// A checkout's git facts: the engine's own poll.
    Git,
    /// An agent's events: herdr-core's event stream.
    Agent,
}

/// Why an automation that is on is not listening.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Not {
    /// No engine runs: why, in words ([`crate::engine::live::NotRunning::words`]).
    EngineDown(String),
    /// An engine of an older build runs: it is not the one that runs this build's automations.
    EngineOlder,
    /// The engine is handing over to a newer one: it takes no new run.
    HandingOver,
    /// The engine has no connection to herdr-core (`agent` events and every delivery need it).
    CoreAway(String),
    /// The source's own trouble (a forge poll that was given up on, a CLI that is missing or signed out), as the engine said it.
    SourceDown(String),
    /// The automation is not active at all (paused, waiting for review, off here, done).
    NotActive,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Listens {
    Yes,
    No(Not),
}

impl Listens {
    pub fn is_yes(&self) -> bool {
        matches!(self, Listens::Yes)
    }

    /// The sentence the page and `why` say where it is not listening: "Not listening: the engine is not running".
    pub fn words(&self) -> Option<String> {
        let Listens::No(why) = self else { return None };
        Some(match why {
            Not::NotActive => return None,
            Not::EngineDown(_) => "Not listening: the engine is not running".to_owned(),
            Not::EngineOlder => "Not listening: the engine is an older version; restart it".to_owned(),
            Not::HandingOver => "Not listening: the engine is handing over to a newer one".to_owned(),
            Not::CoreAway(why) => format!("Not listening: the engine has no connection to herdr-core ({why})"),
            Not::SourceDown(why) => format!("Not listening: {why}"),
        })
    }
}

/// The source a trigger listens to.
pub fn source_of(trigger: &crate::model::Trigger) -> Source {
    use crate::model::Trigger;
    match trigger {
        Trigger::Event { server, .. } => match server.as_str() {
            "forge" => Source::Forge,
            "git" => Source::Git,
            _ => Source::Agent,
        },
        _ => Source::Timer,
    }
}

/// The facts a verdict reads.
#[derive(Clone, Copy, Debug)]
pub struct Facts<'a> {
    pub engine: &'a EngineState,
    /// The automation's own status in the workspace (or the definition's): `Active` is the only one that listens.
    pub status: Status,
    pub source: Source,
    /// The source's trouble in this workspace, in words, as the engine said it (`LiveWorkspace::trouble`): none when it is fine or not reported.
    pub trouble: Option<&'a str>,
}

/// Is the automation listening right now?
pub fn listens(f: Facts<'_>) -> Listens {
    if f.status != Status::Active {
        return Listens::No(Not::NotActive);
    }
    match f.engine {
        EngineState::NotRunning(why) => Listens::No(Not::EngineDown(why.words())),
        EngineState::Running { older: true, .. } => Listens::No(Not::EngineOlder),
        EngineState::Running { draining: true, .. } => Listens::No(Not::HandingOver),
        EngineState::Running { core, .. } => match (core, f.source) {
            (Some(CoreFact::Waiting { why, .. }), Source::Agent) => Listens::No(Not::CoreAway(why.clone())),
            _ => match f.trouble {
                Some(why) if matches!(f.source, Source::Forge) => Listens::No(Not::SourceDown(why.to_owned())),
                _ => Listens::Yes,
            },
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::live::NotRunning;
    use crate::lease::Version;

    fn running(core: Option<CoreFact>, older: bool, draining: bool) -> EngineState {
        EngineState::Running { pid: 1, since: 0, version: Version::default(), core, draining, socket: None, older }
    }

    fn at(engine: &EngineState, status: Status, source: Source, trouble: Option<&str>) -> Listens {
        listens(Facts { engine, status, source, trouble })
    }

    /// The harm: a surface that says "listening" while nothing is. No engine state but a healthy, current, connected engine makes an active automation listen, for every source.
    #[test]
    fn an_engine_that_is_down_older_or_handing_over_makes_nothing_listen() {
        for source in [Source::Timer, Source::Forge, Source::Git, Source::Agent] {
            for down in [NotRunning::Never, NotRunning::Stopped, NotRunning::Gone { pid: 4, last_seen: 9 }, NotRunning::Silent { pid: 4, last_seen: 9 }] {
                let engine = EngineState::NotRunning(down);
                let v = at(&engine, Status::Active, source, None);
                assert!(!v.is_yes(), "{source:?} listens with no engine");
                assert_eq!(v.words().as_deref(), Some("Not listening: the engine is not running"));
            }
            assert!(!at(&running(None, true, false), Status::Active, source, None).is_yes());
            assert!(!at(&running(None, false, true), Status::Active, source, None).is_yes());
            assert!(at(&running(Some(CoreFact::Connected { id: "c".into(), version: "1".into() }), false, false), Status::Active, source, None).is_yes());
        }
    }

    #[test]
    fn only_an_active_automation_listens_and_a_paused_one_says_nothing_about_the_engine() {
        let engine = running(None, false, false);
        for status in [Status::Paused, Status::Done] {
            let v = at(&engine, status, Source::Forge, None);
            assert_eq!(v, Listens::No(Not::NotActive));
            assert_eq!(v.words(), None);
        }
    }

    #[test]
    fn a_core_that_is_away_stops_agent_events_and_a_forge_poll_that_was_given_up_stops_forge_ones() {
        let away = running(Some(CoreFact::Waiting { why: "connecting".into(), since: 1 }), false, false);
        assert!(!at(&away, Status::Active, Source::Agent, None).is_yes());
        assert!(at(&away, Status::Active, Source::Timer, None).is_yes());
        let ok = running(None, false, false);
        let v = at(&ok, Status::Active, Source::Forge, Some("the request poll was given up on"));
        assert_eq!(v.words().as_deref(), Some("Not listening: the request poll was given up on"));
        assert!(at(&ok, Status::Active, Source::Git, Some("the request poll was given up on")).is_yes());
    }
}
