//! "Tell the agent": a space's setting that, when something happens to its request (the watcher's events), types one short line into the
//! space's focused agent terminal, through the same terminal input the keyboard uses (`Rundr::type_into`).
//!
//! **Text typed into an agent is an instruction to it.** The setting is off, and "and press Enter" is off, until the person turns them on, per
//! space. What is typed is plain text, never a key chord (no escape, no control character), and no newline: the line is only submitted by an Enter
//! when "and press Enter" is on. Every word in it comes from the forge's fields (a job's name, a person's login, the request's number) after
//! [`clean`] has stripped escape sequences and control characters and cut it short: those are the forge's, and untrusted.
//!
//! The rules are [`Teller`]'s, with the clock passed in: at most one message a minute for a space ([`MIN_GAP`]); not while the person typed in that
//! terminal in the last ten seconds ([`QUIET_FOR`]); events that come while a message waits join it; a message that could not be typed for two
//! minutes ([`HELD_FOR`]: the terminal is not in front, or the person keeps typing) is dropped, not typed late.

use rundr_explain::forge::events::{Event, Job};
use rundr_explain::forge::ReviewState;
use rundr_explain::model::Forge;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// No more than one message for a space in this time.
pub const MIN_GAP: Duration = Duration::from_secs(60);
/// A terminal the person typed in less than this ago is left alone.
pub const QUIET_FOR: Duration = Duration::from_secs(10);
/// A message that waits longer than this for its moment is dropped.
pub const HELD_FOR: Duration = Duration::from_secs(120);
/// The longest a message is, in characters.
pub const MESSAGE_MAX: usize = 300;
/// The longest a job's name, a stage's name and a login are, in characters.
pub const NAME_MAX: usize = 40;
/// How many lines (events) one message holds.
const LINES_MAX: usize = 4;

/// A space's choice, kept in `ui.json` (the app's own: never synced). Both are off until turned on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Setting {
    /// Type a line into the space's agent when its request has news.
    pub on: bool,
    /// And press Enter after it (a newline that submits it): the agent then acts on it without the person.
    pub enter: bool,
}

/// What "Tell the agent" does, as the one line under its item in the Overview's "⋯" menu (a line of a menu does not wrap).
pub const DETAIL: &str = "Types a line about the request into this space's agent";

/// What "Press Enter after it" does, as the one line under its item.
pub const ENTER_DETAIL: &str = "Presses Enter after the line: the agent acts without you";

/// The risk of the two, said once over them in the menu: text typed into an agent is an instruction to it.
pub const RISK: &str = "Text typed into an agent is an instruction to it.";

fn is_format(c: char) -> bool {
    matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{206F}' | '\u{FEFF}' | '\u{061C}' | '\u{180E}')
}

/// Skips what follows an ESC: a control sequence (`[` … a final byte), a string (`]`, `P`, `X`, `^`, `_` … BEL or ST), or an intermediate run and
/// one final character.
fn skip_escape(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
    match chars.peek().copied() {
        Some('[') => {
            chars.next();
            skip_csi(chars);
        }
        Some(']' | 'P' | 'X' | '^' | '_') => {
            chars.next();
            skip_string(chars);
        }
        Some(_) => {
            while chars.peek().is_some_and(|c| ('\u{20}'..='\u{2f}').contains(c)) {
                chars.next();
            }
            chars.next();
        }
        None => {}
    }
}

/// After a CSI: parameters and intermediates, then one final byte (`@` to `~`).
fn skip_csi(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
    for c in chars.by_ref() {
        if ('\u{40}'..='\u{7e}').contains(&c) {
            return;
        }
    }
}

/// After a string introducer: to BEL, to ST (ESC `\`, or the C1 ST), or to the end.
fn skip_string(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
    while let Some(c) = chars.next() {
        match c {
            '\u{7}' | '\u{9c}' => return,
            '\u{1b}' => {
                if chars.peek() == Some(&'\\') {
                    chars.next();
                }
                return;
            }
            _ => {}
        }
    }
}

/// `raw` as one line of plain text: escape sequences gone (ANSI CSI, OSC and the rest, the C1 forms too), every control character gone, every
/// kind of line break and tab one space, invisible formatting characters (zero-width, bidirectional overrides) gone, runs of spaces one, and at
/// most `max` characters (the last an ellipsis where it was cut).
pub fn clean(raw: &str, max: usize) -> String {
    let mut out = String::with_capacity(raw.len().min(max * 4));
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => skip_escape(&mut chars),
            '\u{9b}' => skip_csi(&mut chars),
            '\u{90}' | '\u{98}' | '\u{9d}' | '\u{9e}' | '\u{9f}' => skip_string(&mut chars),
            c if c.is_whitespace() => out.push(' '),
            c if c.is_control() || is_format(c) => {}
            c => out.push(c),
        }
        // Enough for any cut: no need to read a megabyte of a hostile name.
        if out.chars().count() > max * 2 + 8 {
            break;
        }
    }
    let one: String = out.split(' ').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    if one.chars().count() <= max {
        return one;
    }
    let mut cut: String = one.chars().take(max.saturating_sub(1)).collect();
    cut.truncate(cut.trim_end().len());
    cut.push('\u{2026}');
    cut
}

/// `"unit" (stage test)`, for each of the first two, then `and N more` (the line says `check failed:` before them).
fn jobs_text(jobs: &[Job], forge: Forge) -> String {
    let group = match forge {
        Forge::Gitlab => "stage",
        Forge::Github => "workflow",
    };
    let one = |j: &Job| match j.stage.as_deref().map(|s| clean(s, NAME_MAX)).filter(|s| !s.is_empty()) {
        Some(stage) => format!("\"{}\" ({group} {stage})", clean(&j.name, NAME_MAX)),
        None => format!("\"{}\"", clean(&j.name, NAME_MAX)),
    };
    let mut text = jobs.iter().take(2).map(one).collect::<Vec<_>>().join(", ");
    if jobs.len() > 2 {
        text.push_str(&format!(" and {} more", jobs.len() - 2));
    }
    text
}

/// One event as a short clause: `check failed: "test" (stage test)`, `checks passed`, `alice approved`. Plain text, built from the event's
/// fields after [`clean`].
pub fn line_of(event: &Event, forge: Forge) -> String {
    match event {
        Event::ChecksFailed { jobs } if jobs.is_empty() => "check failed".to_owned(),
        Event::ChecksFailed { jobs } => format!("check failed: {}", jobs_text(jobs, forge)),
        Event::ChecksPassed { .. } => "checks passed".to_owned(),
        Event::ChecksFinished { failing, .. } => format!("every check has finished, {} still failing", failing.len()),
        Event::Comment { logins, .. } => match logins.first().map(|l| clean(l, NAME_MAX)) {
            Some(first) if logins.len() > 1 => format!("comment from {first} and {} more", logins.len() - 1),
            Some(first) => format!("comment from {first}"),
            None => "new comment".to_owned(),
        },
        Event::Review { login, state } => {
            let who = clean(login, NAME_MAX);
            match state {
                ReviewState::Approved => format!("{who} approved"),
                ReviewState::ChangesRequested => format!("{who} asked for changes"),
                _ => format!("review from {who}"),
            }
        }
        Event::Conflicts => "the branch now has conflicts".to_owned(),
        Event::Ended { merged: true } => "merged".to_owned(),
        Event::Ended { merged: false } => "closed without merging".to_owned(),
    }
}

/// The line typed: `[rundr] !565: check failed: "test" (stage test). See Overview.`
pub fn message(reference: &str, lines: &[String]) -> String {
    let body = lines.iter().take(LINES_MAX).cloned().collect::<Vec<_>>().join("; ");
    clean(&format!("[rundr] {reference}: {body}. See Overview."), MESSAGE_MAX)
}

#[derive(Debug)]
struct Held {
    reference: String,
    lines: Vec<String>,
    since: Instant,
}

/// What is waiting to be typed, what was typed and when, and when the person last typed in each terminal. No I/O.
#[derive(Debug, Default)]
pub struct Teller {
    held: HashMap<String, Held>,
    /// The last message of each space: when, and what.
    sent: HashMap<String, (Instant, Vec<u8>)>,
    typed: HashMap<String, Instant>,
}

impl Teller {
    /// The person typed in terminal `key` (a keystroke, a paste; never what rundr typed).
    pub fn typed(&mut self, key: &str, now: Instant) {
        self.typed.insert(key.to_owned(), now);
    }

    /// Events for `space` wait for their moment; those that are already waiting for the same request join them (the newest `LINES_MAX`), those
    /// for another request replace them.
    pub fn hold(&mut self, space: &str, request: &str, lines: Vec<String>, now: Instant) {
        if lines.is_empty() {
            return;
        }
        let held = self.held.entry(space.to_owned()).or_insert_with(|| Held { reference: request.to_owned(), lines: Vec::new(), since: now });
        if held.reference != request {
            *held = Held { reference: request.to_owned(), lines: Vec::new(), since: now };
        }
        held.lines.extend(lines);
        let extra = held.lines.len().saturating_sub(LINES_MAX);
        held.lines.drain(..extra);
    }

    /// Forgets what waits for `space` (the setting went off, the space is gone).
    pub fn drop_space(&mut self, space: &str) {
        self.held.remove(space);
    }

    /// The message to type into `terminal` for `space` now, if it is due: something waits and is not too old, a terminal is there to type
    /// into, the space was told less than a minute ago neither, and the person did not type in that terminal in the last ten seconds. Not
    /// final: [`Teller::sent`] says it went. Too old is dropped here.
    pub fn due(&mut self, space: &str, terminal: Option<&str>, now: Instant) -> Option<String> {
        if self.held.get(space).is_some_and(|h| now.saturating_duration_since(h.since) > HELD_FOR) {
            self.held.remove(space);
        }
        let held = self.held.get(space)?;
        self.may_type(space, terminal?, now).ok()?;
        Some(message(&held.reference, &held.lines))
    }

    /// Whether a line may be typed into `terminal` for `space` now, by the two rules every line obeys: the space was not told in the last minute
    /// ([`MIN_GAP`]), and the person did not type in that terminal in the last ten seconds ([`QUIET_FOR`]).
    pub fn may_type(&self, space: &str, terminal: &str, now: Instant) -> Result<(), Refusal> {
        if self.sent.get(space).is_some_and(|(at, _)| now.saturating_duration_since(*at) < MIN_GAP) {
            return Err(Refusal::Told);
        }
        self.quiet(terminal, now)
    }

    /// The second of the two rules alone: the person did not type in `terminal` in the last ten seconds ([`QUIET_FOR`]). What a person's own
    /// press (a question asked about a selection) obeys; it is not held to the one line a minute.
    pub fn quiet(&self, terminal: &str, now: Instant) -> Result<(), Refusal> {
        if self.typed.get(terminal).is_some_and(|at| now.saturating_duration_since(*at) < QUIET_FOR) {
            return Err(Refusal::Typing);
        }
        Ok(())
    }

    /// `bytes` were typed for `space`.
    pub fn sent(&mut self, space: &str, bytes: Vec<u8>, now: Instant) {
        self.held.remove(space);
        self.sent.insert(space.to_owned(), (now, bytes));
    }

    /// What was last typed for `space` (the line, and the Enter after it where that was on), and when.
    #[cfg(test)]
    pub fn last(&self, space: &str) -> Option<&(Instant, Vec<u8>)> {
        self.sent.get(space)
    }

    #[cfg(test)]
    pub fn waiting(&self, space: &str) -> bool {
        self.held.contains_key(space)
    }
}

impl Teller {
    /// The spaces something waits for.
    pub fn held_spaces(&self) -> Vec<String> {
        self.held.keys().cloned().collect()
    }
}

use crate::state::Rundr;
use rundr_explain::forge::RequestInfo;

impl Rundr {
    /// A space's "Tell the agent" choice (both off where it never chose).
    pub fn tell_setting(&self, space: &str) -> Setting {
        self.ui.tell.get(space).copied().unwrap_or_default()
    }

    /// Turns "Tell the agent" and "and press Enter" for a space on or off (`None` leaves one as it is), and keeps the choice. Off drops what waited.
    pub fn set_tell(&mut self, space: &str, on: Option<bool>, enter: Option<bool>) {
        let mut setting = self.tell_setting(space);
        setting.on = on.unwrap_or(setting.on);
        setting.enter = enter.unwrap_or(setting.enter);
        if !setting.on {
            self.tell.drop_space(space);
        }
        if setting == Setting::default() {
            self.ui.tell.remove(space);
        } else {
            self.ui.tell.insert(space.to_owned(), setting);
        }
        self.save_ui();
    }

    /// The events of one poll of `space`'s request, for its agent: held as one message (the clauses of every event of the poll), and typed when
    /// the rules allow ([`Teller::due`]). Nothing where the space did not ask for it.
    pub fn tell_events(&mut self, space: &str, told: &[(RequestInfo, Event)], now: Instant) {
        let Some((info, _)) = told.first() else { return };
        if !self.tell_setting(space).on {
            return;
        }
        let lines = told.iter().map(|(i, e)| line_of(e, i.forge)).collect();
        let reference = rundr_explain::forge::reference(info);
        self.tell.hold(space, &reference, lines, now);
        self.deliver_tell(space, now);
    }

    /// Types what waits for each space whose moment has come (the person stopped typing, the minute is over, the terminal came into view).
    pub fn poll_tell(&mut self, now: Instant) {
        for space in self.tell.held_spaces() {
            self.deliver_tell(&space, now);
        }
    }

    fn deliver_tell(&mut self, space: &str, now: Instant) {
        let setting = self.tell_setting(space);
        if !setting.on {
            self.tell.drop_space(space);
            return;
        }
        let key = self.tell_target(space);
        let Some(text) = self.tell.due(space, key.as_deref(), now) else { return };
        let Some(key) = key else { return };
        let mut bytes = text.into_bytes();
        if setting.enter {
            // A carriage return, which is what the Enter key sends: the only control byte the watcher ever types.
            bytes.push(b'\r');
        }
        if self.type_into(&key, &bytes) {
            self.tell.sent(space, bytes, now);
        }
    }

    /// The terminal a space's line is typed into: the focused pane of the space's selected tab when it runs an agent, else the only agent that tab
    /// has; and only one the app has attached (the terminals of the space in front), so a space that is not in front waits until it is.
    pub fn tell_target(&self, space: &str) -> Option<String> {
        let tab = self.model.space(space)?.active_tab()?;
        let agent = |n: &&rundr_core::layout::Node| n.terminal().is_some_and(|a| self.model.status(a).is_some());
        let panes = tab.root.panes();
        let pane = tab.focused_pane().and_then(|id| panes.iter().copied().find(|n| n.id == id)).filter(|n| agent(n)).or_else(|| {
            let mut agents = panes.iter().copied().filter(|n| agent(n));
            let first = agents.next()?;
            agents.next().is_none().then_some(first)
        })?;
        let key = self.pane_key(&pane.id);
        self.terms.contains_key(&key).then_some(key)
    }

    /// Types `bytes` into the terminal `key`, as the keyboard does but without counting as the person typing. Where there is no core to type
    /// through, a scene or a test records it as typed.
    pub fn type_into(&self, key: &str, bytes: &[u8]) -> bool {
        if let (Some(core), Some(ch)) = (self.core.as_ref(), self.terms.get(key).and_then(|t| t.channel)) {
            core.input(ch, bytes);
            return true;
        }
        crate::scenes::seams_allowed()
    }
}

/// Why a line was not typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The space was told less than a minute ago.
    Told,
    /// The person typed in the terminal less than ten seconds ago.
    Typing,
}

impl Refusal {
    /// The reason, for a toast.
    pub fn words(self) -> &'static str {
        match self {
            Refusal::Told => "The agent was told less than a minute ago.",
            Refusal::Typing => "You typed in the agent\u{2019}s terminal a moment ago.",
        }
    }
}
