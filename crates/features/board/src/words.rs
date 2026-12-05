//! The words of the page that move with the clock. Times are `rundr_ui::when`'s ("26 min ago", "12 min left"); this module only says when the page is drawn again: at the instant one of them
//! reads differently ([`next_change`]), and not otherwise. Pure: the clock comes in.

use rundr_board::{Ms, TaskRow};
use rundr_ui::when;

const SECOND: Ms = 1_000;
const MINUTE: Ms = 60 * SECOND;

/// What is left of a lease that ends at `until`, in whole minutes (a lease is never counted down in seconds): "12 min left", "1 h 59 min left", "under 1 min left", "expired".
pub fn lease(until: Ms, now: Ms) -> String {
    let left = until - now;
    when::left(if left < MINUTE { left } else { (left + MINUTE - 1) / MINUTE * MINUTE })
}

/// How long until [`lease`]'s words read differently: when the minute turns, or when the lease ends.
fn lease_change(until: Ms, now: Ms) -> Ms {
    let left = until - now;
    if left <= 0 { Ms::MAX } else if left < MINUTE { left } else if left == MINUTE { 1 } else { (left - 1) % MINUTE + 1 }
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

/// How long until a word of the page that moves with the clock reads differently: the soonest of every row's last post (`when::ago`), the selected task's own times, and, while someone watches the
/// leases (`watching`: the engine runs), every lease; `extra` is more times said with `ago` (the snapshot's own). A minute at most when anything is listed.
pub fn next_change(tasks: &[TaskRow], now: Ms, watching: bool, selected: Option<&TaskRow>, extra: Option<Ms>) -> Ms {
    let ago = |at: Ms| when::next_change(at, now).as_millis() as Ms;
    let mut soonest = extra.map_or(Ms::MAX, ago);
    for t in tasks {
        if watching && let Some(u) = t.until {
            soonest = soonest.min(lease_change(u, now));
        }
        soonest = soonest.min(ago(t.last_post_at));
    }
    if let Some(t) = selected {
        soonest = soonest.min(ago(t.changed_at)).min(ago(t.created_at));
    }
    soonest
}

#[cfg(test)]
#[path = "words_tests.rs"]
mod tests;
