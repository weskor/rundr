//! The arguments a source file passes to a command by name, read from its text: `run("space.close", json!({ "id": id, "confirmed": true }))`, `run_as(..)`, `confirm(.., "cmd", json!({..}))` and an
//! overlay's `command: "cmd".into(), args: json!({..})`. A command refuses an argument it does not declare (`commands::validate_args`), so a call that passes one is a button that fails with a toast
//! and does nothing; the window's test walks every source file with [`calls`] and holds each key against the command's own list. Only a literal command name followed by a literal object is read: an
//! object that is built first, a key that is computed, a name that is formatted are not.

/// One call that names a command and passes it an object with literal keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    /// The line the object starts on (1-based).
    pub line: usize,
    /// The command's name as written (it may be no command: the caller checks it against its table).
    pub command: String,
    /// The object's keys, in order.
    pub keys: Vec<String>,
}

/// The end of the string literal that starts at `from` (the opening quote), as the index after its closing quote.
fn string_end(text: &str, from: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut at = from + 1;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 2,
            b'"' => return Some(at + 1),
            _ => at += 1,
        }
    }
    None
}

/// The keys at the top level of the object whose `{` is at `open`, and the index after its `}`.
fn object(text: &str, open: usize) -> Option<(Vec<String>, usize)> {
    let bytes = text.as_bytes();
    let (mut at, mut depth, mut keys) = (open, 0_usize, Vec::new());
    while at < bytes.len() {
        match bytes[at] {
            b'"' => {
                let end = string_end(text, at)?;
                let after = text[end..].trim_start();
                if depth == 1 && after.starts_with(':') && !after.starts_with("::") {
                    keys.push(text[at + 1..end - 1].to_owned());
                }
                at = end;
                continue;
            }
            b'{' | b'[' | b'(' => depth += 1,
            b'}' | b']' | b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some((keys, at + 1));
                }
            }
            _ => {}
        }
        at += 1;
    }
    None
}

/// The top-level arguments of the call whose `(` is at `open`, as the text of each.
fn arguments(text: &str, open: usize) -> Option<Vec<&str>> {
    let bytes = text.as_bytes();
    let (mut at, mut depth, mut start, mut out) = (open, 0_usize, open + 1, Vec::new());
    while at < bytes.len() {
        match bytes[at] {
            b'"' => {
                at = string_end(text, at)?;
                continue;
            }
            b'{' | b'[' | b'(' => depth += 1,
            b'}' | b']' | b')' => {
                depth -= 1;
                if depth == 0 {
                    out.push(&text[start..at]);
                    return Some(out);
                }
            }
            b',' if depth == 1 => {
                out.push(&text[start..at]);
                start = at + 1;
            }
            _ => {}
        }
        at += 1;
    }
    None
}

/// `"name"` or `"name".into()` as the name.
fn literal(argument: &str) -> Option<&str> {
    let argument = argument.trim();
    let argument = argument.strip_suffix(".into()").unwrap_or(argument);
    let inner = argument.strip_prefix('"')?.strip_suffix('"')?;
    (!inner.contains('"')).then_some(inner)
}

/// The keys of an argument that is `json!({..})` or `serde_json::json!({..})` with an object in it.
fn json_keys(argument: &str) -> Option<Vec<String>> {
    let argument = argument.trim();
    let rest = argument.strip_prefix("serde_json::").unwrap_or(argument).strip_prefix("json!(")?;
    let open = rest.find(|c: char| !c.is_whitespace()).filter(|i| rest.as_bytes()[*i] == b'{')?;
    object(rest, open).map(|(keys, _)| keys)
}

/// What a call named `head` takes: where its command's name is among its arguments (the object follows it).
const HEADS: [(&str, usize); 3] = [("run", 0), ("run_as", 0), ("confirm", 3)];

/// Every call in `source` that names a command and passes it a `json!({..})` object: `run("name", json!({..}))`, `run_as("name", json!({..}), ..)`, `confirm(title, detail, action, "name", json!({..}))`
/// and an overlay's `command: "name".into(), args: json!({..})`. A call whose line says `undeclared on purpose` is a test of the refusal itself and is left out.
pub fn calls(source: &str) -> Vec<Call> {
    let mut out = Vec::new();
    let line_of = |at: usize| source[..at].matches('\n').count() + 1;
    let mut add = |command: &str, argument: &str, at: usize| {
        if let Some(keys) = json_keys(argument) {
            let line = line_of(at);
            if !source.lines().nth(line - 1).is_some_and(|l| l.contains("undeclared on purpose")) {
                out.push(Call { line, command: command.to_owned(), keys });
            }
        }
    };
    for (head, at_name) in HEADS {
        let call = format!("{head}(");
        let mut from = 0;
        while let Some(found) = source[from..].find(&call) {
            let at = from + found;
            from = at + call.len();
            if source[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_') {
                continue;
            }
            let Some(args) = arguments(source, at + head.len()) else { continue };
            if let (Some(name), Some(object)) = (args.get(at_name).and_then(|a| literal(a)), args.get(at_name + 1)) {
                add(name, object, at);
            }
        }
    }
    // `command: "name".into(), args: json!({..})`.
    let mut from = 0;
    while let Some(found) = source[from..].find("command:") {
        let at = from + found;
        from = at + "command:".len();
        let rest = &source[from..];
        let Some(comma) = rest.find(',') else { continue };
        let (Some(name), Some(tail)) = (literal(&rest[..comma]), rest[comma + 1..].trim_start().strip_prefix("args:")) else { continue };
        add(name, tail, at);
    }
    out.sort_by_key(|c| c.line);
    out
}

fn rust_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() && path.file_name().is_none_or(|n| n != "target") {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// How many calls in every `.rs` file under `dirs` (below `base`) name a command that `declared` knows (it gives the command's argument names), and the ones that pass an argument it does not declare,
/// each as `file:line: command is passed key (it declares: ..)`.
pub fn undeclared(base: &std::path::Path, dirs: &[&str], declared: impl Fn(&str) -> Option<Vec<&'static str>>) -> (usize, Vec<String>) {
    let mut files = Vec::new();
    for dir in dirs {
        rust_files(&base.join(dir), &mut files);
    }
    let (mut checked, mut wrong) = (0, Vec::new());
    for file in files {
        let Ok(source) = std::fs::read_to_string(&file) else { continue };
        for call in calls(&source) {
            let Some(names) = declared(&call.command) else { continue };
            checked += 1;
            for key in call.keys.iter().filter(|k| !names.contains(&k.as_str())) {
                wrong.push(format!("{}:{}: {} is passed `{key}`, which it does not declare (it declares: {})", file.strip_prefix(base).unwrap_or(&file).display(), call.line, call.command, names.join(", ")));
            }
        }
    }
    (checked, wrong)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_literal_name_followed_by_a_literal_object_is_read_in_every_form_the_window_uses() {
        let source = r#"
            s.run("space.close", json!({ "id": id, "confirmed": true }), tx);
            self.confirm("Reset?", "detail", "Reset", "app.reset", json!({ "confirmed": true }));
            s.run_as("a.b", serde_json::json!({ "x": { "nested": 1 }, "y": [1, "z": 2] }), false, tx);
            Overlay::Confirm { title: "t".into(), command: "tab.close".into(), args: json!({ "id": "t1", "confirmed": true }) };
            s.run("no.args", json!({}));
            core.call("terminal.keep", json!({ "terminal": a, "keep": true }));
            s.run_as("tab.new", json!({ "nam": "x" }), false, tx); // undeclared on purpose
            s.run(name, json!({ "computed": 1 }));
            s.run("not.an.object", json!(args));
            let _ = map.insert("key", json!({ "not": "a command call" }));
        "#;
        let seen: Vec<(String, Vec<String>)> = calls(source).into_iter().map(|c| (c.command, c.keys)).collect();
        let names = |keys: &[&str]| keys.iter().map(|k| (*k).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            seen,
            [
                ("space.close".to_owned(), names(&["id", "confirmed"])),
                ("app.reset".to_owned(), names(&["confirmed"])),
                ("a.b".to_owned(), names(&["x", "y"])),
                ("tab.close".to_owned(), names(&["id", "confirmed"])),
                ("no.args".to_owned(), Vec::new()),
            ]
        );
    }

    #[test]
    fn a_string_that_holds_braces_or_colons_does_not_end_an_object_or_make_a_key() {
        let source = r#"s.run("x.y", json!({ "a": "}{", "b": "has: colon", "c::d": 1 }));"#;
        let found = calls(source);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].keys, ["a", "b", "c::d"]);
    }
}
