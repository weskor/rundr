//! What the person's paste and a link in terminal text may do before they reach anything: OpenCode's `terminal-surface` guards (`paste.rs`, `osc8.rs`), over
//! rundr's terminals. Nothing here types, opens or sends on a key by itself: a paste that would run commands, and a link that is not what it says, wait in a
//! dialog (`change::dialog`, the window's own presets) until the person answers, and Cancel is what the keyboard is on.
//!
//! ## The paste rule (`judge`)
//!
//! | The paste | The program asked for bracketed paste | It didn't |
//! | --- | --- | --- |
//! | one line | sent as it is | sent as it is |
//! | one line and a line break | sent as it is (the program sees a paste and runs nothing) | sent without the break, so it waits for Enter |
//! | several lines, or control characters | sent as it is | asks first, showing what runs; then sent without the last break |
//! | the paste-end sequence (`ESC [ 2 0 1 ~`) | asks first: it would end the paste early | asks first |
//!
//! Without bracketed paste a shell reads every line break as Enter, so a pasted script runs line by line as it arrives. With it the program takes the whole
//! text as one paste, which is why control characters are not asked about there (OpenCode's rule, followed as it is): only the sequence that would end
//! the paste early is. A control character is any of Unicode's but the tab and the line breaks. The warning is the setting `terminal_paste_warning`; with it
//! off a paste goes as it always did, whole.
//!
//! ## The link rule (`rundr_term::links::doubt`)
//!
//! A link opens at once when it is what it says and is a web one: found in the text (its text is its target), or marked by the program (OSC 8)
//! with text equal to its target, and `http` or `https`. Otherwise (the text shown differs from the target, or the scheme is
//! another one: `mailto`) the dialog says both and asks. Only `http`, `https` and `mailto` (`rundr_term::links::OPENABLE`, after trimming and lower-casing the scheme) reach the system's
//! opener without a question, which `links::open` itself enforces. The editor schemes `vscode`, `vscode-insiders`, `cursor` and `zed` (`links::EDITORS`) are ALWAYS asked about, also
//! when the text is the target, in a question that says it opens in another app; only its Open reaches the opener, through `links::open_asked` (`links::open` refuses them). A link with another
//! scheme (`ssh`, `smb`, `x-apple.systempreferences`, ...), or a control character, opens nothing and a toast names the scheme.
//!
//! A `file:` URL (in the text, or marked by the program) is a path: when it names a file of this computer that exists, it is taken as a path in the text is (below);
//! otherwise (a terminal on another computer, no such file) nothing opens and a toast says so. The system's opener never gets one: on macOS it would run a `.command`.
//!
//! A path in the text (`src/a.rs:42`) is no part of this rule: it is a link only when the file exists, it opens in the window's own viewer and never in the system's
//! opener, and it shows what it opens, so nothing is asked, except for a file outside the space's folder (the Files pane's own question).

use rundr_ui::dialog::{self, Spec, cancel, primary};
use rundr_ui::tokens::ty;
use rundr_ui::dialog::focusable;
use crate::{Gate, SafetyHost};
use opencode_ui::dialog::DialogSize;
use opencode_ui::palette::Pal;
use opencode_ui::style::CODE;
use rune::{El, Tx, col, text};
use rundr_term::LinkTarget;
use rundr_term::links::{self, Doubt, Target};

/// A paste waiting for the person's answer: into which terminal, what, and whether "Don't ask again" is ticked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingPaste {
    pub key: String,
    pub text: String,
    pub dont_ask: bool,
}

/// A link waiting for the person's answer: where it goes, the text the program put on it (OSC 8), and why it is asked about. `file`: the link is one in a
/// file the Files pane shows (a Markdown link), whose words are the file's and not the person's: it is always asked about.
#[derive(Clone, Debug, PartialEq)]
pub struct PendingLink {
    pub target: Target,
    pub shown: Option<String>,
    pub doubt: Doubt,
    pub file: Option<String>,
}

/// What pasting does: goes to the program as this text, or waits for the person.
#[derive(Debug, PartialEq, Eq)]
pub enum Paste {
    Send(String),
    Ask,
}

/// What pasting `text` does in a program that has (`bracketed`) or hasn't asked for bracketed paste: the table above.
pub fn judge(text: &str, bracketed: bool) -> Paste {
    if text.contains("\x1b[201~") {
        return Paste::Ask;
    }
    if bracketed {
        return Paste::Send(text.to_owned());
    }
    let body = without_last_break(text);
    let runs = body.contains(['\n', '\r']) || has_controls(body);
    if runs { Paste::Ask } else { Paste::Send(body.to_owned()) }
}

/// `text` without one line break at its end.
pub fn without_last_break(text: &str) -> &str {
    text.strip_suffix("\r\n").or_else(|| text.strip_suffix(['\n', '\r'])).unwrap_or(text)
}

/// A control character other than the tab and the line breaks.
fn has_controls(text: &str) -> bool {
    text.chars().any(|c| c.is_control() && !matches!(c, '\t' | '\n' | '\r'))
}

/// The most lines of a paste the question shows (the box scrolls), and characters of each.
const SHOWN_LINES: usize = 200;
const SHOWN_CHARS: usize = 240;

/// A pasted text as the question shows it: its lines with control characters in caret notation (`^[` for escape, `^C`, `^?` for delete: what a terminal
/// person reads at a glance), how many lines it has, and whether it holds control characters or the sequence that ends a bracketed paste.
#[derive(Debug, PartialEq, Eq)]
pub struct Shown {
    pub lines: Vec<String>,
    pub count: usize,
    pub controls: bool,
    pub ends_paste: bool,
}

pub fn shown(text: &str) -> Shown {
    let body = without_last_break(text);
    let all: Vec<&str> = body.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect();
    let picture = |c: char, out: &mut String| match c {
        '\t' => out.push(' '),
        c if (c as u32) < 0x20 => out.extend(['^', char::from(b'@' + c as u8)]),
        '\u{7f}' => out.push_str("^?"),
        c if c.is_control() => out.push_str(&format!("<U+{:04X}>", c as u32)),
        c => out.push(c),
    };
    let lines = all
        .iter()
        .take(SHOWN_LINES)
        .map(|l| {
            let mut s = String::new();
            l.chars().take(SHOWN_CHARS).for_each(|c| picture(c, &mut s));
            if l.chars().count() > SHOWN_CHARS {
                s.push('\u{2026}');
            }
            s
        })
        .collect();
    Shown { lines, count: all.len(), controls: has_controls(body), ends_paste: text.contains("\x1b[201~") }
}

/// Paths as a shell reads them, space-separated with a trailing space: bare when plain, else
/// single-quoted (`'` escaped as the shell wants it). What files dropped on a terminal are typed as.
pub fn quote_paths(paths: impl IntoIterator<Item = String>) -> String {
    let quote = |p: String| {
        if !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || "/._-+=,:@%~".contains(c)) {
            return p;
        }
        if cfg!(windows) { format!("'{}'", p.replace('\'', "''")) } else { format!("'{}'", p.replace('\'', "'\\''")) }
    };
    let mut out: String = paths.into_iter().map(quote).collect::<Vec<_>>().join(" ");
    out.push(' ');
    out
}

/// The person's paste of `text` into terminal `key` (the paste key, the menu's Paste, a middle click, files dropped on it): typed at once when the rule
/// ([`judge`]) lets it, else asked about first. With the warning off it goes whole, as it always did.
pub fn paste_text(s: &mut dyn SafetyHost, key: &str, text: &str) {
    let Some(term) = s.term(key) else { return };
    if !s.settings().terminal_paste_warning {
        return s.paste_into(key, text);
    }
    match judge(text, term.bracketed_paste()) {
        Paste::Send(text) => s.paste_into(key, &text),
        Paste::Ask => {
            s.safety_mut().paste = Some(PendingPaste { key: key.to_owned(), text: text.to_owned(), dont_ask: false });
            s.open_gate(Gate::Paste);
        }
    }
}

/// Escape, the cross, a press outside and Cancel: nothing is pasted.
pub fn paste_cancel<H: SafetyHost>(s: &mut H) {
    s.safety_mut().paste = None;
    s.cancel_gate(Gate::Paste);
}

/// Paste: the text goes to the terminal without its last line break, and a ticked "Don't ask again" turns the warning off for good.
pub fn paste_confirm(s: &mut dyn SafetyHost, tx: &mut Tx) {
    let Some(p) = s.safety_mut().paste.take() else { return };
    s.finish_gate(Gate::Paste);
    if p.dont_ask {
        s.settings_mut().terminal_paste_warning = false;
        s.settings_changed();
    }
    s.paste_into(&p.key, without_last_break(&p.text));
    s.focus_element(tx);
}

/// A link in terminal text: a terminal address peeks; anything else opens at once when it is what it says and a web one, and is asked
/// about otherwise (`links::doubt`). `shown` is the text a link the program marked (OSC 8) carries.
pub fn open_link(s: &mut dyn SafetyHost, link: LinkTarget, shown: Option<&str>) {
    match link {
        LinkTarget::Terminal(address) => {
            // The terminal already resolved the word to a live address.
            if s.is_live(&address) {
                s.peek(&address);
            }
        }
        // A path never gets here: it opens in the window's own viewer (`Rundr::open_path`), never through the system's opener, and what it shows is what it opens.
        LinkTarget::Path(_) => {}
        LinkTarget::External(target) => {
            if refuses(s, &target) {
                return;
            }
            match links::doubt(&target, shown) {
                None => links::open(&target),
                Some(doubt) => {
                    s.safety_mut().link = Some(PendingLink { target, shown: shown.map(str::to_owned), doubt, file: None });
                    s.open_gate(Gate::Link);
                }
            }
        }
    }
}

/// What a toast says when a `file:` URL could not be taken as a path.
pub const FILE_LINK: &str = "A file: link opens only a file that exists on this computer, from a terminal on this computer";

/// A target the system's opener may not be handed (`links::is_openable`, `links::is_editor`: only web, mail and editor addresses): it opens nothing, and the toast says why. A `file:` URL that got here is one the path
/// route could not take (`rundr_term::Terminal` routes the others).
fn refuses(s: &mut dyn SafetyHost, target: &Target) -> bool {
    let Target::Url(url) = target;
    if links::is_openable(url) || links::is_editor(url) {
        return false;
    }
    if links::is_file(url) {
        s.toast("Not opened", FILE_LINK, false);
    } else {
        let why = match links::scheme(url) {
            Some(scheme) if links::OPENABLE.contains(&scheme.as_str()) || links::EDITORS.contains(&scheme.as_str()) => "A link with control characters in it is not opened".to_owned(),
            Some(scheme) => format!("Links that start with {scheme}: are not opened from a terminal, only web, mail and editor addresses are"),
            None => "A link without a scheme is not opened from a terminal, only web, mail and editor addresses are".to_owned(),
        };
        s.toast("Not opened", &why, false);
    }
    true
}

/// Escape, the cross, a press outside and Cancel: nothing opens.
pub fn link_cancel<H: SafetyHost>(s: &mut H) {
    s.safety_mut().link = None;
    s.cancel_gate(Gate::Link);
}

/// Open: the link goes to the system's opener, the one way anything of a terminal opens, and the only caller of `links::open_asked` (an editor link opens nowhere else).
pub fn link_confirm(s: &mut dyn SafetyHost, tx: &mut Tx) {
    let Some(p) = s.safety_mut().link.take() else { return };
    s.finish_gate(Gate::Link);
    if !refuses(s, &p.target) {
        links::open_asked(&p.target);
    }
    s.focus_element(tx);
}


/// A box of the dialogs: a code block on the second layer, 6 pt corners.
fn block(p: &Pal, key: &'static str) -> El {
    col().key(key).w_full().padding(8.0).radius(rundr_ui::tokens::radius::SMALL).fill(p.layer2)
}

/// The question a paste that would run commands asks: what is pasted, in a box that scrolls, and why it is asked about.
pub fn paste_dialog<H: SafetyHost + 'static>(s: &H, p: &'static Pal) -> Vec<El> {
    let Some(pending) = &s.safety().paste else { return Vec::new() };
    let shown = shown(&pending.text);
    let title = if shown.count > 1 { format!("Paste {} lines into the terminal?", shown.count) } else { "Paste control characters into the terminal?".to_owned() };
    let why = if shown.ends_paste {
        "The text holds the sequence that ends a bracketed paste, so what follows it would reach the program as typed."
    } else if shown.controls {
        "The shell runs each line as a command as it reads it, and the text holds control characters, shown here as ^[ (escape), ^C and the like. The last line waits for Enter."
    } else {
        "The shell runs each line as a command as it reads it. The last line waits for Enter."
    };
    let mut preview = col().w_full().padding(8.0);
    for (i, line) in shown.lines.iter().enumerate() {
        let line = if line.is_empty() { " ".to_owned() } else { line.clone() };
        preview = preview.child(text(line).key(format!("paste-line-{i}")).font(CODE).color(p.text));
    }
    if shown.count > shown.lines.len() {
        preview = preview.child(text(format!("\u{2026} and {} more lines", shown.count - shown.lines.len())).key("paste-more").font(ty::UI).color(p.muted));
    }
    let preview = rundr_ui::scrolls::area(p, "paste-preview", rundr_ui::scrolls::Cue::List, col().w_full().max_h(220.0).radius(rundr_ui::tokens::radius::SMALL).fill(p.layer2), preview);
    let body = col().key("paste-body").w_full().gap(8.0).child(text(why).key("paste-why").font(ty::BODY).color(p.muted).wrap().w_full()).child(preview);
    let ticked = rundr_ui::checkbox::checkbox(p, "paste-dont-ask", "Don't ask again", pending.dont_ask, false).on_press(|s: &mut H| {
        if let Some(p) = &mut s.safety_mut().paste {
            p.dont_ask = !p.dont_ask;
        }
    });
    // The dialog says what is risky (control characters, the end of a bracketed paste): then the confirm is the destructive one and Cancel has the first focus; a plain paste of lines is the neutral primary.
    let spec = Spec::new("terminal-paste", title, DialogSize::Normal, paste_cancel::<H>).body(body).own_keys().lead(ticked);
    if shown.controls || shown.ends_paste {
        dialog::layer(s, p, s.window_size(), spec.destroys(("paste-cancel", "paste-confirm"), "Cancel", "Paste", |s: &mut H, tx: &mut Tx| paste_confirm(s, tx)))
    } else {
        let spec = spec.button(focusable(p, cancel(p, "paste-cancel", "Cancel", |s: &mut H| paste_cancel(s))).autofocus()).button(focusable(p, primary(p, "paste-confirm", "Paste", |s: &mut H, tx: &mut Tx| paste_confirm(s, tx))));
        dialog::layer(s, p, s.window_size(), spec)
    }
}

/// The question a link that is not what it says, or not a web one, asks: the text shown beside the full target. An editor link's says it opens in another app.
pub fn link_dialog<H: SafetyHost + 'static>(s: &H, p: &'static Pal) -> Vec<El> {
    let Some(pending) = &s.safety().link else { return Vec::new() };
    let Target::Url(target) = &pending.target;
    let target = target.clone();
    let scheme = target.split_once(':').map_or("", |(sc, _)| sc).trim().to_ascii_lowercase();
    let editor = links::is_editor(&target);
    let why = match (&pending.file, pending.doubt.text_differs, pending.doubt.odd_scheme) {
        (Some(file), _, _) if editor => format!("This link is in {file}, and what a file says is not what is on the other end. It opens in another app: a {scheme} link opens a file in your editor."),
        (None, true, _) if editor => format!("This link points to a different address than the text shown in the terminal. It opens in another app: a {scheme} link opens a file in your editor."),
        (None, false, _) if editor => format!("It opens in another app: a {scheme} link opens a file in your editor."),
        (Some(file), _, true) => format!("This link is in {file}, and what a file says is not what is on the other end. It is not a web page: it opens a {scheme} link."),
        (Some(file), _, false) => format!("This link is in {file}, and what a file says is not what is on the other end."),
        (None, true, true) => format!("This link points to a different address than the text shown in the terminal, and it is not a web page: it opens a {scheme} link."),
        (None, true, false) => "This link points to a different address than the text shown in the terminal.".to_owned(),
        (None, false, _) => format!("This is not a web page: it opens a {scheme} link with whatever program the system has for it."),
    };
    let label = |t: &str| text(t.to_owned()).font(ty::SECTION).color(p.muted);
    let mut body = col().key("link-body").w_full().gap(8.0).child(text(why).key("link-why").font(ty::BODY).color(p.muted).wrap().w_full());
    if let Some(shown) = &pending.shown {
        body = body
            .child(label("The terminal shows").key("link-shown-label"))
            .child(block(p, "link-shown-box").child(text(shown.clone()).key("link-shown").font(CODE).color(p.text).wrap().w_full().selectable(true)));
    }
    body = body.child(label("It opens").key("link-target-label")).child(block(p, "link-target-box").child(text(target).key("link-target").font(CODE).color(p.text).wrap().w_full().selectable(true)));
    let title = if editor { "Open in another app?" } else { "Open link?" };
    // A link that is not what it says, or not a web page, is the risky one: its confirm is the destructive button.
    let spec = Spec::new("terminal-link", title, DialogSize::Normal, link_cancel::<H>).body(body).own_keys();
    if pending.doubt.text_differs || (pending.doubt.odd_scheme && !editor) {
        dialog::layer(s, p, s.window_size(), spec.destroys(("link-cancel", "link-confirm"), "Cancel", "Open", |s: &mut H, tx: &mut Tx| link_confirm(s, tx)))
    } else {
        let spec = spec.button(focusable(p, cancel(p, "link-cancel", "Cancel", |s: &mut H| link_cancel(s))).autofocus()).button(focusable(p, primary(p, "link-confirm", "Open", |s: &mut H, tx: &mut Tx| link_confirm(s, tx))));
        dialog::layer(s, p, s.window_size(), spec)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(not(windows))]
    fn dropped_paths_are_typed_as_the_shell_reads_them() {
        let q = |v: &[&str]| quote_paths(v.iter().map(|s| s.to_string()));
        assert_eq!(q(&["/tmp/shot.png"]), "/tmp/shot.png ");
        assert_eq!(q(&["/tmp/my shot.png", "/a/b"]), "'/tmp/my shot.png' /a/b ");
        assert_eq!(q(&["/tmp/it's.png"]), "'/tmp/it'\\''s.png' ");
        assert_eq!(q(&[""]), "'' ");
    }

    fn ask(text: &str, bracketed: bool) -> bool {
        matches!(judge(text, bracketed), Paste::Ask)
    }

    fn sent(text: &str, bracketed: bool) -> String {
        match judge(text, bracketed) {
            Paste::Send(t) => t,
            Paste::Ask => panic!("{text:?} asks"),
        }
    }

    /// The rule as a table: what each paste does without bracketed paste, and with it.
    #[test]
    fn the_paste_rule_table() {
        // One line: as it is, either way.
        assert_eq!(sent("ls -la", false), "ls -la");
        assert_eq!(sent("ls -la", true), "ls -la");
        assert_eq!(sent("a\tb", false), "a\tb", "a tab is not a control character here");
        // One line and its break: the break stays out of a shell's paste (it waits for Enter); a bracketed program gets the text whole.
        assert_eq!(sent("ls\n", false), "ls");
        assert_eq!(sent("ls\r\n", false), "ls");
        assert_eq!(sent("ls\r", false), "ls");
        assert_eq!(sent("ls\n", true), "ls\n");
        // Several lines (LF, CRLF, a bare CR): asks without bracketed paste, sent whole with it.
        for text in ["a\nb", "a\r\nb", "a\rb", "a\nb\n", "\n\n"] {
            assert!(ask(text, false), "{text:?}");
            assert_eq!(sent(text, true), text, "{text:?}");
        }
        // Control characters (ESC, ^C, DEL, NUL, a C1) ask a program that has no bracketed paste, and pass one that has.
        for text in ["\x1b[31mred", "a\x03b", "x\x7f", "a\0b", "a\u{9b}b"] {
            assert!(ask(text, false), "{text:?}");
            assert_eq!(sent(text, true), text, "{text:?}");
        }
        // The sequence that ends a bracketed paste asks in both: it would end the paste early.
        for bracketed in [false, true] {
            assert!(ask("echo hi\x1b[201~ rm -rf ~", bracketed));
            assert!(ask("\x1b[201~", bracketed));
        }
        // A very long single line is still one line.
        let long = "x".repeat(200_000);
        assert_eq!(sent(&long, false), long);
        // A long script asks, whatever its size.
        assert!(ask(&"echo x\n".repeat(50_000), false));
        assert_eq!(sent("", false), "");
    }

    #[test]
    fn the_question_shows_control_characters_in_caret_notation_and_caps_what_it_lists() {
        let s = shown("echo hi\x1b[31m\r\nsecond\tline\x7f\r\nthird\x03\n");
        assert_eq!(s.lines, ["echo hi^[[31m", "second line^?", "third^C"], "the break at the end is not a line");
        assert_eq!((s.count, s.controls, s.ends_paste), (3, true, false));
        let s = shown(&"x\n".repeat(500));
        assert_eq!((s.lines.len(), s.count), (SHOWN_LINES, 500));
        let s = shown(&"y".repeat(1000));
        assert_eq!(s.lines[0].chars().count(), SHOWN_CHARS + 1, "a long line is cut with an ellipsis");
        assert!(shown("a\x1b[201~b").ends_paste);
        assert!(!shown("plain\nlines").controls);
    }
}
