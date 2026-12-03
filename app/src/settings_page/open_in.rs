//! Settings › Terminal › Open in: the editor "Open in" uses (the first one found, one of the editors installed, or your own command), your own command with
//! `{path}` and `{line}` (it says at once what is wrong with it), and a line saying what a file at a line would run, so nothing is a surprise.

use super::rows::{CONTROL_W, line, note};
use super::{Entry, Section, always};
use crate::open_in::{self, Choice, Platform, Target};
use crate::state::Rundr;
use rune::{El, KeyEvent, Tx, row, text};
use rune_kit::{Combobox, ComboboxOption, Kit, TextInput};

pub const ENTRIES: &[Entry] = &[
    Entry {
        key: "open-in",
        section: Section::Terminal,
        group: "Open in",
        title: "Open in",
        detail: "The editor a folder or a file opens in from a space, a terminal, a tab and the Changes view",
        fields: &["open_in"],
        find: "editor vscode vs code cursor zed sublime file manager folder reveal",
        shown: always,
        build: editor,
    },
    Entry {
        key: "open-in-custom",
        section: Section::Terminal,
        group: "Open in",
        title: "Custom command",
        detail: "Your own: the words are split at blanks (a quote groups them), {path} is the file or folder and {line} its line. No shell runs it",
        fields: &["open_in_custom"],
        find: "editor command program argument",
        shown: always,
        build: custom,
    },
];

/// The options of the chooser: Auto (with what it would pick), every editor that is installed, your own command; and the id of the current choice. An editor that
/// is chosen and not installed (any more) is listed as such, and kept.
pub fn options(saved: &str, found: &[open_in::Found]) -> (Vec<ComboboxOption>, String) {
    let first = found.iter().find_map(|f| open_in::app(f.id));
    let mut auto = ComboboxOption::new(open_in::AUTO, "Auto");
    auto.detail = first.map_or("no editor was found".to_owned(), |a| format!("{}, the first one found", a.label));
    let mut options = vec![auto];
    for f in found {
        if let Some(app) = open_in::app(f.id) {
            let mut o = ComboboxOption::new(app.id, app.label);
            o.detail = match &f.how {
                open_in::How::Program(path) => path.to_string_lossy().into_owned(),
                open_in::How::Bundle(_) => "app".to_owned(),
            };
            options.push(o);
        }
    }
    options.push(ComboboxOption::new(open_in::CUSTOM, "Custom command"));
    if saved != open_in::AUTO && saved != open_in::CUSTOM && !found.iter().any(|f| f.id == saved) {
        let label = open_in::app(saved).map_or(saved, |a| a.label);
        let mut gone = ComboboxOption::new(saved, format!("{label} (not installed)"));
        gone.disabled = true;
        options.push(gone);
    }
    (options, saved.to_owned())
}

/// A command as it reads in a shell, for the line that says what will run: an argument with a blank in it is quoted.
pub fn shown(program: &str, args: &[String]) -> String {
    std::iter::once(program).chain(args.iter().map(String::as_str)).map(|w| if w.is_empty() || w.contains(char::is_whitespace) { format!("\"{w}\"") } else { w.to_owned() }).collect::<Vec<_>>().join(" ")
}

/// What a file at a line would run with the settings as they are (who runs it, in words, and the command), or why it would not.
pub fn runs(s: &Rundr) -> Result<(String, String), String> {
    let found = open_in::installed(s);
    let target = Target::File { path: "/path/to/file".to_owned(), line: Some(42) };
    let choice = open_in::preferred(&s.settings.open_in, &s.settings.open_in_custom, &found);
    if choice == Choice::Files {
        return Err("No editor was found, so Open in shows the folder in the file manager. Choose an editor above or write your own command".to_owned());
    }
    let launch = open_in::plan(choice, &target, &found, &s.settings.open_in_custom, Platform::current())?;
    let who = if choice == Choice::Custom { "with your command".to_owned() } else { format!("in {}", launch.name) };
    Ok((who, shown(&launch.program, &launch.args)))
}

fn editor(s: &Rundr, k: &Kit, layer: &mut Vec<El>) -> Vec<El> {
    let found = open_in::installed(s);
    let (options, current) = options(&s.settings.open_in, &found);
    let chooser = Combobox::new("open-in-box", &s.page.open_in_box, &options, |s: &mut Rundr| &mut s.page.open_in_box)
        .label("Open in")
        .current(Some(&current))
        .search_placeholder("Search editors")
        .empty_message("No editor matches")
        .width(CONTROL_W)
        .on_choose(|s: &mut Rundr, id: &str, _tx: &mut Tx| {
            s.settings.open_in = id.to_owned();
            s.settings_changed();
        })
        .build(k, layer);
    // The chooser's own element is the popover's anchor (`open-in-box-trigger`): it keeps its key, and the row's key is on a wrapper.
    let first = line(k, "open-in", "Open in", "The editor a folder or a file opens in from a space, a terminal, a tab and the Changes view", row().key("open-in-chooser").child(chooser));
    let words = match runs(s) {
        Ok((who, command)) => format!("A file at a line opens {who} as: {command}"),
        Err(why) => why,
    };
    let said = note("open-in-runs", text(words).key("open-in-runs-text").font(k.ty.text_xsmall).color(k.c.text_muted).wrap().grow(1.0).shrink().min_w(0.0));
    vec![first, said]
}

fn custom(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let field = TextInput::new(&s.page.open_in_custom)
        .placeholder("my-editor --open {path}:{line}")
        .label("Custom command")
        .width(Some(CONTROL_W))
        .on_edit(|s: &mut Rundr| &mut s.page.open_in_custom)
        .on_key(|_: &mut Rundr, _: &KeyEvent, _: &mut Tx| false)
        .on_change(|s: &mut Rundr, _tx: &mut Tx| {
            s.settings.open_in_custom = s.page.open_in_custom.text.trim().to_owned();
            s.settings_changed();
        })
        .build(k)
        .key("open-in-custom-input");
    let mut rows = vec![line(k, "open-in-custom", "Custom command", "Your own: the words are split at blanks (a quote groups them), {path} is the file or folder and {line} its line. No shell runs it", field)];
    // What is wrong with it, as it is typed; what it would run while it is not the one chosen (the chosen one's is said above). Nothing of a field that is empty and not chosen.
    let typed = s.page.open_in_custom.text.trim();
    let chosen = s.settings.open_in == open_in::CUSTOM;
    if !typed.is_empty() || chosen {
        let said = match open_in::custom_argv(typed, &Target::File { path: "/path/to/file".to_owned(), line: Some(42) }) {
            Ok((program, args)) if !chosen => Some((format!("When Custom command is chosen above it runs: {}", shown(&program, &args)), k.c.text_muted)),
            Ok(_) => None,
            Err(why) => Some((format!("{why}{}", if chosen { ". Until it is fixed Open in uses the first editor found" } else { "" }), crate::theme::status(k.dark).blocked)),
        };
        if let Some((words, ink)) = said {
            rows.push(note("open-in-custom-said", text(words).key("open-in-custom-said-text").font(k.ty.text_xsmall).color(ink).wrap().grow(1.0).shrink().min_w(0.0)));
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chooser_lists_auto_with_what_it_picks_every_editor_found_and_your_own_command() {
        let (options, current) = options("zed", &open_in::fixed(["cursor", "zed"]));
        assert_eq!(options.iter().map(|o| o.label.as_str()).collect::<Vec<_>>(), ["Auto", "Cursor", "Zed", "Custom command"]);
        assert_eq!(options[0].detail, "Cursor, the first one found");
        assert_eq!((options[1].detail.as_str(), current.as_str()), ("/usr/bin/cursor", "zed"));
        assert_eq!(options.iter().map(|o| o.id.as_str()).collect::<Vec<_>>(), ["auto", "cursor", "zed", "custom"]);
        assert_eq!(super::options("auto", &[]).0[0].detail, "no editor was found");
    }

    #[test]
    fn an_editor_that_is_chosen_and_not_installed_any_more_stays_in_the_chooser_and_says_so() {
        let (options, current) = options("sublime-text", &open_in::fixed(["zed"]));
        let gone = options.last().unwrap();
        assert_eq!((gone.label.as_str(), gone.disabled, gone.id.as_str(), current.as_str()), ("Sublime Text (not installed)", true, "sublime-text", "sublime-text"));
        assert!(super::options("custom", &[]).0.iter().all(|o| !o.disabled), "your own command is never listed as gone");
    }

    #[test]
    fn a_command_is_shown_as_a_shell_would_need_it_written_with_blanks_quoted() {
        assert_eq!(shown("zed", &["--new".to_owned(), "/my dir/a.rs:3".to_owned()]), "zed --new \"/my dir/a.rs:3\"");
        assert_eq!(shown("/usr/bin/code", &["--".to_owned(), "/w/a".to_owned(), String::new()]), "/usr/bin/code -- /w/a \"\"");
    }
}
