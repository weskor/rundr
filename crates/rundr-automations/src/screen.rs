//! What may be typed into a terminal, read from its screen: the evidence that does not depend on what the program says about itself.
//!
//! An agent's status report (`blocked`, `idle`, see [`crate::report`]) is a word the agent chose to send; the screen is what the person would see. Before anything is typed on the person's behalf
//! the host reads the terminal's visible screen (read-only: the window's own terminal, or a watch-only viewer of the core's) and [`check`] decides from it alone:
//!
//! * **One table of patterns** ([`PATTERNS`]) says what a screen that must not be typed into looks like: numbered options with a selection marker, `(y/n)`, "Press Enter to continue", "Do you want
//!   to", a password prompt, a pager (`:`, `(END)`), an editor on the alternate screen, an agent's own permission dialog, an agent that is mid-turn. Each pattern has a test.
//! * **A table of known input lines** ([`SHAPES`]) says where the input line of Claude Code, Codex, OpenCode and omp is and what is on it. A screen is typed into only when one of them is
//!   recognised: *seeing* the input line is the positive signal (an unknown screen is refused, not allowed). A full-screen program on the alternate screen that is not one of them is refused.
//! * Whether the line is **empty** is read off the cells that are not faint, so a placeholder ("Try \"fix lint\"", "Ask anything…") is not text.
//! * After typing, [`landed`] reads the screen again and says whether the text is on the input line (a bracketed paste of a long text may be shown as a placeholder: `[Pasted text #1 +3 lines]`).
//!
//! No I/O: the host hands over a [`Screen`] (`rundr_term::Snapshot` made plain).

/// How many of the last rows that show something the patterns read.
pub const TAIL: usize = 12;

/// How many characters at the end of what was typed must be at the end of the input line for it to have landed.
const LANDED_TAIL: usize = 48;

/// One row of the screen: every cell as text, and the same with the faint cells (a placeholder, a hint) blank. Both are trimmed at the end.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub text: String,
    pub solid: String,
}

/// What a terminal shows, as plain data.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Screen {
    pub cols: u16,
    pub rows: Vec<Row>,
    /// The program is on the alternate screen (a full-screen program).
    pub alt: bool,
    /// The program asked for bracketed paste (mode 2004).
    pub paste: bool,
    /// The cursor's cell (column, row).
    pub cursor: Option<(u16, u16)>,
    /// The viewport shows history, not the live screen.
    pub scrolled: bool,
}

impl Screen {
    /// A screen from lines of text, as a scene or a test writes one. `⟪` and `⟫` enclose faint text (a placeholder): it is in `text` and blank in `solid`.
    pub fn from_text(text: &str) -> Screen {
        let rows = text.lines().map(Row::of).collect();
        Screen { cols: 100, rows, ..Screen::default() }
    }

    /// The same screen on the alternate screen.
    pub fn on_alt(mut self) -> Screen {
        self.alt = true;
        self
    }

    /// The same screen with bracketed paste on.
    pub fn with_paste(mut self) -> Screen {
        self.paste = true;
        self
    }

    /// The screen as lines of text, in the notation [`Screen::from_text`] reads (`⟪` and `⟫` round faint text), up to the last row that shows something: what a capture of a terminal holds.
    pub fn as_text(&self) -> String {
        let last = self.rows.iter().rposition(|r| !r.text.trim().is_empty()).map_or(0, |i| i + 1);
        let mut out = String::new();
        for row in &self.rows[..last] {
            out.push_str(&row.marked());
            out.push('\n');
        }
        out
    }

    /// The rows that show something.
    fn lit(&self) -> Vec<&Row> {
        self.rows.iter().filter(|r| !r.text.trim().is_empty()).collect()
    }
}

impl Row {
    fn of(line: &str) -> Row {
        let (mut text, mut solid) = (String::new(), String::new());
        let mut faint = false;
        for c in line.chars() {
            match c {
                '⟪' => faint = true,
                '⟫' => faint = false,
                c => {
                    text.push(c);
                    solid.push(if faint { ' ' } else { c });
                }
            }
        }
        Row { text: text.trim_end().to_owned(), solid: solid.trim_end().to_owned() }
    }

    /// The row with its faint text in `⟪ ⟫`: a cell is faint where it holds a character that the solid text has blank, and spaces between two faint characters are faint too.
    fn marked(&self) -> String {
        let text: Vec<char> = self.text.chars().collect();
        let solid: Vec<char> = self.solid.chars().collect();
        let faint_char = |i: usize| text[i] != ' ' && solid.get(i).is_none_or(|c| *c == ' ');
        let faint: Vec<bool> = (0..text.len())
            .map(|i| {
                if text[i] != ' ' {
                    return faint_char(i);
                }
                let before = (0..i).rev().find(|j| text[*j] != ' ').is_some_and(faint_char);
                let after = (i + 1..text.len()).find(|j| text[*j] != ' ').is_some_and(faint_char);
                before && after
            })
            .collect();
        let mut out = String::new();
        let mut open = false;
        for (i, c) in text.iter().enumerate() {
            if faint[i] != open {
                out.push(if faint[i] { '⟪' } else { '⟫' });
                open = faint[i];
            }
            out.push(*c);
        }
        if open {
            out.push('⟫');
        }
        out
    }
}

/// What kind of thing a refused screen is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Options to choose from.
    Choice,
    /// A question to confirm.
    Confirm,
    /// A password or a code.
    Secret,
    Pager,
    Editor,
    /// Another full-screen program.
    FullScreen,
    /// The agent is mid-turn.
    Busy,
    /// The viewport is scrolled back.
    Scrolled,
    /// Nothing that says where the input line is.
    Unseen,
}

/// How a pattern looks at the screen.
#[derive(Clone, Copy, Debug)]
pub enum Look {
    /// Two or more numbered options (`1. Yes`) in the last [`TAIL`] rows, one with a selection marker (`❯`, `›`, `>`, `▶`, `●`).
    Numbered,
    /// One of the words (compared in lower case) in one of the last `n` rows that show something.
    Last(usize, &'static [&'static str]),
    /// The same, but only while no known input line shows: what an agent says above its own input line is history, not a question it asks.
    Bare(usize, &'static [&'static str]),
    /// The last row that shows something is exactly one of these.
    Ends(&'static [&'static str]),
    /// On the alternate screen, one of these words (an editor's own marks) shows.
    Alt(&'static [&'static str]),
}

/// One thing a screen that must not be typed into can look like.
#[derive(Clone, Copy, Debug)]
pub struct Pattern {
    pub name: &'static str,
    pub kind: Kind,
    pub look: Look,
}

/// The table: every screen is read against it, in this order. A pattern is one row here and one test in `screen_tests.rs`.
pub const PATTERNS: &[Pattern] = &[
    Pattern { name: "numbered-options", kind: Kind::Choice, look: Look::Numbered },
    Pattern { name: "menu-keys", kind: Kind::Choice, look: Look::Last(4, &["enter to select", "enter to confirm", "esc to cancel", "↑/↓ to navigate", "↑↓ to select", "press a number to choose", "enter confirm"]) },
    Pattern { name: "permission-dialog", kind: Kind::Confirm, look: Look::Last(TAIL, &["permission required", "allow once", "always allow"]) },
    Pattern { name: "yes-no", kind: Kind::Confirm, look: Look::Last(3, &["(y/n", "[y/n", "(yes/no)", "[yes/no]"]) },
    Pattern { name: "press-enter", kind: Kind::Confirm, look: Look::Last(3, &["press enter", "press return", "press any key", "hit enter to continue"]) },
    Pattern { name: "do-you-want", kind: Kind::Confirm, look: Look::Bare(TAIL, &["do you want to", "would you like to", "are you sure", "do you trust"]) },
    Pattern { name: "password", kind: Kind::Secret, look: Look::Last(2, &["password:", "password for ", "passphrase", "enter pin", "verification code:"]) },
    Pattern { name: "pager", kind: Kind::Pager, look: Look::Ends(&[":", "(END)", "--More--", "-- More --"]) },
    Pattern { name: "pager-help", kind: Kind::Pager, look: Look::Last(1, &["press h for help", "press q to quit", "(press q"]) },
    Pattern { name: "editor", kind: Kind::Editor, look: Look::Alt(&["-- insert --", "-- visual", "-- replace --", "-- normal --", "vim - vi improved", "gnu nano", "^x exit", "^g get help", "^o write out"]) },
    Pattern { name: "mid-turn", kind: Kind::Busy, look: Look::Last(TAIL, &["esc to interrupt", "ctrl+c to interrupt", "press esc to stop"]) },
];

/// Why a screen was refused: the pattern (or rule) that did it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub pattern: &'static str,
    pub kind: Kind,
}

impl Refusal {
    /// Why, for the row of a message that waits; `who` is the program's name ("Claude Code").
    pub fn words(&self, who: &str) -> String {
        match self.kind {
            Kind::Choice => format!("{who} is asking you to choose"),
            Kind::Confirm => format!("{who} is asking you to confirm"),
            Kind::Secret => format!("a password is being asked for in {who}'s terminal"),
            Kind::Pager => format!("a pager is open in {who}'s terminal"),
            Kind::Editor => format!("an editor is open in {who}'s terminal"),
            Kind::FullScreen => format!("a full-screen program is open in {who}'s terminal"),
            Kind::Busy => format!("{who} is working"),
            Kind::Scrolled => format!("{who}'s screen is scrolled back, so rundr cannot see it"),
            Kind::Unseen => format!("rundr cannot see {who}'s input line"),
        }
    }
}

/// The input line of a known agent, as the screen shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Input {
    /// Which row of [`SHAPES`] recognised it.
    pub shape: &'static str,
    /// What is on the line, in solid (not faint) cells, rows joined by one space.
    pub text: String,
}

impl Input {
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty()
    }
}

/// What a screen allows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// A known agent's input line is showing, with this on it.
    Input(Input),
    /// Do not type.
    Refuse(Refusal),
}

fn refuse(pattern: &'static str, kind: Kind) -> Verdict {
    Verdict::Refuse(Refusal { pattern, kind })
}

/// What `screen` allows: a refusal when a pattern of [`PATTERNS`] matches (or the screen is scrolled back, blank, a full-screen program that is not a known agent, or shows no input line
/// that is known), else the input line it shows.
pub fn check(screen: &Screen) -> Verdict {
    explain(screen).verdict
}

/// [`check`] with what it looked at: the rows a pattern matched, and the known input line the screen shows (even when a pattern refuses it).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Explained {
    pub verdict: Verdict,
    /// The rows that made a pattern match, as the screen shows them (trimmed at the end); none for a rule that is not a pattern (scrolled back, blank, no input line).
    pub matched: Vec<String>,
    /// The known input line the screen shows, whatever the verdict.
    pub input: Option<Input>,
}

/// [`check`], saying what it saw.
pub fn explain(screen: &Screen) -> Explained {
    let done = |verdict, matched: Vec<String>, input| Explained { verdict, matched, input };
    if screen.scrolled {
        return done(refuse("scrolled-back", Kind::Scrolled), Vec::new(), None);
    }
    let lit = screen.lit();
    if lit.is_empty() {
        return done(refuse("blank", Kind::Unseen), Vec::new(), None);
    }
    let input = find_input(screen);
    for p in PATTERNS {
        if matches!(p.look, Look::Bare(..)) && input.is_some() {
            continue;
        }
        let rows = p.look.matched(screen, &lit);
        if !rows.is_empty() {
            return done(refuse(p.name, p.kind), rows, input);
        }
    }
    match input.clone() {
        Some(found) => done(Verdict::Input(found), Vec::new(), input),
        None if screen.alt => done(refuse("full-screen", Kind::FullScreen), Vec::new(), None),
        None => done(refuse("no-input-line", Kind::Unseen), Vec::new(), None),
    }
}

impl Look {
    /// The rows of `screen` that make this look match (none: it does not), as the screen shows them. `lit`: the rows that show something.
    fn matched(&self, screen: &Screen, lit: &[&Row]) -> Vec<String> {
        let tail = |n: usize| &lit[lit.len().saturating_sub(n)..];
        let text = |rows: &[&Row]| rows.iter().map(|r| r.text.clone()).collect::<Vec<_>>();
        match *self {
            Look::Numbered => {
                let rows = tail(TAIL);
                if numbered(rows) { text(&rows.iter().filter(|r| option_of(&r.text).is_some()).copied().collect::<Vec<_>>()) } else { Vec::new() }
            }
            Look::Last(n, words) | Look::Bare(n, words) => text(&tail(n).iter().filter(|r| words.iter().any(|w| r.text.to_lowercase().contains(&w.to_lowercase()))).copied().collect::<Vec<_>>()),
            Look::Ends(ends) => lit.last().filter(|r| ends.contains(&r.text.trim())).map(|r| vec![r.text.clone()]).unwrap_or_default(),
            Look::Alt(words) => {
                if !screen.alt {
                    return Vec::new();
                }
                screen.rows.iter().filter(|r| words.iter().any(|w| r.text.to_lowercase().contains(w))).map(|r| r.text.clone()).collect()
            }
        }
    }
}

/// The selection markers a menu draws before the chosen option.
const MARKERS: &[char] = &['❯', '›', '>', '▶', '▸', '►', '●', '◉', '➤', '→', '*'];

/// A row that is a numbered option: its marker (if it has one) and that it has a number, a dot or bracket and a word.
fn option_of(row: &str) -> Option<bool> {
    let t = row.trim_start_matches(|c: char| c.is_whitespace() || FRAME.contains(&c));
    let (marked, rest) = match t.chars().next() {
        Some(c) if MARKERS.contains(&c) => (true, t[c.len_utf8()..].trim_start()),
        _ => (false, t),
    };
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    let after = &rest[digits..];
    let numbered = (1..=2).contains(&digits) && (after.starts_with(". ") || after.starts_with(") "));
    numbered.then_some(marked)
}

fn numbered(tail: &[&Row]) -> bool {
    let options: Vec<bool> = tail.iter().filter_map(|r| option_of(&r.text)).collect();
    options.len() >= 2 && options.iter().any(|marked| *marked)
}

// ---- the known input lines --------------------------------------------------------------------------------------------------------------------

/// A way to find a known agent's input line on a screen.
#[derive(Clone, Copy)]
pub struct Shape {
    /// The agents it is for.
    pub name: &'static str,
    pub find: fn(&Screen) -> Option<String>,
}

/// The known input lines, in the order they are tried. Claude Code's and omp's are one shape: a prompt glyph at the start of the first row of a box or between two rules.
pub const SHAPES: &[Shape] = &[Shape { name: "Claude Code and omp", find: boxed_prompt }, Shape { name: "Codex", find: codex_composer }, Shape { name: "OpenCode", find: opencode_prompt }];

fn find_input(screen: &Screen) -> Option<Input> {
    SHAPES.iter().find_map(|s| (s.find)(screen).map(|text| Input { shape: s.name, text }))
}

/// The characters a box or a bar is drawn with at the edge of a row.
const FRAME: &[char] = &['│', '┃', '║', '|'];

/// `row` without its spaces and the frame characters at its two ends.
fn unframed(row: &str) -> &str {
    row.trim().trim_matches(|c: char| FRAME.contains(&c)).trim()
}

/// A row that is a rule or the edge of a box (`────`, `╭──╮`, `╰──╯`).
fn is_rule(row: &str) -> bool {
    let t = row.trim();
    t.chars().count() >= 6 && t.chars().all(|c| matches!(c, '─' | '━' | '═' | '╭' | '╮' | '╰' | '╯' | '┌' | '┐' | '└' | '┘' | '╌' | '╍'))
}

/// `row` after a prompt glyph (`>` or `❯`) that stands alone at its start.
fn after_prompt(row: &str) -> Option<&str> {
    let mut chars = row.chars();
    let glyph = chars.next()?;
    let rest = chars.as_str();
    ((glyph == '>' || glyph == '❯') && (rest.is_empty() || rest.starts_with(' '))).then(|| rest.trim())
}

fn joined(parts: impl Iterator<Item = String>) -> String {
    parts.filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ")
}

/// Claude Code (a box or two rules round a row that starts with `>` or `❯`) and omp (reconstructed the same way, see `docs/automations.md`).
fn boxed_prompt(screen: &Screen) -> Option<String> {
    let rows = &screen.rows;
    (1..rows.len()).rev().find_map(|i| {
        after_prompt(unframed(&rows[i].text))?;
        if !is_rule(&rows[i - 1].text) {
            return None;
        }
        let end = (i + 1..rows.len().min(i + 9)).find(|j| is_rule(&rows[*j].text))?;
        let first = after_prompt(unframed(&rows[i].solid)).unwrap_or_default().to_owned();
        Some(joined(std::iter::once(first).chain(rows[i + 1..end].iter().map(|r| unframed(&r.solid).to_owned()))))
    })
}

/// Codex: a composer row that starts with `›`, and the rows of the same input that wrap under it, up to its footer.
fn codex_composer(screen: &Screen) -> Option<String> {
    let rows = &screen.rows;
    let i = rows.iter().rposition(|r| r.text.trim_start().starts_with('›') && r.text.len() - r.text.trim_start().len() <= 2)?;
    let first = rows[i].solid.trim_start().trim_start_matches('›').trim().to_owned();
    let footer = |t: &str| t.contains("context left") || t.contains("for shortcuts") || t.contains("⏎ send");
    let wrapped = rows[i + 1..].iter().take_while(|r| !r.text.trim().is_empty() && r.text.starts_with("  ") && !footer(&r.text)).map(|r| r.solid.trim().to_owned());
    Some(joined(std::iter::once(first).chain(wrapped)))
}

/// OpenCode's TUI: a block of rows that start with the heavy bar `┃`; the last of four or more is its agent and model line, not input.
fn opencode_prompt(screen: &Screen) -> Option<String> {
    let rows = &screen.rows;
    let bar = |r: &Row| r.text.trim_start().starts_with('┃');
    let end = rows.iter().rposition(bar)? + 1;
    let start = rows[..end].iter().rposition(|r| !bar(r)).map_or(0, |p| p + 1);
    let block = &rows[start..end];
    if block.len() < 3 {
        return None;
    }
    let content = if block.len() >= 4 { &block[..block.len() - 1] } else { block };
    Some(joined(content.iter().map(|r| unframed(&r.solid).to_owned())))
}

// ---- after typing -----------------------------------------------------------------------------------------------------------------------------

/// What a pasted text can be shown as on an input line.
const PASTE_PLACEHOLDERS: &[&str] = &["[pasted text", "[pasted content", "[pasted ~"];

/// What the screen says of text that was typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Landed {
    /// The text is at the end of the input line (or a paste of it is shown as a placeholder).
    Yes,
    /// The input line shows, and the text is not on it.
    No,
    /// The screen now must not be typed into (an agent asked something meanwhile).
    Refused(Refusal),
}

fn squeezed(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Whether `typed` is on the input line of `screen`. `pasted`: it went in as a bracketed paste.
pub fn landed(screen: &Screen, typed: &str, pasted: bool) -> Landed {
    match check(screen) {
        Verdict::Refuse(r) => Landed::Refused(r),
        Verdict::Input(input) => {
            let (on_line, wanted) = (squeezed(&input.text), squeezed(typed));
            let tail: String = wanted.chars().rev().take(LANDED_TAIL).collect::<Vec<_>>().into_iter().rev().collect();
            let placeholder = pasted && PASTE_PLACEHOLDERS.iter().any(|p| on_line.to_lowercase().contains(&squeezed(p)));
            if (!tail.is_empty() && on_line.ends_with(&tail)) || placeholder { Landed::Yes } else { Landed::No }
        }
    }
}
