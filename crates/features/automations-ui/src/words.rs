//! The words of the Automations page: a trigger, a target and a mode, a time, a status and a history line, said as a person would say them. OpenCode's own strings where it has one
//! (`packages/app/src/i18n`: "Every day at 09:00", "Weekdays at …", "Paused after a failure", "Not yet", "Last run"); rundr's where it has none (the events of its own sources: "when a pipeline fails").
//! Pure: no window, no clock (`now` comes in), so a table test reads them all.

use rundr_automations::model::{Action, Mode, Ms, Scope, Target, Trigger};
use rundr_automations::time;

/// How long ago (or from now) `at` is, as OpenCode's `Intl.RelativeTimeFormat` with `numeric: "auto"` says it: "just now", "4 minutes ago", "in 2 hours", "yesterday".
pub fn relative(at: Ms, now: Ms) -> String {
    let secs = (at - now) as f64 / 1000.0;
    let minutes = secs / 60.0;
    let hours = minutes / 60.0;
    let unit = |n: i64, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
    let (n, word) = if secs.abs() < 60.0 {
        return "just now".to_owned();
    } else if minutes.abs() < 60.0 {
        (minutes.round() as i64, "minute")
    } else if hours.abs() < 24.0 {
        (hours.round() as i64, "hour")
    } else {
        let days = (hours / 24.0).round() as i64;
        match days {
            1 => return "tomorrow".to_owned(),
            -1 => return "yesterday".to_owned(),
            _ => (days, "day"),
        }
    };
    if n < 0 { format!("{} ago", unit(-n, word)) } else { format!("in {}", unit(n, word)) }
}

/// The short form a list's time column uses: "5m", "2h", "3d" (at least 1), without "ago".
pub fn short(at: Ms, now: Ms) -> String {
    let minutes = (((at - now).abs() as f64 / 60_000.0).round() as i64).max(1);
    match minutes {
        m if m < 60 => format!("{m}m"),
        m if m < 1440 => format!("{}h", ((m as f64 / 60.0).round() as i64).max(1)),
        m => format!("{}d", ((m as f64 / 1440.0).round() as i64).max(1)),
    }
}

/// `at` as the clock of `tz` reads it, `2026-10-27 09:00`.
pub fn clock(at: Ms, tz: &str) -> String {
    match time::zone(Some(tz), None) {
        Ok(zone) => time::civil_text(at, &zone),
        Err(_) => at.to_string(),
    }
}

/// The events of rundr's sources, in the words of the list ("when a pipeline fails").
pub fn kind(server: &str, event: &str, minutes: Option<u64>, by: Option<u64>, state: Option<&str>) -> String {
    match (server, event) {
        ("forge", "checks.failed") => "when a pipeline fails".to_owned(),
        ("forge", "checks.passed") => "when the checks pass".to_owned(),
        ("forge", "checks.finished") => "when the checks finish after a failure".to_owned(),
        ("forge", "comment.created") => "when someone comments".to_owned(),
        ("forge", "review.changed") => match state {
            Some("approved") => "when someone approves".to_owned(),
            Some("changes_requested") => "when changes are requested".to_owned(),
            Some("commented") => "when someone reviews with a comment".to_owned(),
            _ => "when someone reviews".to_owned(),
        },
        ("forge", "conflicts") => "when it conflicts with its target".to_owned(),
        ("forge", "request.ended") => "when the request is merged or closed".to_owned(),
        ("agent", "stopped") => "when the agent stops".to_owned(),
        ("agent", "needs_input") => "when the agent needs you".to_owned(),
        ("agent", "idle") => format!("when the agent is idle for {} minutes", minutes.unwrap_or(0)),
        ("git", "target.moved") => "when the target branch moves".to_owned(),
        ("git", "behind") => format!("when the branch is {} commits behind", by.unwrap_or(0)),
        ("git", "tree.dirty") => "when the working tree has changes".to_owned(),
        ("git", "tree.clean") => "when the working tree is clean again".to_owned(),
        (server, "*") => format!("on any {server} event"),
        (server, other) => format!("on {server} {other}"),
    }
}

/// Joins "when a pipeline fails", "when someone comments" as "when a pipeline fails or someone comments".
fn join(parts: Vec<String>) -> String {
    let mut parts = parts;
    if parts.len() == 1 {
        return parts.remove(0);
    }
    let rest: Vec<String> = parts.iter().skip(1).map(|p| p.strip_prefix("when ").unwrap_or(p).to_owned()).collect();
    format!("{} or {}", parts[0], rest.join(" or "))
}

/// A trigger in words. Timers say their schedule ("every weekday at 09:00 (Europe/Berlin)" is the cron's, the zone being shown beside it where the page has room).
pub fn trigger(t: &Trigger, tz: &str) -> String {
    match t {
        Trigger::At { at, .. } => match time::zone(Some(tz), None).ok().and_then(|z| time::parse_time(at, &z, 0)) {
            Some(ms) => format!("Once, {}", clock(ms, tz)),
            None => format!("Once, {at}"),
        },
        Trigger::Every { every, .. } => {
            let interval = every.strip_prefix("1 ").unwrap_or(every);
            format!("Every {interval}")
        }
        Trigger::Cron { cron, .. } => describe_cron(cron).unwrap_or_else(|| cron.clone()),
        Trigger::Manual => "Run from the palette".to_owned(),
        Trigger::Event { server, event, args } => {
            let number = |key: &str| args.as_ref().and_then(|a| a.get(key)).and_then(|v| v.as_u64());
            let state = args.as_ref().and_then(|a| a.get("state")).and_then(|v| v.as_str());
            join(rundr_automations::events::kinds(event).into_iter().map(|e| kind(server, e, number("minutes"), number("by"), state)).collect())
        }
    }
}

/// The same with its first letter capital: a title or a sentence of the inspector.
pub fn capital(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

// ---- cron --------------------------------------------------------------------------------------------------------------------------------------

/// The common cron shapes in words ("Weekdays at 09:00"), as OpenCode's `describeCron` does; anything else is `None` and keeps its cron text.
pub fn describe_cron(cron: &str) -> Option<String> {
    let fields: Vec<&str> = cron.split_whitespace().collect();
    if fields.len() != 5 {
        return None;
    }
    let minutes = field(fields[0], 0, 59, false)?;
    let hours = field(fields[1], 0, 23, false)?;
    let days = field(fields[2], 1, 31, false)?;
    let months = field(fields[3], 1, 12, false)?;
    let weekdays = field(fields[4], 0, 6, true)?;
    if !months.is_empty() {
        return None;
    }
    let at = |h: u32, m: u32| format!("{h:02}:{m:02}");
    if !days.is_empty() {
        return match (&days[..], &hours[..], &minutes[..], weekdays.is_empty()) {
            ([day], [h], [m], true) => Some(format!("Day {day} of every month at {}", at(*h, *m))),
            _ => None,
        };
    }
    if let ([m], [h]) = (&minutes[..], &hours[..]) {
        let time = at(*h, *m);
        return Some(match &weekdays[..] {
            [] => format!("Every day at {time}"),
            [1, 2, 3, 4, 5] => format!("Weekdays at {time}"),
            [0, 6] => format!("Weekends at {time}"),
            days => {
                let names: Vec<&str> = days.iter().map(|d| ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"][*d as usize]).collect();
                format!("Every {} at {time}", list(&names))
            }
        });
    }
    if !weekdays.is_empty() {
        return None;
    }
    if !hours.is_empty() {
        let [minute] = minutes[..] else { return None };
        let step = hours.get(1)?.checked_sub(hours[0]).filter(|s| *s > 0)?;
        let even = hours.len() as u32 * step == 24 && hours.iter().enumerate().all(|(i, &h)| h == hours[0] + i as u32 * step);
        return even.then(|| format!("Every {step} hours at :{minute:02}"));
    }
    if let [minute] = minutes[..] {
        return Some(format!("Every hour at :{minute:02}"));
    }
    even_step(&minutes, 60).map(|step| format!("Every {step} minutes"))
}

fn list(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

fn even_step(values: &[u32], cycle: u32) -> Option<u32> {
    let step = values.get(1)?.checked_sub(*values.first()?).filter(|s| *s > 0)?;
    let even = values[0] == 0 && cycle.is_multiple_of(step) && values.len() == (cycle / step) as usize && values.iter().enumerate().all(|(i, &v)| v == i as u32 * step);
    even.then_some(step)
}

fn field(raw: &str, min: u32, max: u32, dow: bool) -> Option<Vec<u32>> {
    if raw == "*" {
        return Some(Vec::new());
    }
    let mut vals = Vec::new();
    for part in raw.split(',') {
        let (range, step) = match part.split_once('/') {
            Some((r, s)) => {
                let st: u32 = s.parse().ok()?;
                if st == 0 {
                    return None;
                }
                (r, st)
            }
            None => (part, 1),
        };
        let (start, end) = if range == "*" {
            (min, max)
        } else if let Some((a, b)) = range.split_once('-') {
            (atom(a, dow)?, atom(b, dow)?)
        } else {
            let v = atom(range, dow)?;
            if step == 1 { (v, v) } else { (v, max) }
        };
        if start < min || end > max || start > end {
            return None;
        }
        let mut cur = start;
        while cur <= end {
            vals.push(cur);
            cur = cur.saturating_add(step);
        }
    }
    vals.sort_unstable();
    vals.dedup();
    if vals.len() == (max - min + 1) as usize {
        return Some(Vec::new());
    }
    Some(vals)
}

fn atom(s: &str, dow: bool) -> Option<u32> {
    if dow {
        match s.to_ascii_uppercase().as_str() {
            "SUN" => return Some(0),
            "MON" => return Some(1),
            "TUE" => return Some(2),
            "WED" => return Some(3),
            "THU" => return Some(4),
            "FRI" => return Some(5),
            "SAT" => return Some(6),
            _ => {}
        }
    }
    let n: u32 = s.parse().ok()?;
    if dow && n == 7 { Some(0) } else { Some(n) }
}

// ---- where it goes, and how ------------------------------------------------------------------------------------------------------------------

/// Where an automation's message goes: "existing agent", "agent terminal local/3", "fresh claude agent", "notification only". A shell command goes nowhere.
pub fn target(action: &Action, to: Option<&Target>) -> String {
    if matches!(action, Action::Shell { .. }) {
        return "runs a command, no agent".to_owned();
    }
    match to {
        None => "existing agent".to_owned(),
        Some(Target::Session { session }) => format!("agent terminal {session}"),
        Some(Target::Subagent { subagent }) => format!("fresh {subagent} agent"),
        Some(Target::Notify { .. }) => "notification only".to_owned(),
    }
}

/// The two ways a message is delivered, by their names on the page: "Send" (herdr delivers it when the agent is idle) and "Hold for me" (rundr keeps it until the person sends it). A notification and a command have no mode.
pub fn mode(action: &Action, to: Option<&Target>, mode: Mode) -> Option<&'static str> {
    if matches!(action, Action::Shell { .. }) || matches!(to, Some(Target::Notify { .. })) {
        return None;
    }
    Some(match mode {
        Mode::Hold => HOLD,
        Mode::Send => SEND,
    })
}

/// The name of the mode that holds a message for the person.
pub const HOLD: &str = "Hold for me";
/// The name of the mode that has herdr deliver it.
pub const SEND: &str = "Send";

/// What a mode means, in one sentence (the editor, the inspector and the Settings row say it the same way).
pub fn how(mode: Mode) -> &'static str {
    match mode {
        Mode::Send => "herdr delivers the message when the agent is idle, and the agent acts on it without you.",
        Mode::Hold => "rundr keeps the message until you send, edit or discard it. Nothing reaches the agent before.",
    }
}

/// "existing agent · Hold for me".
pub fn delivery(action: &Action, to: Option<&Target>, m: Mode) -> String {
    match mode(action, to, m) {
        Some(m) => format!("{} \u{b7} {m}", target(action, to)),
        None => target(action, to),
    }
}

/// What an automation does, in one sentence, as the list says it: "When a pipeline fails, sends to the agent in each workspace" / "Weekdays at 09:00, holds a message for you in each workspace".
/// `trigger` is [`trigger`]'s words; `place` is where it works ("in each workspace", "in alpha").
pub fn summary(trigger: &str, action: &Action, to: Option<&Target>, m: Mode, place: &str) -> String {
    let lead = capital(trigger);
    // "sends to the agent" / "holds a message for you", with `may` the same before a script's possible send ("may send to the agent").
    let deliver = |may: bool| -> String {
        let (sends, holds) = if may { ("send to", "hold a message for you") } else { ("sends to", "holds a message for you") };
        match (to, m) {
            (Some(Target::Notify { .. }), _) => if may { "show a notification" } else { "shows a notification" }.to_owned(),
            (Some(Target::Subagent { subagent }), Mode::Send) => format!("{} a fresh {subagent} agent and {sends} it", if may { "start" } else { "starts" }),
            (Some(Target::Subagent { subagent }), Mode::Hold) => format!("{} a fresh {subagent} agent and {holds}", if may { "start" } else { "starts" }),
            (Some(Target::Session { session }), Mode::Send) => format!("{sends} the agent in {session}"),
            (_, Mode::Send) => format!("{sends} the agent"),
            (_, Mode::Hold) => holds.to_owned(),
        }
    };
    let what = match action {
        Action::Prompt { .. } => deliver(false),
        Action::Code { .. } => format!("runs a script that may {}", deliver(true)),
        Action::Shell { .. } => "runs a command".to_owned(),
    };
    format!("{lead}, {what} {place}")
}

/// "all workspaces · off in 2", or the workspace's name.
pub fn scope(scope: Scope, name: &str, off_in: usize) -> String {
    match (scope, off_in) {
        (Scope::All, 0) => "all workspaces".to_owned(),
        (Scope::All, n) => format!("all workspaces \u{b7} off in {n}"),
        (Scope::Workspace, _) => name.to_owned(),
    }
}

/// What an action does and where it goes, for its section's first line: "Goes to the agent terminal that already runs in the workspace", "Runs a shell command".
pub fn does(action: &Action, to: Option<&Target>) -> String {
    match action {
        Action::Prompt { .. } => match to {
            Some(Target::Notify { .. }) => "Shows a notification with this text. No agent is woken.".to_owned(),
            Some(Target::Subagent { subagent }) => format!("Goes to a new {subagent} agent, started in a new tab of the workspace each time"),
            Some(Target::Session { session }) => format!("Goes to the agent terminal {session}"),
            None => "Goes to the agent terminal that already runs in the workspace".to_owned(),
        },
        Action::Code { .. } => "Runs a script; what it returns goes to the agent".to_owned(),
        Action::Shell { .. } => "Runs a shell command in the workspace folder".to_owned(),
    }
}

/// A script's error with its place said in words: the interpreter's `at <program>:3:80` becomes `line 3, column 80`.
pub fn script_error(why: &str) -> String {
    let Some(at) = why.find("at <program>:") else { return why.to_owned() };
    let rest = &why[at + "at <program>:".len()..];
    let digits = |s: &str| s.chars().take_while(char::is_ascii_digit).collect::<String>();
    let line = digits(rest);
    let column = rest.get(line.len() + 1..).map(digits).unwrap_or_default();
    if line.is_empty() || column.is_empty() {
        return why.to_owned();
    }
    let end = at + "at <program>:".len() + line.len() + 1 + column.len();
    format!("{}line {line}, column {column}{}", &why[..at], &why[end..]).trim_end().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rundr_automations::model::Trigger;
    
    

    #[test]
    fn a_timer_says_its_schedule_and_a_cron_its_common_shape() {
        let cron = |c: &str| trigger(&Trigger::Cron { cron: c.into(), tz: None }, "UTC");
        assert_eq!(cron("0 9 * * 1-5"), "Weekdays at 09:00");
        assert_eq!(cron("30 9 * * *"), "Every day at 09:30");
        assert_eq!(cron("0 9 * * 0,6"), "Weekends at 09:00");
        assert_eq!(cron("0 9 * * 1,3,5"), "Every Monday, Wednesday and Friday at 09:00");
        assert_eq!(cron("0 9 15 * *"), "Day 15 of every month at 09:00");
        assert_eq!(cron("30 */6 * * *"), "Every 6 hours at :30");
        assert_eq!(cron("*/15 * * * *"), "Every 15 minutes");
        assert_eq!(cron("5 * * * *"), "Every hour at :05");
        assert_eq!(cron("0 9 1 6 *"), "0 9 1 6 *", "a shape it does not know keeps its cron text");
        assert_eq!(trigger(&Trigger::Every { every: "1 hour".into(), tz: None }, "UTC"), "Every hour");
        assert_eq!(trigger(&Trigger::Every { every: "5 minutes".into(), tz: None }, "UTC"), "Every 5 minutes");
        assert_eq!(trigger(&Trigger::At { at: "2026-10-27T09:00".into(), tz: None }, "UTC"), "Once, 2026-10-27 09:00");
    }

    #[test]
    fn where_it_goes_and_what_happens_there_are_said_together_and_a_notice_has_no_mode() {
        let prompt = |to: Option<Target>| Action::Prompt { prompt: "x".into(), to };
        assert_eq!(delivery(&prompt(None), None, Mode::Hold), "existing agent \u{b7} Hold for me");
        let fresh = Target::Subagent { subagent: "claude".into() };
        assert_eq!(delivery(&prompt(Some(fresh.clone())), Some(&fresh), Mode::Send), "fresh claude agent \u{b7} Send");
        let notify = Target::Notify { notify: true };
        assert_eq!(delivery(&prompt(Some(notify.clone())), Some(&notify), Mode::Send), "notification only");
        let session = Target::Session { session: "local/3".into() };
        assert_eq!(target(&prompt(None), Some(&session)), "agent terminal local/3");
        assert_eq!(delivery(&Action::Shell { command: "make".into() }, None, Mode::Hold), "runs a command, no agent");
        assert_eq!((scope(Scope::All, "", 0), scope(Scope::All, "", 2), scope(Scope::Workspace, "alpha", 0)), ("all workspaces".to_owned(), "all workspaces \u{b7} off in 2".to_owned(), "alpha".to_owned()));
        assert!(does(&Action::Code { code: "x".into(), args: None, to: None }, None).starts_with("Runs a script"));
    }
}
