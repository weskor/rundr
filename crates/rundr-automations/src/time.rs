//! Reading the words of a schedule, and the clock arithmetic behind `at`, `every` and `cron`: durations ("90 seconds"), times ("in 10 minutes", an instant with an
//! offset, a wall-clock time in a zone), and a five-field cron line with its zone. OpenCode's (`packages/core/src/automation.ts`: `parseTime`, `nextCron`, `following`),
//! on `jiff` instead of Effect's `DateTime`.
//!
//! Daylight saving: a wall-clock time that does not exist (the hour skipped in spring) happens at the first moment after the gap; one that happens twice (the hour
//! repeated in autumn) is its first occurrence. A cron slot is a wall-clock time, so `0 9 * * *` stays at 09:00 on both sides of a change; a repeated hour does not run a slot twice
//! (a slot at or before the time asked from is stepped over).

use std::str::FromStr;

use jiff::civil::{self, Date, DateTime};
use jiff::tz::TimeZone;
use jiff::{Timestamp, Zoned};

use crate::model::Ms;

pub const SECOND: Ms = 1_000;
pub const MINUTE: Ms = 60 * SECOND;
pub const HOUR: Ms = 60 * MINUTE;
pub const DAY: Ms = 24 * HOUR;

/// "90 seconds", "5 minutes", "2 hours", "1 day", "1.5 hours": a positive amount and a unit. Short forms (`s`, `m`, `h`, `d`) are accepted as well. `None` when it is not one.
pub fn parse_duration(text: &str) -> Option<Ms> {
    let text = text.trim();
    let end = text.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(text.len());
    let (amount, unit) = text.split_at(end);
    if amount.is_empty() || amount.starts_with('.') || amount.ends_with('.') || amount.matches('.').count() > 1 {
        return None;
    }
    let amount: f64 = amount.parse().ok()?;
    let unit = unit.trim().to_ascii_lowercase();
    let per: f64 = match unit.as_str() {
        "ms" | "milli" | "millis" | "millisecond" | "milliseconds" => 1.0,
        "s" | "sec" | "secs" | "second" | "seconds" => SECOND as f64,
        "m" | "min" | "mins" | "minute" | "minutes" => MINUTE as f64,
        "h" | "hr" | "hrs" | "hour" | "hours" => HOUR as f64,
        "d" | "day" | "days" => DAY as f64,
        "w" | "week" | "weeks" => (7 * DAY) as f64,
        _ => return None,
    };
    let ms = (amount * per).round();
    (ms.is_finite() && ms >= 1.0 && ms < (i64::MAX / 4) as f64).then_some(ms as Ms)
}

/// The zone named `name` (IANA, such as `Europe/Paris`), or `fallback`'s, or the machine's own.
pub fn zone(name: Option<&str>, fallback: Option<&str>) -> Result<TimeZone, String> {
    match name.or(fallback) {
        None => Ok(TimeZone::system()),
        Some(n) => TimeZone::get(n.trim()).map_err(|_| format!("Unknown time zone: {n}")),
    }
}

/// The name of `tz` as stored: the IANA name, else `UTC`.
pub fn zone_name(tz: &TimeZone) -> String {
    tz.iana_name().map(str::to_owned).unwrap_or_else(|| "UTC".to_owned())
}

/// The machine's own zone, as an IANA name (`UTC` where it has none): what a timer with no `tz` is read in.
pub fn system_zone() -> String {
    zone_name(&TimeZone::system())
}

fn has_offset(text: &str) -> bool {
    let b = text.as_bytes();
    let n = b.len();
    if n < 2 {
        return false;
    }
    if (b[n - 1] == b'z' || b[n - 1] == b'Z') && b[n - 2].is_ascii_digit() {
        return true;
    }
    // ...09:00+02:00, ...09:00-0200
    for w in [6usize, 5] {
        if n > w {
            let tail = &text[n - w..];
            let sign = tail.as_bytes()[0];
            let digits_ok = if w == 6 { tail.as_bytes()[3] == b':' && tail[1..3].bytes().all(|c| c.is_ascii_digit()) && tail[4..].bytes().all(|c| c.is_ascii_digit()) } else { tail[1..].bytes().all(|c| c.is_ascii_digit()) };
            if (sign == b'+' || sign == b'-') && digits_ok && b[n - w - 1].is_ascii_digit() {
                return true;
            }
        }
    }
    false
}

/// "in 10 minutes" (from `now`), an instant with an offset (`2026-10-27T09:00:00+02:00`, `...Z`), or a wall-clock time read in `tz` (`2026-10-27T09:00`, a date alone is midnight).
pub fn parse_time(raw: &str, tz: &TimeZone, now: Ms) -> Option<Ms> {
    let text = raw.trim();
    if text.len() > 3 && text[..3].eq_ignore_ascii_case("in ") && text.as_bytes()[2].is_ascii_whitespace() {
        let delay = parse_duration(&text[3..])?;
        return Some(now + delay);
    }
    if has_offset(text) {
        return Timestamp::from_str(text).ok().map(|t| t.as_millisecond());
    }
    let civil = DateTime::from_str(text).ok().or_else(|| Date::from_str(text).ok().map(|d| d.at(0, 0, 0, 0)))?;
    civil.to_zoned(tz.clone()).ok().map(|z| z.timestamp().as_millisecond())
}

/// A five-field cron line: minute, hour, day of month, month, day of week. Lists, ranges, steps and the names of months and weekdays; Sunday is 0 or 7.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cron {
    minutes: Vec<u8>,
    hours: Vec<u8>,
    days: Vec<u8>,
    months: Vec<u8>,
    weekdays: Vec<u8>,
    any_day: bool,
    any_weekday: bool,
}

fn field(text: &str, lo: u8, hi: u8, names: &[&str], name_base: u8) -> Result<Vec<u8>, String> {
    let value = |s: &str| -> Result<u8, String> {
        if let Some(i) = names.iter().position(|n| n.eq_ignore_ascii_case(s)) {
            return Ok(i as u8 + name_base);
        }
        s.parse::<u8>().map_err(|_| format!("not a number: {s:?}"))
    };
    let mut out = Vec::new();
    for part in text.split(',') {
        if part.is_empty() {
            return Err("an empty item".into());
        }
        let (range, step) = match part.split_once('/') {
            Some((r, s)) => (r, s.parse::<u8>().ok().filter(|s| *s > 0).ok_or_else(|| format!("a step must be a positive number: {s:?}"))?),
            None => (part, 1),
        };
        let (from, to) = if range == "*" {
            (lo, hi)
        } else if let Some((a, b)) = range.split_once('-') {
            (value(a)?, value(b)?)
        } else {
            let v = value(range)?;
            // `5/10` means from 5 to the end, stepping.
            (v, if part.contains('/') { hi } else { v })
        };
        if from < lo || to > hi || from > to {
            return Err(format!("{part:?} is outside {lo}-{hi}"));
        }
        let mut v = from;
        while v <= to {
            out.push(v);
            match v.checked_add(step) {
                Some(n) => v = n,
                None => break,
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    Ok(out)
}

impl Cron {
    /// Reads a cron line. Six fields (a seconds field) are refused: nothing runs more than once a minute.
    pub fn parse(line: &str) -> Result<Cron, String> {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() == 6 {
            return Err("cron must run at most once a minute: use five fields (minute hour day month weekday)".into());
        }
        if fields.len() != 5 {
            return Err(format!("a cron line has five fields (minute hour day-of-month month day-of-week), not {}", fields.len()));
        }
        let at = |i: usize, what: &str, r: Result<Vec<u8>, String>| r.map_err(|e| format!("cron {what} (field {}): {e}", i + 1));
        let minutes = at(0, "minute", field(fields[0], 0, 59, &[], 0))?;
        let hours = at(1, "hour", field(fields[1], 0, 23, &[], 0))?;
        let days = at(2, "day of month", field(fields[2], 1, 31, &[], 1))?;
        let months = at(3, "month", field(fields[3], 1, 12, &["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"], 1))?;
        let mut weekdays = at(4, "day of week", field(fields[4], 0, 7, &["sun", "mon", "tue", "wed", "thu", "fri", "sat"], 0))?;
        for d in weekdays.iter_mut() {
            *d %= 7;
        }
        weekdays.sort_unstable();
        weekdays.dedup();
        Ok(Cron { minutes, hours, days, months, weekdays, any_day: fields[2] == "*", any_weekday: fields[4] == "*" })
    }

    fn day_matches(&self, date: Date) -> bool {
        if !self.months.contains(&(date.month() as u8)) {
            return false;
        }
        let day = self.days.contains(&(date.day() as u8));
        let weekday = self.weekdays.contains(&(date.weekday().to_sunday_zero_offset() as u8));
        // As Vixie cron: when both the day of the month and the day of the week are restricted, either one is enough.
        match (self.any_day, self.any_weekday) {
            (true, true) => true,
            (false, true) => day,
            (true, false) => weekday,
            (false, false) => day || weekday,
        }
    }

    /// The first slot strictly after `after`, in `tz`; `None` when the line never matches a date (31 February).
    pub fn next(&self, tz: &TimeZone, after: Ms) -> Option<Ms> {
        let start = Timestamp::from_millisecond(after).ok()?.to_zoned(tz.clone());
        let mut date = start.date();
        // Eight years cover every leap day.
        for _ in 0..(366 * 8) {
            if self.day_matches(date) {
                for &h in &self.hours {
                    for &m in &self.minutes {
                        let at = date.at(h as i8, m as i8, 0, 0);
                        if let Ok(z) = at.to_zoned(tz.clone()) {
                            let ms = z.timestamp().as_millisecond();
                            if ms > after {
                                return Some(ms);
                            }
                        }
                    }
                }
            }
            date = date.tomorrow().ok()?;
        }
        None
    }
}

/// The instant at the start of the next day in `tz` after `ms`: what a day-based window is measured from.
pub fn local(ms: Ms, tz: &TimeZone) -> Option<Zoned> {
    Timestamp::from_millisecond(ms).ok().map(|t| t.to_zoned(tz.clone()))
}

/// The civil date and time of `ms` in `tz`, as `2026-10-27 09:00`.
pub fn civil_text(ms: Ms, tz: &TimeZone) -> String {
    match local(ms, tz) {
        Some(z) => {
            let d: civil::DateTime = z.datetime();
            format!("{:04}-{:02}-{:02} {:02}:{:02}", d.year(), d.month(), d.day(), d.hour(), d.minute())
        }
        None => ms.to_string(),
    }
}

/// `14:03:09`, the time of day of `ms` in the zone `tz`: the stamp of a line of the engine's log.
pub fn clock_text(ms: Ms, tz: &TimeZone) -> String {
    match local(ms, tz) {
        Some(z) => {
            let d: civil::DateTime = z.datetime();
            format!("{:02}:{:02}:{:02}", d.hour(), d.minute(), d.second())
        }
        None => ms.to_string(),
    }
}
