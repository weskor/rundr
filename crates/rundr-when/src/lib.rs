//! The one way the window writes a time (`docs/design-system.md`, "Times"): [`ago`] ("just now", "26 min ago", "1 h ago", "3 d ago"), [`until`] ("in 23 h", "now"), [`left`] ("12 min left"), [`duration`]
//! ("under 1 s", "45 s", "12 min", "1 h 5 min", "2 d 3 h"), [`short`] (its largest unit alone, for a narrow column: "45 s", "12 min", "1 h") and [`full`] for the tooltip ("5 Dec 2026, 09:34"). A list, a card, a header, a toast says a time with these and with no function of its own; the
//! figures are tabular (`ty::UI_TNUM`, `ty::UI_SMALL_TNUM`) so a column of them lines up: `rundr_ui::when::stamp` is the text element with both the words and the tooltip. The module is pure (no UI), so the model writes its times with it too; `rundr_ui::when` re-exports it.
//!
//! Every unit is floored, never rounded up: "59 min ago" becomes "1 h ago" at 60 minutes, not before. A unit is a space and an abbreviation (`s`, `min`, `h`, `d`, `mo`, `y`), never "26m" or "26 minutes".
//! The words are lowercase fragments of a sentence ("Started 26 min ago"); a time that stands alone in a cell or a title takes [`capitalised`] ("Just now", "Expired").
//!
//! **A list of times wakes when a word changes.** An idle window draws no frames, so nothing redraws "3 min ago" as time passes: the view that lists stamps asks its host for one redraw at
//! [`next_change`] of its soonest time (`tx.wake_after`, and its poll says it changed) while the list is on screen, so "just now" never shows a minute and a half and a list of old times sleeps for
//! hours. The tooltip's text is made once per time and kept ([`full`]); the person's zone is read once.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;

const SECOND: i64 = 1_000;
const MINUTE: i64 = 60 * SECOND;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
const MONTH: i64 = 30 * DAY;
/// Twelve months: a span this long is a year, never "12 mo".
const YEAR: i64 = 12 * MONTH;
/// A calendar year, what a count of years is made of.
const CALENDAR_YEAR: i64 = 365 * DAY;

/// The words for `span` (positive milliseconds) as a count and its unit: "26 min", "1 h", "3 d", "2 mo", "1 y". Under a minute is `None`.
fn units(span: i64) -> Option<String> {
    let (n, unit) = match span {
        s if s < MINUTE => return None,
        s if s < HOUR => (s / MINUTE, "min"),
        s if s < DAY => (s / HOUR, "h"),
        s if s < 2 * MONTH => (s / DAY, "d"),
        s if s < YEAR => (s / MONTH, "mo"),
        s => ((s / CALENDAR_YEAR).max(1), "y"),
    };
    Some(format!("{n} {unit}"))
}

/// How long before `now_ms` `at_ms` was (both milliseconds since the epoch): "just now", "26 min ago", "1 h ago", "3 d ago", "11 mo ago", "1 y ago". A time that has not come yet (another machine's clock a little ahead, a
/// clock that stepped back) is "just now": use [`until`] for what is meant to be in the future.
pub fn ago(at_ms: i64, now_ms: i64) -> String {
    units(now_ms.saturating_sub(at_ms)).map_or_else(|| "just now".to_owned(), |u| format!("{u} ago"))
}

/// How long ago something was when it is known as a length of time (not a time of day): "12 s ago", "1 min 59 s ago", "3 h ago", [`duration`]'s units, so a status 2 s old and one 59 s old read differently. Where
/// that is not needed, [`ago`] says "just now" under a minute.
pub fn since(ms: u64) -> String {
    format!("{} ago", duration(ms))
}

/// How long after `now_ms` `at_ms` is: "in under 1 min", "in 12 min", "in 23 h", "in 3 d". A time that has come is "now": use [`ago`] for what is meant to be in the past.
pub fn until(at_ms: i64, now_ms: i64) -> String {
    let ahead = at_ms.saturating_sub(now_ms);
    if ahead <= 0 {
        return "now".to_owned();
    }
    units(ahead).map_or_else(|| "in under 1 min".to_owned(), |u| format!("in {u}"))
}

/// What is left of a lease, a timer or a wait, `remaining_ms` from now, in [`duration`]'s two units: "12 min left", "1 h 59 min left", "2 d 3 h left", "under 1 min left"; none left is "expired".
/// Plain text, in no status colour: a time running out is not "you are needed". A person is told what is left, not half of it.
pub fn left(remaining_ms: i64) -> String {
    if remaining_ms <= 0 {
        return "expired".to_owned();
    }
    if remaining_ms < MINUTE {
        return "under 1 min left".to_owned();
    }
    format!("{} left", duration(remaining_ms.unsigned_abs()))
}

/// How long something took or will take, `ms` milliseconds: "under 1 s", "45 s", "1 min 59 s", "12 min", "1 h", "1 h 5 min", "2 d", "2 d 3 h". Two units at most, the second left out when it is nothing, and
/// seconds only under ten minutes (days run to 59, then "2 mo": a duration is not a month count).
pub fn duration(ms: u64) -> String {
    let ms = i64::try_from(ms).unwrap_or(i64::MAX);
    let pair = |big: i64, big_unit: &str, rest: i64, small: i64, small_unit: &str| {
        let n = rest / small;
        if n == 0 { format!("{big} {big_unit}") } else { format!("{big} {big_unit} {n} {small_unit}") }
    };
    match ms {
        m if m < SECOND => "under 1 s".to_owned(),
        m if m < MINUTE => format!("{} s", m / SECOND),
        m if m < 10 * MINUTE => pair(m / MINUTE, "min", m % MINUTE, SECOND, "s"),
        m if m < HOUR => format!("{} min", m / MINUTE),
        m if m < DAY => pair(m / HOUR, "h", m % HOUR, MINUTE, "min"),
        m => pair(m / DAY, "d", m % DAY, HOUR, "h"),
    }
}

/// How long something took or has lasted, for a column that is a few characters wide: only the largest unit, floored: "0 s", "42 s", "3 min", "1 h", "2 d". [`duration`] is the full form, which belongs in the
/// tooltip beside it.
pub fn short(ms: u64) -> String {
    let ms = i64::try_from(ms).unwrap_or(i64::MAX);
    units(ms).unwrap_or_else(|| format!("{} s", ms / SECOND))
}

/// `words` with its first letter a capital: the form of a time that stands alone ("Just now", "Under 1 s", "Expired").
pub fn capitalised(words: &str) -> String {
    let mut chars = words.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

/// The person's zone, read from the system once.
fn zone() -> &'static jiff::tz::TimeZone {
    static ZONE: OnceLock<jiff::tz::TimeZone> = OnceLock::new();
    ZONE.get_or_init(jiff::tz::TimeZone::system)
}

/// The full date and time of `at_ms` in the person's time zone, for a tooltip: "5 Dec 2026, 09:34". An out-of-range time is the number. Made once per time and kept (a tooltip's text is a `String` the
/// element carries every frame, so it is not formatted every frame).
pub fn full(at_ms: i64) -> String {
    thread_local! {
        static MADE: RefCell<HashMap<i64, String>> = RefCell::new(HashMap::new());
    }
    MADE.with_borrow_mut(|made| {
        // A window shows a few hundred times at most; a bound keeps a long-running one from growing with every time it ever drew.
        if made.len() >= 1024 {
            made.clear();
        }
        made.entry(at_ms).or_insert_with(|| full_in(at_ms, zone())).clone()
    })
}

/// [`full`] in `zone`: what the test pins.
fn full_in(at_ms: i64, zone: &jiff::tz::TimeZone) -> String {
    match jiff::Timestamp::from_millisecond(at_ms) {
        Ok(at) => at.to_zoned(zone.clone()).strftime("%-d %b %Y, %H:%M").to_string(),
        Err(_) => at_ms.to_string(),
    }
}

/// How long until the words of `at_ms` change: [`ago`] for a time at or before `now_ms`, [`until`] for one after it. A view that lists times asks its host for a redraw after the soonest
/// of these (`tx.wake_after`): "just now" changes at the minute it turns one, "3 h ago" in the hour after, and a list of times a month old sleeps for a day.
pub fn next_change(at_ms: i64, now_ms: i64) -> std::time::Duration {
    // The size of the step the words move in at `span`, as `units` counts.
    let step = |span: i64| match span {
        s if s < HOUR => MINUTE,
        s if s < DAY => HOUR,
        s if s < 2 * MONTH => DAY,
        s if s < YEAR => MONTH,
        _ => CALENDAR_YEAR,
    };
    let ahead = at_ms.saturating_sub(now_ms);
    let wait = if ahead > 0 {
        // Counting down: "in under 1 min" until it is now, then one step lower each time the span drops under a multiple of its step. A year's words are "1 y" from `YEAR` (360 days, where "11 mo" ends) up to
        // two calendar years, so "1 y" changes where the span drops under `YEAR`, not at a calendar year; from two calendar years on a year is a calendar year's step.
        if ahead < MINUTE { ahead } else if (YEAR..2 * CALENDAR_YEAR).contains(&ahead) { ahead - YEAR + 1 } else { ahead % step(ahead) + 1 }
    } else {
        // Counting up: "just now" until a minute, then the next multiple of the step.
        let span = now_ms.saturating_sub(at_ms);
        if span < MINUTE { MINUTE - span } else if span < YEAR { step(span) - span % step(span) } else { (span / CALENDAR_YEAR).max(1).saturating_add(1).saturating_mul(CALENDAR_YEAR) - span }
    };
    std::time::Duration::from_millis(wait.max(1).unsigned_abs())
}

/// The soonest [`next_change`] of `times`: what a list of stamps asks to wake after. `None` for no times.
pub fn soonest_change(times: impl IntoIterator<Item = i64>, now_ms: i64) -> Option<std::time::Duration> {
    times.into_iter().map(|at| next_change(at, now_ms)).min()
}

/// `YYYY-MM-DDTHH:MM:SS.mmmZ` for `ms` milliseconds after the epoch (what scenes and tests stamp a note with).
pub fn iso_from_millis(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60,
        ms.rem_euclid(1000)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000_000;

    #[test]
    fn a_past_time_is_written_one_way_at_every_edge_and_the_future_is_just_now() {
        let table: [(i64, &str); 17] = [
            (0, "just now"),
            (59 * SECOND + 999, "just now"),
            (MINUTE, "1 min ago"),
            (26 * MINUTE, "26 min ago"),
            (HOUR - 1, "59 min ago"),
            (HOUR, "1 h ago"),
            (HOUR + 59 * MINUTE, "1 h ago"),
            (23 * HOUR + 59 * MINUTE, "23 h ago"),
            (DAY, "1 d ago"),
            (59 * DAY, "59 d ago"),
            (60 * DAY, "2 mo ago"),
            (YEAR - 1, "11 mo ago"),
            (YEAR, "1 y ago"),
            (364 * DAY, "1 y ago"),
            (3 * CALENDAR_YEAR + 100 * DAY, "3 y ago"),
            (-3 * SECOND, "just now"),
            (-3 * HOUR, "just now"),
        ];
        for (ms, want) in table {
            assert_eq!(ago(NOW - ms, NOW), want, "{ms} ms ago");
        }
        assert!(ago(i64::MIN, i64::MAX).ends_with(" y ago"), "extremes do not overflow");
    }

    #[test]
    fn a_future_time_is_written_one_way_and_the_past_is_now() {
        let table: [(i64, &str); 9] = [(-DAY, "now"), (0, "now"), (1, "in under 1 min"), (MINUTE - 1, "in under 1 min"), (MINUTE, "in 1 min"), (HOUR, "in 1 h"), (23 * HOUR + 59 * MINUTE, "in 23 h"), (3 * DAY, "in 3 d"), (YEAR - 1, "in 11 mo")];
        for (ms, want) in table {
            assert_eq!(until(NOW + ms, NOW), want, "{ms} ms ahead");
        }
        assert!(until(i64::MAX, i64::MIN).starts_with("in "), "extremes do not overflow");
    }

    #[test]
    fn what_is_left_and_how_long_it_took_are_floored_and_say_their_unit() {
        let table = [
            (i64::MIN, "expired"),
            (0, "expired"),
            (1, "under 1 min left"),
            (MINUTE - 1, "under 1 min left"),
            (MINUTE, "1 min left"),
            (9 * MINUTE + 30 * SECOND, "9 min 30 s left"),
            (12 * MINUTE + 40 * SECOND, "12 min left"),
            (HOUR, "1 h left"),
            (HOUR + 59 * MINUTE + 59 * SECOND, "1 h 59 min left"),
            (2 * DAY, "2 d left"),
        ];
        for (ms, want) in table {
            assert_eq!(left(ms), want, "{ms} ms left");
        }
        let table: [(u64, &str); 12] = [
            (0, "under 1 s"),
            (999, "under 1 s"),
            (SECOND as u64, "1 s"),
            (45 * SECOND as u64, "45 s"),
            (MINUTE as u64, "1 min"),
            (119 * SECOND as u64, "1 min 59 s"),
            (10 * MINUTE as u64 + 30 * SECOND as u64, "10 min"),
            (12 * MINUTE as u64 + 59 * SECOND as u64, "12 min"),
            (HOUR as u64, "1 h"),
            (HOUR as u64 + 5 * MINUTE as u64, "1 h 5 min"),
            (DAY as u64, "1 d"),
            (2 * DAY as u64 + 3 * HOUR as u64 + 30 * MINUTE as u64, "2 d 3 h"),
        ];
        for (ms, want) in table {
            assert_eq!(duration(ms), want, "{ms} ms");
        }
        assert!(!duration(u64::MAX).is_empty(), "the largest duration is written, not a panic");
    }

    #[test]
    fn a_short_time_keeps_its_largest_unit_floored() {
        let table: [(u64, &str); 8] = [(0, "0 s"), (999, "0 s"), (42 * SECOND as u64, "42 s"), (59_999, "59 s"), (MINUTE as u64, "1 min"), (3 * MINUTE as u64 + 59 * SECOND as u64, "3 min"), (HOUR as u64 + 59 * MINUTE as u64, "1 h"), (2 * DAY as u64 + 23 * HOUR as u64, "2 d")];
        for (ms, want) in table {
            assert_eq!(short(ms), want, "{ms} ms");
        }
        assert!(short(u64::MAX).ends_with(" y"), "the largest time is written, not a panic");
    }

    /// A list that wakes at `next_change` shows the new words the moment it does, and never before: the words are the same one millisecond before and differ at it, past and future alike.
    #[test]
    fn a_list_wakes_when_a_word_changes_and_not_before() {
        let pasts = [0, 1, 59 * SECOND, MINUTE, 90 * SECOND, HOUR - 1, HOUR + 5 * MINUTE, DAY + HOUR, 59 * DAY, 60 * DAY + 3 * DAY, YEAR - 1, YEAR, CALENDAR_YEAR + 5 * DAY];
        for span in pasts {
            let at = NOW - span;
            let wait = next_change(at, NOW).as_millis() as i64;
            assert_ne!(ago(at, NOW + wait), ago(at, NOW), "{span} ms ago: the words change at {wait} ms");
            assert_eq!(ago(at, NOW + wait - 1), ago(at, NOW), "{span} ms ago: nothing changes before {wait} ms");
        }
        // Counting down across the year edge: "11 mo" until 360 days, "1 y" from there to two calendar years, "2 y" after, with the calendar year's 365 days inside "1 y" and no word change at it.
        let futures = [1, 30 * SECOND, MINUTE - 1, MINUTE, 90 * SECOND, HOUR, 5 * HOUR + 7, 3 * DAY, 70 * DAY, YEAR - 1, YEAR, YEAR + 1, YEAR + 3 * DAY, CALENDAR_YEAR - 1, CALENDAR_YEAR, CALENDAR_YEAR + 5 * DAY, 2 * CALENDAR_YEAR - 1, 2 * CALENDAR_YEAR, 3 * CALENDAR_YEAR + 100 * DAY];
        for ahead in futures {
            let at = NOW + ahead;
            let wait = next_change(at, NOW).as_millis() as i64;
            assert_ne!(until(at, NOW + wait), until(at, NOW), "{ahead} ms ahead: the words change at {wait} ms");
            assert_eq!(until(at, NOW + wait - 1), until(at, NOW), "{ahead} ms ahead: nothing changes before {wait} ms");
        }
        assert_eq!(soonest_change([NOW - 3 * DAY, NOW - 30 * SECOND], NOW), Some(next_change(NOW - 30 * SECOND, NOW)));
        assert_eq!(soonest_change([], NOW), None);
    }

    #[test]
    fn a_time_that_stands_alone_takes_a_capital() {
        assert_eq!(capitalised(&ago(NOW, NOW)), "Just now");
        assert_eq!(capitalised(&left(0)), "Expired");
        assert_eq!(capitalised(""), "");
    }

    #[test]
    fn the_tooltip_is_the_full_date_and_time_in_the_zone_given() {
        // 2026-12-05 09:34:56 UTC.
        let at = 1_796_463_296_000;
        assert_eq!(full_in(at, &jiff::tz::TimeZone::UTC), "5 Dec 2026, 09:34");
        let plus_two = jiff::tz::TimeZone::fixed(jiff::tz::offset(2));
        assert_eq!(full_in(at, &plus_two), "5 Dec 2026, 11:34");
        assert_eq!(full_in(i64::MAX, &jiff::tz::TimeZone::UTC), i64::MAX.to_string());
    }
}
