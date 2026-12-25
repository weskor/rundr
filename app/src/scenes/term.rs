//! The scenes of the terminal's safety and navigation (`term_safety`, `term_find`): the paste question, the link question, the find bar and the prompt jumps,
//! over a shell session with scrollback whose prompts are marked (OSC 133) or not. Fixed text, no core. And a terminal that is still being asked for (`starts`): a new tab, and a split beside a shell, asked for
//! two seconds ago ("Still starting…", with what was typed let go) and failed.

use super::{focus, one_pane, screen, side};
use crate::state::{Overlay, Rundr};
use rundr_feature_terminal_safety::{PendingLink, PendingPaste};
use rune::TextEdit;
use rundr_term::links::{Doubt, Target};
use rundr_core::layout::Axis;
use rundr_shell::start::Event;
use rundr_shell::starts::{Place, Spec};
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

/// An editor link whose text is its target: asked all the same, in another app's words.
pub fn link_editor(s: &mut Rundr) {
    let target = "vscode://file/home/me/work/rundr/crates/rundr-term/src/links.rs:77:5";
    link_dialog(s, target, Some(target), Doubt { text_differs: false, odd_scheme: true });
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
    s.starts.tick(&mut s.model, rundr_shell::start::SLOW_AFTER);
}

/// The core said no (or did not answer in ten seconds): why, with "Try again" and "Close".
pub fn start_failed(s: &mut Rundr) {
    asking(s, 0.0, Place::Split { target: "p1".into(), axis: Axis::Row });
    s.starts.feed(&mut s.model, 0.5, "p9", Event::Answered { now: 0.5, result: Err(rundr_shell::start::TIMED_OUT.into()) });
}

// ---- paths in an agent's output ----------------------------------------------------------------------------------------------------------------------

/// An agent's output with a path of each shape: one that is a file here, with its place, in prose, in quotes, as a diff has it; and words that only look like paths.
const AGENT_PATHS: &str = "\x1b[1mClaude Code\x1b[0m\r\n\r\n\x1b[2m> Fix the failing parse test\x1b[0m\r\n\r\n\x1b[36m\u{25cf}\x1b[0m Read(src/main.rs:12)\r\n  \u{23bf} Read 24 lines\r\n\x1b[36m\u{25cf}\x1b[0m Update(src/parse.rs)\r\n  \u{23bf} src/parse.rs:9:5: unclosed quote, see `README.md`\r\n\x1b[36m\u{25cf}\x1b[0m Still failing: run ./scripts/test.sh or read \"docs/architecture.md\"\r\n    +++ b/src/lib.rs   and/or  src/gone.rs:1  v0.3.1  1/2\r\n\r\n\x1b[33mWorking\u{2026}\x1b[0m ";

/// The point over the middle of the text `at` of the terminal's screen, in the terminal's own points.
fn over(term: &rundr_term::Terminal, at: &str) -> (f32, f32) {
    let (cw, ch) = term.cell_px();
    let (row, col) = AGENT_PATHS.lines().position(|l| l.contains(at)).zip(AGENT_PATHS.lines().find_map(|l| l.split_once(at).map(|(head, _)| head.chars().count()))).expect("text on screen");
    ((col as f32 + at.chars().count() as f32 / 2.0) * cw as f32, (row as f32 + 0.5) * ch as f32)
}

/// The agent's output over the files of the Files scene's folder, the terminal looking in it for paths (the look runs at once here: no worker).
fn agent_paths(s: &mut Rundr, base: &str, panel: rundr_ui::window::Panel) {
    side::put(s, base, side::beside(panel, None, rundr_feature_side::Focus::Terminal));
    screen(s, "p1", "t1", AGENT_PATHS);
    focus(s, "p1");
    let folder = s.files.panes.get("sp1").map(|p| p.root.clone());
    let term = &s.panes.terms["p1"].term;
    term.set_places(Some(rundr_term::Places { cwd: folder.clone(), folder }));
    term.set_looker(Some(|job: rundr_term::paths::Job| job()));
}

/// The pointer over `at` with the link modifier: the first look finds the file, the second shows its link.
fn hover(s: &Rundr, at: &str) {
    let term = &s.panes.terms["p1"].term;
    let point = over(term, at);
    for _ in 0..2 {
        term.hover(Some(point), true);
    }
}

/// The modifier held over `src/parse.rs:9:5`: it is underlined with its place, the words that only look like paths are not.
pub fn path_hover(s: &mut Rundr) {
    agent_paths(s, "files-tree", rundr_ui::window::Panel::Files);
    hover(s, "src/parse.rs:9:5");
}

/// After the click: the file is in the Files pane beside the terminal at line 9, the keyboard in the terminal.
pub fn path_files(s: &mut Rundr) {
    agent_paths(s, "files-tree", rundr_ui::window::Panel::Files);
    hover(s, "src/parse.rs:9:5");
    if let Some((rundr_term::LinkTarget::Path(link), _)) = s.panes.terms["p1"].term.link_with_text_at(over(&s.panes.terms["p1"].term, "src/parse.rs:9:5")) {
        s.open_path("p1", &link, false, &mut rune::Tx::default());
    }
}

/// After the click on a file that the open change touches: Review beside the terminal, on that line of the diff.
pub fn path_review(s: &mut Rundr) {
    agent_paths(s, "change-review", rundr_ui::window::Panel::Changes);
    let link = rundr_term::PathLink { shown: "src/review/parse.rs".into(), real: "/work/rundr/src/review/parse.rs".into(), rel: Some("src/review/parse.rs".into()), dir: false, spot: rundr_term::paths::Spot { line: Some(42), ..Default::default() } };
    s.open_path("p1", &link, false, &mut rune::Tx::default());
}
