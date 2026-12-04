//! The agent a scene (or a test that has no core) types into: what a real one would show of what was typed, so a message an automation types is seen on the terminal's input line, confirmed there,
//! and sent.
//!
//! It is Claude Code's idle screen, reconstructed (see `crates/rundr-automations/src/screen_tests.rs` for what is real and what is not): a box with a `>` prompt and a faint placeholder, a
//! footer, bracketed paste on. Typing puts the text on the input line, Enter turns it into a message the agent is working on, a question (`asking`) replaces the box with a permission dialog, and
//! an agent that does not echo (`swallow`) shows nothing of what was typed. Nothing here is a model: the screens are fixed text.

/// The inside width of the box, in cells.
const INNER: usize = 58;

/// The most rows of text the box shows before it scrolls.
const MAX_ROWS: usize = 6;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SceneAgent {
    /// What is on the input line.
    pub input: String,
    /// The agent is asking a question: a permission dialog is where the box was.
    pub asking: bool,
    /// What is typed does not show (a program that does not echo it, or shows it another way).
    pub swallow: bool,
    /// A screen that is not the agent's at all (a shell prompt, a program rundr does not know): painted as it is, and what is typed does nothing to it.
    pub plain: Option<String>,
    /// The message the agent is working on: what Enter sent.
    pub working: Option<String>,
    /// The inside width of the idle screen's box, where the pane is narrower than the usual 58 cells (a split of a small window): the box must fit on one row or the screen reads as no input line.
    pub width: Option<usize>,
    /// What was sent with Enter, in order.
    pub submitted: Vec<String>,
}

impl SceneAgent {
    /// Claude Code between turns, with nothing on its input line.
    pub fn idle() -> SceneAgent {
        SceneAgent::default()
    }

    /// Claude Code between turns in a pane `inner` cells wide inside its box.
    pub fn narrow(inner: usize) -> SceneAgent {
        SceneAgent { width: Some(inner), ..SceneAgent::default() }
    }

    /// With `text` on the input line (the person's draft, or an earlier message).
    pub fn with_draft(text: &str) -> SceneAgent {
        SceneAgent { input: text.to_owned(), ..SceneAgent::default() }
    }

    /// Asking whether to run a command.
    pub fn asking() -> SceneAgent {
        SceneAgent { asking: true, ..SceneAgent::default() }
    }

    /// A screen that is not an agent's: what a shell, or a program rundr does not know, shows.
    pub fn plain(text: &str) -> SceneAgent {
        SceneAgent { plain: Some(text.to_owned()), ..SceneAgent::default() }
    }

    /// What typing `bytes` does: text (in a bracketed paste or not) goes on the line, Enter sends it, nothing else does anything. Under a dialog there is no line: nothing is shown (the scene
    /// does not play out what a real dialog would make of a key, an answer).
    pub fn apply(&mut self, bytes: &[u8]) {
        if self.asking || self.plain.is_some() {
            return;
        }
        let mut text: Vec<u8> = Vec::new();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i..].starts_with(b"\x1b[200~") || bytes[i..].starts_with(b"\x1b[201~") {
                i += 6;
                continue;
            }
            match bytes[i] {
                b'\r' => {
                    if !self.swallow {
                        self.input.push_str(&String::from_utf8_lossy(&text));
                        let sent = std::mem::take(&mut self.input);
                        self.submitted.push(sent.clone());
                        self.working = Some(sent);
                    }
                    text.clear();
                }
                0x00..=0x1f | 0x7f => {}
                b => text.push(b),
            }
            i += 1;
        }
        if !self.swallow {
            self.input.push_str(&String::from_utf8_lossy(&text));
        }
    }

    /// The whole screen as bytes for a terminal: cleared, bracketed paste on, then the lines.
    pub fn paint(&self) -> String {
        if let Some(plain) = &self.plain {
            return format!("\x1b[?2004h\x1b[H\x1b[2J{}", plain.replace('\n', "\r\n"));
        }
        let inner = self.width.unwrap_or(INNER);
        let rule = "─".repeat(inner + 2);
        let mut rows: Vec<String> = vec!["\x1b[1mClaude Code\x1b[0m".to_owned(), String::new()];
        if self.asking {
            rows.push("\x1b[2m> Remove the old toast code\x1b[0m".to_owned());
            rows.push(String::new());
            rows.push(format!("╭{rule}╮"));
            for line in ["Bash command", "", "  cargo test -p rundr", "  Run the unit tests", "", "Do you want to proceed?"] {
                rows.push(format!("│ {line:<INNER$} │"));
            }
            rows.push(format!("│ \x1b[32m{:<INNER$}\x1b[0m │", "❯ 1. Yes"));
            rows.push(format!("│ {:<INNER$} │", "  2. Yes, and don't ask again for cargo test commands"));
            rows.push(format!("│ {:<INNER$} │", "  3. No, and tell Claude what to do differently (esc)"));
            rows.push(format!("╰{rule}╯"));
        } else {
            match &self.working {
                Some(sent) => {
                    rows.push(format!("\x1b[2m> {}\x1b[0m", sent.chars().take(inner).collect::<String>()));
                    rows.push(String::new());
                    rows.push("\x1b[33m✻ Working… (3s · esc to interrupt)\x1b[0m".to_owned());
                }
                None => {
                    rows.push("\x1b[2m> Remove the old toast code\x1b[0m".to_owned());
                    rows.push(String::new());
                    rows.push("⏺ Done: the old toast code is removed and the tests pass.".to_owned());
                }
            }
            rows.push(String::new());
            rows.push(format!("╭{rule}╮"));
            let chars: Vec<char> = self.input.chars().collect();
            let width = inner - 2;
            if chars.is_empty() {
                let hint = if self.working.is_some() { "Press up to edit queued messages" } else { "Try \"refactor toasts.rs\"" };
                rows.push(format!("│ > \x1b[2m{hint:<width$}\x1b[22m │"));
            } else {
                // A long text scrolls inside the box: the last rows show, as in the agent's own.
                let lines: Vec<&[char]> = chars.chunks(width).collect();
                for (n, chunk) in lines[lines.len().saturating_sub(MAX_ROWS)..].iter().enumerate() {
                    let line: String = chunk.iter().collect();
                    rows.push(format!("│ {} {line:<width$} │", if n == 0 { ">" } else { " " }));
                }
            }
            rows.push(format!("╰{rule}╯"));
            rows.push("  ? for shortcuts".to_owned());
        }
        format!("\x1b[?2004h\x1b[H\x1b[2J{}", rows.join("\r\n"))
    }
}

#[cfg(feature = "dev")]
/// A workspace's history file as an engine that had run for months would leave it, for the stress scenes: `count` runs, a minute apart, newest at `at`, of the automations `ids` in turn (`names[i]` is the name of `ids[i]`), their outcomes cycling.
pub fn stress_history(workspace: &str, ids: &[String], names: &[String], count: usize, at: crate::model::Ms) -> crate::model::History {
    use crate::model::{History, Outcome, Run, VERSION};
    const OUTCOMES: [Outcome; 6] = [Outcome::Fired, Outcome::Late, Outcome::Skipped, Outcome::Failed, Outcome::Expired, Outcome::Disabled];
    let runs = (0..count)
        .map(|i| Run {
            at: at - i as crate::model::Ms * 60_000,
            automation: ids[i % ids.len()].clone(),
            name: names[i % ids.len()].clone(),
            outcome: OUTCOMES[i % OUTCOMES.len()],
            event: Some("checks.failed".to_owned()),
            output: format!("run {i}"),
            sent: None,
            exit: None,
            kind: None,
            data: None,
            to: None,
            replayed: false,
            delivered: None,
            turn_end: None,
            held: false,
            previous: false,
        })
        .collect();
    History { version: VERSION, workspace: workspace.to_owned(), name: String::new(), runs }
}
