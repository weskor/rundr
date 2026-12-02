//! What rundr sees in a terminal, and what it would do about typing there: the answer to "why isn't it typing?".
//!
//! The pattern table ([`crate::screen::PATTERNS`]) and the shapes of the agents' input lines ([`crate::screen::SHAPES`]) are reconstructions, never checked against a real Claude Code, Codex,
//! OpenCode or omp. This module makes them checkable: [`diagnose`] runs the same judgement the delivery machine runs ([`crate::gate::judge`]) over what the host observed ([`Observed`]) and
//! says every piece of it in words ([`Diagnosis::render`]); [`capture`] writes what was observed as a text file a person can attach to a bug (or copy into
//! `crates/rundr-automations/src/fixtures/real/` to make a test of it, see `docs/automations.md`), and [`parse`] reads it back, so a capture from a real agent is a fixture.
//!
//! No I/O.

use crate::gate::{self, Cause, Origin, Pass, Why};
use crate::integration;
use crate::model::Ms;
use crate::report::{self, Report};
use crate::screen::{self, Input, Screen, Verdict};

/// What kind of terminal it is, as far as the host can tell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// It reported itself as an agent.
    Agent,
    /// It runs a known agent program but has never reported a status (so the host does not list it as an agent).
    Silent,
    /// Neither.
    Other,
}

/// Whether the screen held still between two looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Steady {
    /// Two looks, a moment apart, agree.
    Yes,
    /// They differ.
    No,
    /// One look only (a capture, or a read that was not repeated).
    NotChecked,
}

/// Everything the host saw of one terminal.
#[derive(Clone, Debug, PartialEq)]
pub struct Observed {
    pub address: String,
    /// The workspace's name, where the host knows it.
    pub workspace: String,
    pub kind: Kind,
    /// The program's key (`claude`) and name ("Claude Code"); empty when unknown.
    pub program_key: String,
    pub program: String,
    /// The core's record of the status: the word, the kind of a block, how long ago the word last changed, and whether any report was ever received.
    pub word: Option<String>,
    pub report_kind: Option<String>,
    pub age: Option<Ms>,
    pub reported: bool,
    /// The visible screen, or why it could not be read.
    pub screen: Result<Screen, String>,
    pub steady: Steady,
    /// What a capture says its screen should be read as (a person adds it to a file that becomes a test); empty for a live observation.
    pub expect: String,
}

/// The judgement of one origin and mode.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    pub who: &'static str,
    pub types: bool,
    pub words: String,
}

/// What rundr makes of an [`Observed`] terminal.
#[derive(Clone, Debug, PartialEq)]
pub struct Diagnosis {
    pub observed: Observed,
    /// Why the report alone does not put the agent at its input line (a terminal that is not an agent: why it is not).
    pub report: Option<Why>,
    /// The screen verdict as one line, and the rows that made a pattern match.
    pub screen: String,
    pub matched: Vec<String>,
    /// The known input line's agent ("Claude Code and omp"), and whether it holds text.
    pub input: Option<(&'static str, bool)>,
    pub decisions: Vec<Decision>,
    /// What to do about a terminal that never reports.
    pub hint: Option<String>,
}

/// The name the words use for the program.
fn who_of(o: &Observed) -> String {
    if o.program.is_empty() { "the terminal".to_owned() } else { o.program.clone() }
}

fn report_of(o: &Observed, now: Ms) -> Report {
    Report { name: who_of(o), word: o.word.clone(), kind: o.report_kind.clone(), since: o.word.as_ref().map(|_| now - o.age.unwrap_or(0)), output: None }
}

/// Why the terminal is not an agent at its input line by its report: not an agent, or the report's own reason (with what to do about it where it never reported).
fn report_why(o: &Observed, now: Ms) -> Option<Why> {
    match o.kind {
        Kind::Other => Some(Why::new(Cause::NotAgent, format!("{} is not a known agent", who_of(o)))),
        Kind::Silent | Kind::Agent => {
            let why = report::unready(&report_of(o, now))?;
            let silent = why.cause == Cause::Unknown && o.word.is_none();
            Some(if silent { why.hinted(Some(integration::hint(&o.program_key, &o.program))) } else { why })
        }
    }
}

/// [`diagnose`] at the time `now`: the report's age is relative to it.
pub fn diagnose(observed: Observed, now: Ms) -> Diagnosis {
    let report = report_why(&observed, now);
    let who = who_of(&observed);
    let hint = report.as_ref().and_then(|w| w.hint.clone());
    let (screen_words, matched, input, screen_ref) = match &observed.screen {
        Err(why) => (format!("could not be read: {why}"), Vec::new(), None, None),
        Ok(s) => {
            let e = screen::explain(s);
            let input = e.input.as_ref().map(|i| (i.shape, i.is_empty()));
            let words = match &e.verdict {
                Verdict::Refuse(r) if !e.matched.is_empty() => format!("refused by the pattern \"{}\" ({})", r.pattern, r.words(&who)),
                Verdict::Refuse(r) => format!("refused by the rule \"{}\" ({})", r.pattern, r.words(&who)),
                Verdict::Input(i) => format!("normal input line: {}'s", i.shape),
            };
            let words = if matches!(e.verdict, Verdict::Refuse(r) if r.pattern == "no-input-line") { "no known input line".to_owned() } else { words };
            (words, e.matched, input, Some(s))
        }
    };
    let changing = observed.steady == Steady::No;
    let decide = |origin: Origin, who_label: &'static str| -> Decision {
        let Some(screen) = screen_ref else {
            let why = observed.screen.as_ref().err().cloned().unwrap_or_default();
            return Decision { who: who_label, types: false, words: format!("would wait: could not read the screen ({why})") };
        };
        let verdict = if changing { Err(Why::new(Cause::Changing, format!("{who}'s screen is still changing"))) } else { gate::judge(origin, report.clone(), screen, &who) };
        match (origin, verdict) {
            (_, Ok(Pass::AtRest)) => Decision { who: who_label, types: true, words: "would type".to_owned() },
            (_, Ok(Pass::Working)) => Decision { who: who_label, types: true, words: "would type (an agent that is working is typed to when a person asks)".to_owned() },
            (Origin::Automation, Err(why)) => Decision { who: who_label, types: false, words: format!("would wait: {}", why.words) },
            (Origin::Explicit, Err(why)) => {
                let options = gate::options(Origin::Explicit, why.cause);
                let offered = [options.copy.then_some("Copy instead"), options.anyway.then_some("Type anyway")].into_iter().flatten().collect::<Vec<_>>().join(", ");
                Decision { who: who_label, types: false, words: format!("would type nothing and ask: \"{}\" ({offered}, Cancel)", why.cause.headline(&gate::headline_subject(&who, &observed.workspace))) }
            }
        }
    };
    let wait = decide(Origin::Automation, "Automation in wait mode");
    let mut enter = wait.clone();
    enter.who = "Automation in enter mode";
    if enter.types {
        enter.words = "would type, then press Enter once the text is seen on the input line".to_owned();
    }
    let decisions = vec![wait, enter, decide(Origin::Explicit, "Your own send (ask the agent, send notes)")];
    Diagnosis { observed, report, screen: screen_words, matched, input, decisions, hint }
}

fn age_words(ms: Ms) -> String {
    match ms / 1000 {
        s if s < 90 => format!("{s} s ago"),
        s if s < 90 * 60 => format!("{} min ago", s / 60),
        s => format!("{} h ago", s / 3600),
    }
}

impl Diagnosis {
    /// What was seen, one fact a row: `(what, what rundr sees)`. The rows of the page's panel and the first block of [`Diagnosis::render`].
    pub fn facts(&self) -> Vec<(String, String)> {
        let o = &self.observed;
        let mut lines: Vec<(String, String)> = Vec::new();
        let place = if o.workspace.is_empty() { String::new() } else { format!(" in {}", o.workspace) };
        let program = if o.program.is_empty() { "unknown program".to_owned() } else if o.program_key.is_empty() { o.program.clone() } else { format!("{} ({})", o.program, o.program_key) };
        lines.push((
            "Terminal".to_owned(),
            format!(
                "{}{place}: {program}, {}",
                o.address,
                match o.kind {
                    Kind::Agent => "an agent",
                    Kind::Silent => "a known agent program that has not reported a status",
                    Kind::Other => "not a known agent",
                }
            ),
        ));
        let report = match (&o.word, o.reported) {
            (Some(word), _) => {
                let kind = o.report_kind.as_deref().map(|k| format!(", {k}")).unwrap_or_default();
                let age = o.age.map(|a| format!(", {}", age_words(a))).unwrap_or_default();
                format!("{word}{kind}{age}; a report was received")
            }
            (None, true) => "none now (it reported before, and the status was cleared)".to_owned(),
            (None, false) => "none: no report was ever received".to_owned(),
        };
        lines.push(("Last status report".to_owned(), report));
        lines.push(("Screen".to_owned(), self.screen.clone()));
        for (i, row) in self.matched.iter().enumerate() {
            // The box the agent draws around its dialog is not what matched (and is not in every font): the words are.
            let words = row.trim_matches(|c: char| c.is_whitespace() || "│┃║╭╮╰╯─".contains(c));
            lines.push((if i == 0 { "Matched lines" } else { "" }.to_owned(), format!("\u{201c}{words}\u{201d}")));
        }
        let (input, empty) = match &self.input {
            Some((shape, empty)) => (format!("{shape}'s input line is showing"), if *empty { "yes".to_owned() } else { "no: there is text on it".to_owned() }),
            None => ("no known input line is showing".to_owned(), "not known".to_owned()),
        };
        lines.push(("Input line".to_owned(), input));
        lines.push(("Input line empty".to_owned(), empty));
        lines.push((
            "Screen steady".to_owned(),
            match o.steady {
                Steady::Yes => "yes (two looks, a moment apart, agree)".to_owned(),
                Steady::No => "no: it changed between two looks".to_owned(),
                Steady::NotChecked => "not checked (one look)".to_owned(),
            },
        ));
        let (paste, alt) = o.screen.as_ref().map_or(("unknown", "unknown"), |s| (if s.paste { "on" } else { "off" }, if s.alt { "yes" } else { "no" }));
        lines.push(("Bracketed paste".to_owned(), paste.to_owned()));
        lines.push(("Alternate screen".to_owned(), alt.to_owned()));
        lines
    }

    /// The whole answer, as the lines `rundr automation why` prints and the page's panel copies.
    pub fn render(&self) -> String {
        let lines = self.facts();
        let width = lines.iter().map(|(k, _)| k.chars().count()).max().unwrap_or(0);
        let mut out = String::new();
        for (k, v) in &lines {
            out.push_str(&format!("{k:<width$}  {v}\n"));
        }
        out.push('\n');
        let width = self.decisions.iter().map(|d| d.who.chars().count()).max().unwrap_or(0);
        for d in &self.decisions {
            out.push_str(&format!("{:<width$}  {}\n", d.who, d.words));
        }
        if let Some(hint) = &self.hint {
            out.push_str(&format!("\n{hint}\n"));
        }
        out
    }
}

// ---- a capture ------------------------------------------------------------------------------------------------------------------------------

/// The first line of a capture.
pub const CAPTURE_HEADER: &str = "rundr capture 1";

/// What a capture file says of the terminal and its screen, as text: a few `key: value` lines, then `---`, then the screen's rows (faint text, which a placeholder is, in `⟪ ⟫`). It holds what
/// was on the screen: the caller says so when it writes one.
pub fn capture(o: &Observed) -> String {
    let yes = |b: bool| if b { "yes" } else { "no" };
    let mut out = format!("{CAPTURE_HEADER}\n# The screen below is what the terminal showed. It may hold private text (code, paths, prompts): read it before you share it.\n");
    out.push_str(&format!("address: {}\nworkspace: {}\nprogram: {}\nprogram-key: {}\n", o.address, o.workspace, o.program, o.program_key));
    out.push_str(&format!("terminal: {}\n", match o.kind { Kind::Agent => "agent", Kind::Silent => "silent-agent", Kind::Other => "other" }));
    out.push_str(&format!("report: {}\nreport-kind: {}\nreport-age-ms: {}\nreported-ever: {}\n", o.word.as_deref().unwrap_or("none"), o.report_kind.as_deref().unwrap_or("none"), o.age.map_or("none".to_owned(), |a| a.to_string()), yes(o.reported)));
    match &o.screen {
        Ok(s) => out.push_str(&format!("bracketed-paste: {}\nalt-screen: {}\nscrolled-back: {}\ncols: {}\n", yes(s.paste), yes(s.alt), yes(s.scrolled), s.cols)),
        Err(why) => out.push_str(&format!("screen-error: {}\n", why.replace('\n', " "))),
    }
    out.push_str("# expect: what a person sees there, for a test (add it by hand): input-empty, input-text, or refuse:<pattern>\n");
    out.push_str(&format!("expect: {}\n---\n", o.expect));
    if let Ok(s) = &o.screen {
        out.push_str(&s.as_text());
    }
    out
}

/// What a capture file holds, back as an [`Observed`]; the screen is one look ([`Steady::NotChecked`]).
pub fn parse(text: &str) -> Result<Observed, String> {
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some(CAPTURE_HEADER) {
        return Err(format!("not a rundr capture: its first line must be \"{CAPTURE_HEADER}\""));
    }
    let mut keys: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
    let mut found = false;
    let mut rows: Vec<&str> = Vec::new();
    for line in lines {
        if found {
            rows.push(line);
        } else if line.trim() == "---" {
            found = true;
        } else if !line.starts_with('#') && !line.trim().is_empty() {
            let (k, v) = line.split_once(':').ok_or_else(|| format!("a capture's header lines are \"key: value\", not {line:?}"))?;
            keys.insert(k.trim().to_owned(), v.trim().to_owned());
        }
    }
    if !found {
        return Err("a capture has a line \"---\" before its screen".to_owned());
    }
    let get = |k: &str| keys.get(k).map(String::as_str).filter(|v| !v.is_empty() && *v != "none");
    let yes = |k: &str| keys.get(k).is_some_and(|v| v == "yes");
    let mut screen = Screen::from_text(&rows.join("\n"));
    screen.paste = yes("bracketed-paste");
    screen.alt = yes("alt-screen");
    screen.scrolled = yes("scrolled-back");
    if let Some(cols) = get("cols").and_then(|c| c.parse().ok()) {
        screen.cols = cols;
    }
    let kind = match keys.get("terminal").map(String::as_str) {
        Some("agent") => Kind::Agent,
        Some("silent-agent") => Kind::Silent,
        Some("other") => Kind::Other,
        other => return Err(format!("a capture's \"terminal:\" is agent, silent-agent or other, not {other:?}")),
    };
    Ok(Observed {
        address: keys.get("address").cloned().unwrap_or_default(),
        workspace: keys.get("workspace").cloned().unwrap_or_default(),
        kind,
        program_key: keys.get("program-key").cloned().unwrap_or_default(),
        program: keys.get("program").cloned().unwrap_or_default(),
        word: get("report").map(str::to_owned),
        report_kind: get("report-kind").map(str::to_owned),
        age: get("report-age-ms").and_then(|a| a.parse().ok()),
        reported: yes("reported-ever"),
        screen: match get("screen-error") {
            Some(why) => Err(why.to_owned()),
            None => Ok(screen),
        },
        steady: Steady::NotChecked,
        expect: keys.get("expect").cloned().unwrap_or_default(),
    })
}

/// What a capture's `expect:` line says, and whether the screen reads that way: `input-empty`, `input-text`, or `refuse:<pattern or rule>`.
pub fn meets_expectation(o: &Observed) -> Result<(), String> {
    let Ok(screen) = &o.screen else { return Err("the capture has no screen".to_owned()) };
    let seen = match screen::check(screen) {
        Verdict::Input(Input { text, .. }) if text.trim().is_empty() => "input-empty".to_owned(),
        Verdict::Input(_) => "input-text".to_owned(),
        Verdict::Refuse(r) => format!("refuse:{}", r.pattern),
    };
    if o.expect.is_empty() {
        return Err(format!("the capture has no \"expect:\" line (add one: the screen reads as {seen})"));
    }
    if o.expect == seen { Ok(()) } else { Err(format!("expected {}, the screen reads as {seen}", o.expect)) }
}
