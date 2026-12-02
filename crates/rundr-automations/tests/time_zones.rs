//! Times, intervals and cron in a zone (ported from OpenCode's `at` and `cron` tests: wall-clock times in a zone, offsets, and a cron that stays at its local hour across a daylight-saving change).

use rundr_automations::model::iso;
use rundr_automations::time::{Cron, parse_duration, parse_time, zone};

fn ms(text: &str) -> i64 {
    text.parse::<jiff::Timestamp>().expect("a timestamp").as_millisecond()
}

#[test]
fn a_cron_stays_at_its_local_hour_across_a_daylight_saving_change() {
    let ny = zone(Some("America/New_York"), None).unwrap();
    let nine = Cron::parse("0 9 * * *").unwrap();
    // 2026-03-08 is the day the clocks go forward in New York: 09:00 is 14:00 UTC the day before and 13:00 UTC from then on.
    let before = nine.next(&ny, ms("2026-03-07T12:00:00Z")).unwrap();
    assert_eq!(iso(before), "2026-03-07T14:00:00Z");
    let after = nine.next(&ny, before).unwrap();
    assert_eq!(iso(after), "2026-03-08T13:00:00Z", "09:00 local, an hour earlier in UTC");
    // And back in the autumn (2026-11-01).
    let fall = nine.next(&ny, ms("2026-10-31T14:00:00Z")).unwrap();
    assert_eq!(iso(fall), "2026-11-01T14:00:00Z");
}

#[test]
fn weekdays_only_and_steps_and_lists() {
    let utc = zone(Some("UTC"), None).unwrap();
    let weekdays = Cron::parse("30 9 * * 1-5").unwrap();
    // 2026-10-30 is a Friday: the next run is Monday the 2nd.
    assert_eq!(iso(weekdays.next(&utc, ms("2026-10-30T10:00:00Z")).unwrap()), "2026-11-02T09:30:00Z");
    let steps = Cron::parse("*/15 8,17 * * *").unwrap();
    assert_eq!(iso(steps.next(&utc, ms("2026-10-30T08:14:59Z")).unwrap()), "2026-10-30T08:15:00Z");
    assert_eq!(iso(steps.next(&utc, ms("2026-10-30T08:45:00Z")).unwrap()), "2026-10-30T17:00:00Z");
    assert!(Cron::parse("61 * * * *").is_err() && Cron::parse("* * *").is_err(), "a field out of range, too few fields");
}

#[test]
fn a_wall_clock_time_is_read_in_its_zone_and_an_offset_in_the_text_wins() {
    let ny = zone(Some("America/New_York"), None).unwrap();
    let now = ms("2026-10-01T00:00:00Z");
    assert_eq!(iso(parse_time("2026-10-27T09:00", &ny, now).unwrap()), "2026-10-27T13:00:00Z", "EDT is UTC-4");
    assert_eq!(iso(parse_time("2026-10-27T09:00:00+02:00", &ny, now).unwrap()), "2026-10-27T07:00:00Z", "the offset in the text wins over the zone");
    assert_eq!(iso(parse_time("2026-10-27T09:00:00Z", &ny, now).unwrap()), "2026-10-27T09:00:00Z");
    assert_eq!(iso(parse_time("in 20 minutes", &ny, now).unwrap()), "2026-10-01T00:20:00Z", "relative to now");
    assert!(parse_time("whenever", &ny, now).is_none());
    assert!(zone(Some("Mars/Olympus"), None).is_err(), "an unknown zone is named in the error");
}

#[test]
fn durations_are_read_in_words_and_refused_when_nonsense() {
    assert_eq!(parse_duration("1 minute"), Some(60_000));
    assert_eq!(parse_duration("90 seconds"), Some(90_000));
    assert_eq!(parse_duration("1.5 hours"), Some(5_400_000));
    assert_eq!(parse_duration("2 days"), Some(172_800_000));
    assert_eq!(parse_duration("soon"), None);
    assert_eq!(parse_duration("0 minutes"), None);
}
