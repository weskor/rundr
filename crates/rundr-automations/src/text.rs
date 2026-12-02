//! Cleaning text that is not ours before it reaches an agent's terminal or a prompt. Everything a forge says (job names, logins, titles, comment bodies, log text) is
//! untrusted: [`clean`] makes it one line of plain text, [`clean_block`] keeps its line breaks for a log tail. Neither ever returns an escape sequence, a control character or
//! an invisible formatting character (bidirectional overrides, zero-width marks, the line and paragraph separators), and both cut what is too long.
//!
//! Moved here from the app's `requests::tell`, which re-exports [`clean`], [`MESSAGE_MAX`] and [`NAME_MAX`].

/// The longest one-line message is, in characters.
pub const MESSAGE_MAX: usize = 300;
/// The longest a job's name, a stage's name and a login are, in characters.
pub const NAME_MAX: usize = 40;

fn is_format(c: char) -> bool {
    matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{206F}' | '\u{FEFF}' | '\u{061C}' | '\u{180E}')
}

/// Skips what follows an ESC: a control sequence (`[` … a final byte), a string (`]`, `P`, `X`, `^`, `_` … BEL or ST), or an intermediate run and one final character.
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

/// `raw` as one line of plain text: escape sequences gone (ANSI CSI, OSC and the rest, the C1 forms too), every control character gone, every kind of line break and tab
/// one space, invisible formatting characters gone, runs of spaces one, and at most `max` characters (the last an ellipsis where it was cut).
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
    cut(one, max)
}

fn cut(text: String, max: usize) -> String {
    if text.chars().count() <= max {
        return text;
    }
    let mut cut: String = text.chars().take(max.saturating_sub(1)).collect();
    cut.truncate(cut.trim_end().len());
    cut.push('\u{2026}');
    cut
}

/// `raw` as plain text with its line breaks kept (`\n`): what [`clean`] takes out, tabs become spaces, every kind of line break is `\n`, and at most `max` characters
/// are kept **from the end** when `keep_end` (a log's tail) or from the start, with an ellipsis where it was cut.
pub fn clean_block(raw: &str, max: usize, keep_end: bool) -> String {
    let mut out = String::with_capacity(raw.len().min(max * 4 + 64));
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => skip_escape(&mut chars),
            '\u{9b}' => skip_csi(&mut chars),
            '\u{90}' | '\u{98}' | '\u{9d}' | '\u{9e}' | '\u{9f}' => skip_string(&mut chars),
            '\r' => {
                if chars.peek() != Some(&'\n') {
                    out.push('\n');
                }
            }
            '\n' | '\u{2028}' | '\u{2029}' | '\u{85}' | '\u{0b}' | '\u{0c}' => out.push('\n'),
            '\t' => out.push(' '),
            c if c.is_control() || is_format(c) => {}
            c => out.push(c),
        }
    }
    let lines: Vec<&str> = out.lines().map(str::trim_end).collect();
    let joined = lines.join("\n");
    let joined = joined.trim_matches('\n').to_owned();
    let n = joined.chars().count();
    if n <= max {
        return joined;
    }
    if keep_end {
        let tail: String = joined.chars().skip(n - max.saturating_sub(1)).collect();
        format!("\u{2026}{tail}")
    } else {
        cut(joined, max)
    }
}

/// `value` with every string (keys too) cleaned to at most `max` characters, recursively; a list or object is cut to `items` entries. What a script and the data block of a
/// prompt are given of an event.
pub fn clean_value(value: &serde_json::Value, max: usize, items: usize) -> serde_json::Value {
    use serde_json::Value;
    match value {
        Value::String(s) => Value::String(clean(s, max)),
        Value::Array(a) => Value::Array(a.iter().take(items).map(|v| clean_value(v, max, items)).collect()),
        Value::Object(o) => Value::Object(o.iter().take(items * 2).map(|(k, v)| (clean(k, NAME_MAX), clean_value(v, max, items))).collect()),
        other => other.clone(),
    }
}

/// `value` as compact JSON with the keys of every object in order, whatever the build's `serde_json` does (a prompt and a script see the same bytes for the same data).
pub fn canonical(value: &serde_json::Value) -> String {
    use serde_json::Value;
    match value {
        Value::Object(o) => {
            let mut keys: Vec<&String> = o.keys().collect();
            keys.sort();
            let parts: Vec<String> = keys.into_iter().map(|k| format!("{}:{}", serde_json::to_string(k).unwrap_or_default(), canonical(&o[k]))).collect();
            format!("{{{}}}", parts.join(","))
        }
        Value::Array(a) => format!("[{}]", a.iter().map(canonical).collect::<Vec<_>>().join(",")),
        other => other.to_string(),
    }
}
