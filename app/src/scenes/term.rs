//! The scenes of the terminal's safety and navigation (`term_safety`, `term_find`): the paste question, the link question, the find bar and the prompt jumps,
//! over a shell session with scrollback whose prompts are marked (OSC 133) or not. Fixed text, no core. And a terminal that is still being asked for (`starts`): a new tab, and a split beside a shell, asked for
//! two seconds ago ("Still starting…", with what was typed let go) and failed.

use super::{focus, one_pane, screen};
use crate::state::{Overlay, Rundr};
use rundr_feature_terminal_safety::{PendingLink, PendingPaste};
use rune::TextEdit;
use rundr_term::links::{Doubt, Target};
use rundr_core::layout::Axis;
use rundr_core::start::Event;
use rundr_core::starts::{Place, Spec};
use serde_json::json;

/// A shell session of nine commands over 120 lines of scrollback: each prompt is marked as OSC 133 marks it when `marked`, and the same text is shown
/// plain when not. The commands before the last are scrolled out of the 40-odd rows a 1280 by 800 window shows.
pub fn session(marked: bool) -> String {
    let mark = |m: &str| if marked { format!("\x1b]133;{m}\x07") } else { String::new() };
    let commands = ["cargo build -p rundr", "cargo test -p rundr-term", "git status", "cargo clippy --all-targets", "cargo test -p rundr", "git diff --stat", "cargo build --release", "cargo test -p rundr-explain", "cargo fmt --check"];
    let mut out = String::new();
    for (n, command) in commands.iter().enumerate() {
        out += &format!("{}\x1b[1;32muser@host\x1b[0m:\x1b[1;34m~/rundr\x1b[0m$ {command}{}\r\n{}", mark("A"), mark("B"), mark("C"));
        for i in 0..11 {
            match (n % 3, i) {
                (1, 4) => out += &format!("\x1b[33mwarning\x1b[0m: unused import: `HashMap`\r\n  \x1b[34m-->\x1b[0m src/module{n}.rs:{}:5\r\n", 3 + n),
                (1, 7) => out += "\x1b[33mwarning\x1b[0m: unused variable: `Warning`\r\n",
                (2, 5) => out += &format!("test result: ok. {} passed; 0 failed; 0 ignored\r\n", 20 + 7 * n),
                _ => out += &format!("   Compiling crate{n}-{i} v0.{n}.{i} (/work/rundr/crates/crate{n}-{i})\r\n"),
            }
        }
        out += &format!("{}\r\n", mark("D;0"));
    }
    out + &format!("{}\x1b[1;32muser@host\x1b[0m:\x1b[1;34m~/rundr\x1b[0m$ ", mark("A"))
}

fn shell(s: &mut Rundr, marked: bool) {
    one_pane(s);
    screen(s, "p1", "t1", &session(marked));
    focus(s, "p1");
}

fn paste_dialog(s: &mut Rundr, text: &str) {
    shell(s, false);
    s.safety.paste = Some(PendingPaste { key: "p1".into(), text: text.to_owned(), dont_ask: false });
    s.open_overlay(Overlay::PasteGuard);
}

/// Four lines of a script into a shell that did not ask for bracketed paste.
pub fn paste_lines(s: &mut Rundr) {
    paste_dialog(s, "cd ~/work/rundr\ngit fetch origin\ngit rebase origin/main\ncargo test -p rundr -p rundr-term\n");
}

/// One line with an escape sequence and ^C in it: shown as pictures.
pub fn paste_controls(s: &mut Rundr) {
    paste_dialog(s, "echo done\x1b[31m; \x03rm -rf build/ # looks harmless\r\n");
}

/// A long script: the box scrolls and says how many lines it holds beyond what it lists.
pub fn paste_long(s: &mut Rundr) {
    let script: String = (1..=260).map(|n| format!("echo \"step {n} of the installer\" && sleep 0.1\n")).collect();
    paste_dialog(s, &script);
}

/// The same paste with "Don't ask again" ticked.
pub fn paste_ticked(s: &mut Rundr) {
    paste_lines(s);
    if let Some(p) = &mut s.safety.paste {
        p.dont_ask = true;
    }
}

fn link_dialog(s: &mut Rundr, target: &str, shown: Option<&str>, doubt: Doubt) {
    // The proofs press Open: the opener seam takes it and nothing real is launched.
    rundr_term::links::set_opener(Some(Box::new(|_| {})));
    shell(s, false);
    s.safety.link = Some(PendingLink { target: Target::Url(target.to_owned()), shown: shown.map(str::to_owned), doubt, file: None });
    s.open_overlay(Overlay::LinkConfirm);
}

/// An OSC 8 link that says one address and goes to another.
pub fn link_text(s: &mut Rundr) {
    link_dialog(s, "https://github.com.session-check.example/rundr/rundr/pull/412?token=7f3a9c", Some("https://github.com/rundr/rundr/pull/412"), Doubt { text_differs: true, odd_scheme: false });
}

/// A link that is not a web page.
pub fn link_scheme(s: &mut Rundr) {
    link_dialog(s, "ssh://deploy@build-7.internal.example:2222/srv/releases", None, Doubt { text_differs: false, odd_scheme: true });
}

/// A link whose text differs and whose scheme is not a web one.
pub fn link_both(s: &mut Rundr) {
    link_dialog(s, "mailto:security@example.com?subject=reset%20password", Some("Click here for your invoice"), Doubt { text_differs: true, odd_scheme: true });
}

/// The find bar, opened by the key (Ctrl Shift F) on a terminal with scrollback: empty, with the query typed, with no result, with the case switch on.
/// The scripts of the proof type into it; these scenes only open the terminal.
pub fn find(s: &mut Rundr) {
    shell(s, true);
}

fn found(s: &mut Rundr, query: &str, case: bool) {
    shell(s, true);
    s.safety.find.key = Some("p1".into());
    s.safety.find.edit = TextEdit::new(query);
    s.safety.find.case = case;
    rundr_feature_terminal_safety::term_find_run(s);
}

pub fn find_matches(s: &mut Rundr) {
    found(s, "warning", false);
}

pub fn find_none(s: &mut Rundr) {
    found(s, "segfault", false);
}

pub fn find_case(s: &mut Rundr) {
    found(s, "Warning", true);
}

/// The jump to the previous prompt, twice: the second-last command's prompt is the top row.
pub fn prompt_landed(s: &mut Rundr) {
    shell(s, true);
    rundr_feature_terminal_safety::term_prompt_jump(s, -1);
    rundr_feature_terminal_safety::term_prompt_jump(s, -1);
}

/// The same jump in a shell that marks nothing: a quiet toast says so.
pub fn prompt_none(s: &mut Rundr) {
    shell(s, false);
    rundr_feature_terminal_safety::term_prompt_jump(s, -1);
}

pub const STARTING: &[super::Scene] = &[("term-starting", starting), ("term-still-starting", still_starting), ("term-start-failed", start_failed)];

/// A pane for a terminal asked for at second `at` of the window's clock, beside the shell of `p1` (or, with `place`, where that says), the keyboard in it. A time the scene's clock never reaches keeps it starting.
fn asking(s: &mut Rundr, at: f64, place: Place) {
    shell(s, false);
    let spec = Spec { pane: "p9".into(), title: "zsh".into(), place, argv: Vec::new(), cwd: Some("/work/rundr".into()), labels: json!({}), on: None, after: None };
    s.starts.begin(&mut s.model, at, spec);
}

/// A new tab: its pane is there in the frame the key was pressed, the mark and (after the loading delay) the one busy ring.
pub fn starting(s: &mut Rundr) {
    asking(s, 1.0e6, Place::Tab { space: "sp1".into(), tab: "tb9".into(), tab_name: "shell".into() });
}

/// A split asked for two seconds ago: "Still starting…" with Cancel, and what was typed in the meantime let go (said under the line).
pub fn still_starting(s: &mut Rundr) {
    asking(s, 0.0, Place::Split { target: "p1".into(), axis: Axis::Row });
    s.starts.feed(&mut s.model, 0.0, "p9", Event::Typed { bytes: b"ls".to_vec() });
    s.starts.tick(&mut s.model, rundr_core::start::SLOW_AFTER);
}

/// The core said no (or did not answer in ten seconds): why, with "Try again" and "Close".
pub fn start_failed(s: &mut Rundr) {
    asking(s, 0.0, Place::Split { target: "p1".into(), axis: Axis::Row });
    s.starts.feed(&mut s.model, 0.5, "p9", Event::Answered { now: 0.5, result: Err(rundr_core::start::TIMED_OUT.into()) });
}
