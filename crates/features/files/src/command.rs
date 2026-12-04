//! The `files.*` commands, and what the pane does with a link: a Markdown link in a file, and a link that leaves the folder.

use super::kind::Mode;
use super::safe::Refusal;
use crate::*;
use rune::{TextEdit, Tx};
use serde_json::{Value, json};
use std::path::{Component, Path};

fn arg<'a>(a: &'a Value, name: &str) -> Option<&'a str> {
    a.get(name).and_then(Value::as_str).filter(|s| !s.is_empty())
}

fn flag(a: &Value, name: &str) -> bool {
    match a.get(name) {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => s == "true",
        _ => false,
    }
}

fn number(a: &Value, name: &str) -> Option<u32> {
    match a.get(name)? {
        Value::Number(n) => n.as_u64().and_then(|n| u32::try_from(n).ok()),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// `target`, a link's path (no scheme), resolved against the folder of the file `from`: a path relative to the space's folder, or `None` for one that leaves it.
pub fn resolve_link(from: &str, target: &str) -> Option<String> {
    let target = target.split(['#', '?']).next().unwrap_or_default();
    let decoded = percent_decode(target);
    let mut parts: Vec<String> = if decoded.starts_with('/') { Vec::new() } else { from.rsplit_once('/').map(|(dir, _)| dir.split('/').map(str::to_owned).collect()).unwrap_or_default() };
    for component in Path::new(&decoded).components() {
        match component {
            Component::Normal(name) => parts.push(name.to_string_lossy().into_owned()),
            Component::ParentDir => {
                parts.pop()?;
            }
            Component::CurDir | Component::RootDir => {}
            Component::Prefix(_) => return None,
        }
    }
    let joined = parts.join("/");
    (!joined.is_empty()).then_some(joined)
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(hex) = text.get(i + 1..i + 3)
            && let Ok(b) = u8::from_str_radix(hex, 16)
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn files_space(s: &dyn FilesHost) -> Result<String, String> {
    files_front(s).map(str::to_owned).ok_or_else(|| "no Files pane is shown".to_owned())
}

/// Runs a `files.*` command (see `commands::COMMANDS`).
pub fn files_command(s: &mut dyn FilesHost, name: &str, a: &Value, tx: &mut Tx) -> Result<(), String> {
    match name {
        "files.open" => {
            let space = arg(a, "space").map(str::to_owned);
            open_files(s, space, tx)?;
            let Some(path) = arg(a, "path") else { return Ok(()) };
            let id = files_space(s)?;
            let line = number(a, "line");
            if Path::new(path).is_absolute() {
                // `rel`: where a terminal's link was found under the folder by its worker (null: outside it).
                let known = match a.get("rel") {
                    Some(Value::String(rel)) => Some(Some(rel.clone())),
                    Some(Value::Null) => Some(None),
                    _ => None,
                };
                return files_open_abs(s, &id, Path::new(path), known, line, flag(a, "dir"), flag(a, "confirmed"), tx);
            }
            files_open_path(s, &id, path, line, false, flag(a, "confirmed"), tx)
        }
        "files.close" => {
            close_files(s, tx);
            Ok(())
        }
        _ => files_command_in_front(s, name, a, tx),
    }
}

pub fn files_command_in_front(s: &mut dyn FilesHost, name: &str, a: &Value, tx: &mut Tx) -> Result<(), String> {
    let space = files_space(s)?;
    let shown = s.files().panes.get(&space).and_then(|p| p.tabs.shown()).map(|t| t.path.clone());
    let (ignored, hidden) = (s.settings().files_show_ignored, s.settings().files_show_hidden);
    match name {
        "files.jump" => files_jump_open(s, &space, tx),
        "files.reload" => {
            let path = shown.ok_or("no file is open")?;
            files_reload(s, &space, &path, tx);
        }
        "files.refresh" => {
            let now = tx.clock();
            files_refresh_now(s, &space, now, tx);
        }
        "files.reopen" => files_reopen(s, &space, tx),
        "files.close_tab" => {
            let path = arg(a, "path").map(str::to_owned).or(shown).ok_or("no file is open")?;
            files_close_tab(s, &space, &path, tx);
        }
        "files.close_others" => {
            let path = arg(a, "path").map(str::to_owned).or(shown).ok_or("no file is open")?;
            files_close_others(s, &space, &path, tx);
        }
        "files.preview" => match arg(a, "mode") {
            Some("source") => files_set_mode(s, &space, Mode::Source, tx),
            Some("preview") => files_set_mode(s, &space, Mode::Preview, tx),
            Some(other) => return Err(format!("files.preview: mode is \"source\" or \"preview\", not {other:?}")),
            None => files_toggle_mode(s, tx)?,
        },
        "files.wrap" => files_toggle_wrap(s, &space, tx),
        "files.ignored" => files_set_shown(s, &space, Some(!ignored), None, tx),
        "files.hidden" => files_set_shown(s, &space, None, Some(!hidden), tx),
        "files.open_all_folders" => files_expand_all(s, &space, tx),
        "files.close_all_folders" => files_collapse_all(s, &space, tx),
        "files.copy_path" => {
            let path = shown.ok_or("no file is open")?;
            files_copy_path(s, &space, &path, flag(a, "line"), tx);
        }
        "files.goto" => match number(a, "line") {
            Some(line) => {
                if let Some(pane) = s.files_mut().panes.get_mut(&space) {
                    pane.goto = TextEdit::new(line.to_string());
                }
                files_goto_go(s, &space, tx);
            }
            None => files_goto_open(s, &space, tx),
        },
        "files.find" => files_find_open(s, &space, tx),
        "files.focus" => files_toggle_focus(s, &space, tx),
        other => return Err(format!("unknown command {other:?}")),
    }
    Ok(())
}

/// A link of a file the pane shows (Markdown): a path of the folder opens in the pane, a web or mail address is asked about first, anything else is refused.
pub fn files_md_link(s: &mut dyn FilesHost, space: &str, from: &str, url: &str, tx: &mut Tx) {
    let url = url.trim();
    if url.is_empty() || url.starts_with('#') {
        return;
    }
    let scheme = url.split_once(':').filter(|(s, _)| s.len() > 1 && s.starts_with(|c: char| c.is_ascii_alphabetic()) && s.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))).map(|(s, _)| s.to_ascii_lowercase());
    match scheme.as_deref() {
        Some("http" | "https" | "mailto") => files_confirm_link(s, from, url),
        Some(other) => s.toast("Link", &format!("Links that start with {other}: are not opened from a file."), false),
        None => match resolve_link(from, url) {
            None => s.toast("Link", &Refusal::Escapes.words(), false),
            Some(rel) => {
                let line = url.split_once("#L").and_then(|(_, n)| n.split(['-', 'C']).next()).and_then(|n| n.parse::<u32>().ok());
                let is_dir = s.files().panes.get(space).is_some_and(|p| p.root.join(&rel).is_dir());
                if is_dir {
                    drop(files_show_dir(s, space, &rel, tx));
                } else if let Err(why) = files_open_path(s, space, &rel, line, false, false, tx) {
                    s.toast("Link", &why, false);
                }
            }
        },
    }
}

/// The folder `rel` of the space's folder, open and selected in the tree (the pane opens if it is not).
pub fn files_show_dir(s: &mut dyn FilesHost, space: &str, rel: &str, tx: &mut Tx) -> Result<(), String> {
    open_files(s, Some(space.to_owned()), tx)?;
    let Some(pane) = s.files_mut().panes.get_mut(space) else { return Err("the Files pane did not open".to_owned()) };
    let need = pane.tree.reveal(rel);
    for dir in need.iter().map(String::as_str).chain([rel]) {
        files_ensure_dir(s, space, dir, tx);
    }
    if let Some(pane) = s.files_mut().panes.get_mut(space) {
        pane.tree.set_open(rel, true);
        pane.tree.model.select(rel);
    }
    Ok(())
}

/// A web or mail address in a file: the link dialog asks before it opens (a file's words are not the person's), whatever the address.
pub fn files_confirm_link(s: &mut dyn FilesHost, from: &str, url: &str) {
    let scheme = url.split_once(':').map_or("", |(s, _)| s);
    let odd_scheme = !["http", "https"].iter().any(|ok| scheme.eq_ignore_ascii_case(ok));
    s.confirm_link(url, from, odd_scheme);
}

/// A path of the pane is a link that leaves the folder: nothing of it is read before the person says so.
pub fn files_ask_outside(s: &mut dyn FilesHost, space: &str, path: &str, real: &Path, line: Option<u32>) {
    let detail = if Path::new(path) == real {
        format!("{} is outside this space\u{2019}s folder. Opening it shows that file here.", rundr_settings::shown(real))
    } else {
        format!("{path} is a link to {}, which is outside this space\u{2019}s folder. Opening it shows that file here.", rundr_settings::shown(real))
    };
    s.confirm("Open a file outside the folder?", detail, "Open", "files.open", json!({ "space": space, "path": path, "line": line, "confirmed": true }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_is_resolved_against_the_folder_of_its_file_and_never_leaves_the_folder() {
        assert_eq!(resolve_link("docs/a.md", "b.md").as_deref(), Some("docs/b.md"));
        assert_eq!(resolve_link("docs/a.md", "../src/main.rs#L3").as_deref(), Some("src/main.rs"));
        assert_eq!(resolve_link("docs/a.md", "/README.md").as_deref(), Some("README.md"));
        assert_eq!(resolve_link("README.md", "./img/a%20b.png?raw=1").as_deref(), Some("img/a b.png"));
        assert_eq!(resolve_link("a.md", "../outside"), None, "up past the folder");
        assert_eq!(resolve_link("docs/a.md", "../../x"), None);
        assert_eq!(resolve_link("a.md", ""), None);
        assert!(crate::safe::plain("img/a b.png"));
    }
}
