//! The words of the page: a lease and the age of a post, said so that they need no second look. Pure: the clock comes in. The words and the stamp that says when they read differently are made
//! from the same steps ([`lease_step`], [`age_step`]), so the page is drawn again at the instant a word changes, not before and not after.

use std::hash::{Hash, Hasher};

use rundr_board::{Ms, TaskRow};

const MINUTE: Ms = 60_000;
const HOUR: Ms = 60 * MINUTE;
const DAY: Ms = 24 * HOUR;

/// What is left of a lease, as the words say it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lease {
    Out,
    Under,
    Minutes(Ms),
    Hours(Ms),
}

/// How long ago something was, as the words say it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Age {
    Now,
    Minutes(Ms),
    Hours(Ms),
    Days(Ms),
}

pub fn lease_step(until: Ms, now: Ms) -> Lease {
    let left = until - now;
    if left <= 0 {
        Lease::Out
    } else if left < MINUTE {
        Lease::Under
    } else {
        let minutes = (left + MINUTE - 1) / MINUTE;
        if minutes >= 60 { Lease::Hours(minutes / 60) } else { Lease::Minutes(minutes) }
    }
}

pub fn age_step(at: Ms, now: Ms) -> Age {
    let past = (now - at).max(0);
    if past < MINUTE {
        Age::Now
    } else if past < HOUR {
        Age::Minutes(past / MINUTE)
    } else if past < DAY {
        Age::Hours(past / HOUR)
    } else {
        Age::Days(past / DAY)
    }
}

/// What is left of a lease that ends at `until`: "12 m left", "under a minute", "lease ran out".
pub fn lease(until: Ms, now: Ms) -> String {
    match lease_step(until, now) {
        Lease::Out => "lease ran out".to_owned(),
        Lease::Under => "under a minute".to_owned(),
        Lease::Minutes(m) => format!("{m} m left"),
        Lease::Hours(h) => format!("{h} h left"),
    }
}

/// Whether the lease is out or about to be: the words are in the warning ink.
pub fn lease_late(until: Ms, now: Ms) -> bool {
    matches!(lease_step(until, now), Lease::Out | Lease::Under)
}

/// How long ago `at` was: "just now", "4 m ago", "2 h ago", "3 d ago".
pub fn ago(at: Ms, now: Ms) -> String {
    match age_step(at, now) {
        Age::Now => "just now".to_owned(),
        Age::Minutes(m) => format!("{m} m ago"),
        Age::Hours(h) => format!("{h} h ago"),
        Age::Days(d) => format!("{d} d ago"),
    }
}

/// What of a place is not committed, in words; none when everything is. The engine counts lines of commits only (it reads no file of a worktree), so this is a count of files; `more`: it stopped
/// listing untracked files, and there are more than it counted.
pub fn uncommitted(files: u32, more: bool) -> Option<String> {
    match (files, more) {
        (0, false) => None,
        (n, true) => Some(format!("{n}+ uncommitted")),
        (1, false) => Some("1 file uncommitted".to_owned()),
        (n, false) => Some(format!("{n} files uncommitted")),
    }
}

/// The words of the page that move with the clock, as one number: the page is drawn again when it changes. Every age of a post, the age of the selected task's facts, and, while someone watches the
/// leases (`watching`: the engine runs), every lease. A step is a minute at most.
pub fn clock_stamp(tasks: &[TaskRow], now: Ms, watching: bool, selected: Option<&TaskRow>) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for t in tasks {
        if watching {
            t.until.map(|u| lease_step(u, now)).hash(&mut h);
        }
        age_step(t.last_post_at, now).hash(&mut h);
    }
    if let Some(t) = selected {
        age_step(t.changed_at, now).hash(&mut h);
        age_step(t.created_at, now).hash(&mut h);
    }
    h.finish().max(1)
}

#[cfg(test)]
#[path = "words_tests.rs"]
mod tests;
