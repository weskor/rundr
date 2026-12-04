//! Timers as one explicit state machine: when the next slot of an `at`, `every` or `cron` automation is due, and what happens at it. OpenCode's scheduling (`packages/core/src/automation.ts`:
//! `following`, `finished`, `expired`, `runDue`, `resume`) as a pure `step`, with the clock in the events.
//!
//! * **at**: once. A slot missed (the app was closed, the automation paused) runs once, late, when the automation says `catchUp` (the default), else it is skipped. After it, done.
//! * **every**: the phase is kept: a slot is `first + n * every`; after a run (or a downtime) the next slot is the first one after now, so missed slots do not run in a burst.
//! * **cron**: the next wall-clock slot in the zone after now; across a daylight-saving change the slot stays at its wall-clock time (see [`crate::time`]).
//! * A run is *late* when it starts a minute or more after its slot ([`LATE_AFTER`]). A slot that only comes up after `expires` never runs: the automation is `expired`.
//! * A run that cannot be settled (an infrastructure failure, not a script that failed) waits [`RETRY_AFTER`] and tries the same slot again.
//! * Resume: an `at` that fell due while paused keeps its slot (it runs once, late) unless it expired; a repeating timer resumes at its next slot.
//!
//! No I/O: the driver turns [`Effect::Wake`] into a wake-up and answers [`Effect::Fire`] with [`Event::Settled`].

use jiff::tz::TimeZone;

use crate::model::{Ms, Trigger};
use crate::time::{self, Cron, MINUTE};

/// A run this far past its slot is late.
pub const LATE_AFTER: Ms = MINUTE;
/// How long a slot whose run could not be settled waits before it is tried again.
pub const RETRY_AFTER: Ms = 5 * MINUTE;
/// A prompt may not repeat more often than this, nor code more often than [`MIN_CODE_EVERY`].
pub const MIN_PROMPT_EVERY: Ms = MINUTE;
pub const MIN_CODE_EVERY: Ms = 15 * time::SECOND;

/// What kind of schedule an automation has.
#[derive(Clone, Debug, PartialEq)]
pub enum Plan {
    Once { at: Ms, expires: Option<Ms>, catch_up: bool },
    Every { first: Ms, every: Ms, expires: Option<Ms>, catch_up: bool },
    Cron { cron: Cron, tz: TimeZone, expires: Option<Ms>, catch_up: bool },
}

impl Plan {
    fn expires(&self) -> Option<Ms> {
        match self {
            Plan::Once { expires, .. } | Plan::Every { expires, .. } | Plan::Cron { expires, .. } => *expires,
        }
    }

    fn catch_up(&self) -> bool {
        match self {
            Plan::Once { catch_up, .. } | Plan::Every { catch_up, .. } | Plan::Cron { catch_up, .. } => *catch_up,
        }
    }

    /// The first slot strictly after `now`, from the slot `due`; none for `at`.
    fn following(&self, due: Ms, now: Ms) -> Option<Ms> {
        match self {
            Plan::Once { .. } => None,
            Plan::Every { every, .. } => Some(due + ((now - due).div_euclid(*every) + 1) * every),
            Plan::Cron { cron, tz, .. } => cron.next(tz, now),
        }
    }

    /// Whether a run is the last: no next slot, or it would come after `expires`.
    fn finished(&self, next: Option<Ms>) -> bool {
        match next {
            None => true,
            Some(n) => self.expires().is_some_and(|e| n > e),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    Done,
    Expired,
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// Not a timer (an event trigger), or not started.
    Idle,
    /// Waiting for `due`.
    Armed { plan: Plan, due: Ms },
    /// The slot `due` was handed to the driver; its run is going on.
    Running { plan: Plan, due: Ms },
    /// The run of `due` could not be settled: tried again at `at`.
    Retry { plan: Plan, due: Ms, at: Ms },
    /// Paused: nothing fires. `running`: a run was going on when it was paused (it is counted when it ends, and the automation stays paused).
    Paused { plan: Plan, due: Ms, running: bool },
    Finished(Why),
}

/// How a run of a slot ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    /// Accepted (or quiet): the slot is used. `done`: the automation is done too.
    Ran { done: bool },
    /// The slot is used without a run (a skipped one).
    Passed,
    /// The slot is not used: the run could not be settled.
    Unsettled,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Start: `due` is the slot saved with the automation, or none for a new one (the first slot is computed from `now`).
    Load { now: Ms, plan: Plan, due: Option<Ms> },
    Tick { now: Ms },
    Settled { now: Ms, ended: Ended },
    Pause,
    Resume { now: Ms },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Wake the driver at this time.
    Wake(Ms),
    /// The next slot to keep with the automation (none: done).
    Next(Option<Ms>),
    /// Run the slot `due`, `late` or not.
    Fire { due: Ms, late: bool },
    /// The slot `due` is skipped (it was late and the automation does not catch up).
    Skip { due: Ms },
    /// The automation is over.
    Finish(Why),
}

fn expired(plan: &Plan, now: Ms) -> bool {
    plan.expires().is_some_and(|e| now > e)
}

/// The first slot of a new timer from `now`.
fn first_slot(plan: &Plan, now: Ms) -> Option<Ms> {
    match plan {
        Plan::Once { at, .. } => Some(*at),
        Plan::Every { first, .. } => Some(*first),
        Plan::Cron { cron, tz, .. } => cron.next(tz, now),
    }
}

fn arm(plan: Plan, due: Ms) -> (State, Vec<Effect>) {
    (State::Armed { plan, due }, vec![Effect::Next(Some(due)), Effect::Wake(due)])
}

fn finish(why: Why) -> (State, Vec<Effect>) {
    let effects = vec![Effect::Next(None), Effect::Finish(why.clone())];
    (State::Finished(why), effects)
}

/// The next state after the slot `due` is used up at `now`.
fn advance(plan: Plan, due: Ms, now: Ms, done: bool) -> (State, Vec<Effect>) {
    let next = plan.following(due, now);
    if done || plan.finished(next) { finish(Why::Done) } else { arm(plan, next.unwrap_or(due)) }
}

/// The slot a timer moves to once the slot `due` is used up at `now` (the phase kept: the first slot after now), or none when it was the last (an `at`, or the next would come after `expires`).
pub fn slot_after(plan: &Plan, due: Ms, now: Ms) -> Option<Ms> {
    let next = plan.following(due, now);
    if plan.finished(next) { None } else { next }
}

pub fn step(state: &mut State, event: Event) -> Vec<Effect> {
    let taken = std::mem::replace(state, State::Idle);
    let (next, effects) = match (taken, event) {
        (State::Idle, Event::Load { now, plan, due }) => match due.or_else(|| first_slot(&plan, now)) {
            Some(due) => arm(plan, due),
            None => finish(Why::Done),
        },
        (State::Armed { plan, due }, Event::Tick { now }) if now >= due => due_now(plan, due, now),
        (State::Retry { plan, due, at }, Event::Tick { now }) if now >= at => due_now(plan, due, now),
        (State::Running { plan, due }, Event::Settled { now, ended }) => match ended {
            Ended::Ran { done } => advance(plan, due, now, done),
            Ended::Passed => advance(plan, due, now, false),
            Ended::Unsettled => (State::Retry { plan, due, at: now + RETRY_AFTER }, vec![Effect::Wake(now + RETRY_AFTER)]),
        },
        (State::Paused { plan, due, running: true }, Event::Settled { now, ended }) => match ended {
            Ended::Ran { done: true } => finish(Why::Done),
            Ended::Ran { done: false } | Ended::Passed => {
                let next = plan.following(due, now);
                if plan.finished(next) { finish(Why::Done) } else { (State::Paused { plan, due: next.unwrap_or(due), running: false }, vec![Effect::Next(next)]) }
            }
            Ended::Unsettled => (State::Paused { plan, due, running: false }, Vec::new()),
        },
        (State::Armed { plan, due }, Event::Pause) | (State::Retry { plan, due, .. }, Event::Pause) => (State::Paused { plan, due, running: false }, Vec::new()),
        (State::Running { plan, due }, Event::Pause) => (State::Paused { plan, due, running: true }, Vec::new()),
        (State::Paused { plan, due, running: false }, Event::Resume { now }) => {
            if expired(&plan, now) {
                finish(Why::Expired)
            } else {
                // An `at` that fell due while paused keeps its slot and runs once, late; a repeating timer resumes at its next slot.
                let next = if due > now { Some(due) } else { plan.following(due, now).or(Some(due)) };
                let once = matches!(plan, Plan::Once { .. });
                if !once && plan.finished(next) { finish(Why::Done) } else { arm(plan, next.unwrap_or(due)) }
            }
        }
        (other, _) => (other, Vec::new()),
    };
    *state = next;
    effects
}

impl State {
    /// The slot being waited for.
    pub fn due(&self) -> Option<Ms> {
        match self {
            State::Armed { due, .. } | State::Running { due, .. } | State::Retry { due, .. } | State::Paused { due, .. } => Some(*due),
            State::Idle | State::Finished(_) => None,
        }
    }

    /// When the driver should look at this timer next.
    pub fn wake(&self) -> Option<Ms> {
        match self {
            State::Armed { due, .. } => Some(*due),
            State::Retry { at, .. } => Some(*at),
            _ => None,
        }
    }
}

/// What creating a timer fixes: the trigger as stored (a relative `at` becomes an instant), the zone, the first slot, the expiry.
pub struct Made {
    pub trigger: Trigger,
    pub tz: String,
    pub plan: Option<Plan>,
    pub expires_at: Option<Ms>,
}

/// OpenCode's `firstDue` and `resolveZone`, `expires` included: validates the trigger and reads its words. `code`: the automation runs a script (a shorter interval is allowed).
pub fn make(trigger: &Trigger, expires: Option<&str>, code: bool, catch_up: bool, default_tz: Option<&str>, now: Ms) -> Result<Made, String> {
    let named = match trigger {
        Trigger::At { tz, .. } | Trigger::Every { tz, .. } | Trigger::Cron { tz, .. } => tz.as_deref(),
        Trigger::Event { .. } | Trigger::Manual => None,
    };
    let tz = time::zone(named, default_tz)?;
    let expires_at = match expires {
        None => None,
        Some(text) => Some(time::parse_time(text, &tz, now).ok_or_else(|| format!("Invalid time: {text}"))?),
    };
    let (stored, plan) = match trigger {
        Trigger::Event { .. } | Trigger::Manual => (trigger.clone(), None),
        Trigger::At { at, tz: z } => {
            let when = time::parse_time(at, &tz, now).ok_or_else(|| format!("Invalid time: {at}"))?;
            if when <= now {
                return Err(format!("Time is in the past: {at}"));
            }
            let relative = at.trim().len() > 3 && at.trim()[..3].eq_ignore_ascii_case("in ");
            let stored = if relative { Trigger::At { at: crate::model::iso(when), tz: z.clone() } } else { trigger.clone() };
            (stored, Some(Plan::Once { at: when, expires: expires_at, catch_up }))
        }
        Trigger::Every { every, .. } => {
            let ms = time::parse_duration(every).ok_or_else(|| format!("Invalid duration: {every}"))?;
            let min = if code { MIN_CODE_EVERY } else { MIN_PROMPT_EVERY };
            if ms < min {
                return Err(if code { "every must be at least 15 seconds".into() } else { "every must be at least 1 minute".into() });
            }
            (trigger.clone(), Some(Plan::Every { first: now + ms, every: ms, expires: expires_at, catch_up }))
        }
        Trigger::Cron { cron, .. } => {
            let parsed = Cron::parse(cron)?;
            if parsed.next(&tz, now).is_none() {
                return Err(format!("cron never runs: {cron}"));
            }
            (trigger.clone(), Some(Plan::Cron { cron: parsed, tz: tz.clone(), expires: expires_at, catch_up }))
        }
    };
    if let (Some(plan), Some(e)) = (&plan, expires_at) {
        let first = first_slot(plan, now);
        if first.is_some_and(|f| f > e) {
            return Err("The automation expires before it first runs".into());
        }
    }
    Ok(Made { trigger: stored, tz: time::zone_name(&tz), plan, expires_at })
}

/// The plan of a stored definition (its trigger already valid): used when the app starts. `first` is the first slot of an `every` that was never run.
pub fn plan_of(trigger: &Trigger, tz: &str, expires_at: Option<Ms>, catch_up: bool, created: Ms) -> Option<Plan> {
    let zone = time::zone(Some(tz), None).ok()?;
    match trigger {
        Trigger::Event { .. } | Trigger::Manual => None,
        Trigger::At { at, .. } => time::parse_time(at, &zone, created).map(|at| Plan::Once { at, expires: expires_at, catch_up }),
        Trigger::Every { every, .. } => time::parse_duration(every).map(|every| Plan::Every { first: created + every, every, expires: expires_at, catch_up }),
        Trigger::Cron { cron, .. } => Cron::parse(cron).ok().map(|cron| Plan::Cron { cron, tz: zone, expires: expires_at, catch_up }),
    }
}

/// The next `n` slots of a timer trigger from `now`, for the editor's "next three runs" (an `at` has one). Empty for an event trigger or one that does not read.
pub fn next_runs(trigger: &Trigger, tz: &str, now: Ms, n: usize) -> Vec<Ms> {
    let Some(plan) = plan_of(trigger, tz, None, true, now) else { return Vec::new() };
    let mut due = match &plan {
        Plan::Once { at, .. } => *at,
        Plan::Every { first, .. } => *first,
        Plan::Cron { cron, tz, .. } => match cron.next(tz, now) {
            Some(d) => d,
            None => return Vec::new(),
        },
    };
    let mut out = vec![due];
    while out.len() < n {
        match plan.following(due, due) {
            Some(next) => {
                out.push(next);
                due = next;
            }
            None => break,
        }
    }
    out
}

/// The slot `due` has come: it never runs when it only comes up after `expires`, is skipped when it is late and the automation does not catch up, else it fires.
fn due_now(plan: Plan, due: Ms, now: Ms) -> (State, Vec<Effect>) {
    if expired(&plan, now) && now - due >= LATE_AFTER {
        return finish(Why::Expired);
    }
    let late = now - due >= LATE_AFTER;
    if late && !plan.catch_up() {
        let (s, mut e) = advance(plan, due, now, false);
        e.insert(0, Effect::Skip { due });
        return (s, e);
    }
    (State::Running { plan, due }, vec![Effect::Fire { due, late }])
}
