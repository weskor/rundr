//! The checks between the model's answer and a walkthrough on disk. Pure. The answer is parsed field by field;
//! nothing from it is trusted until it has been matched against the diff:
//!
//! 1. 3 to 6 steps, 2 to 12 nodes, unique node ids, known kinds, non-empty title, summary and narration, narration
//!    of 12 to 120 words;
//! 2. every excerpt names an existing hunk that was shown in the prompt;
//! 3. every excerpt is 1 to 40 marked lines equal to one contiguous run of that hunk, in order, marker and text (a
//!    trailing `\r` aside);
//! 4. no excerpt is blank-only;
//! 5. every node a step or an edge names exists, and every step edge is a top-level edge.
//! 6. a step's optional `look` is an object with a `reason` of 10 to 200 characters, and at most half of the steps
//!    (rounded up) carry one;
//! 7. the optional `rest` is 0 to 6 groups, each with a title, a note and files; every file is a changed file of the
//!    diff and goes in one group only. (A file placed nowhere is not a failure: the generator completes the list, see
//!    [`super::rest`].)
//! 8. a step has 1 to 4 `excerpts` (or, as before, the one `hunk` and `excerpt` of the step itself), and two of them
//!    do not overlap in one hunk;
//! 9. an excerpt's optional `caption` is at most 120 characters;
//! 10. an excerpt has 0 to 4 `notes`, each with a `title` of at most 60 characters and a `body` of at most 280;
//! 11. a note's `line` is a whole number inside its excerpt (counted from 0);
//! 12. a `look`'s optional `kind` is one of tradeoff, contract, product, risk, accessibility;
//! 13. a step's optional `also` is 0 to 8 objects `{ path, note }`, each path a changed file of the diff, each note at
//!     most 120 characters;
//! 14. a step's optional `questions` is 0 to 3 texts of at most 160 characters.
//!
//! Every failed rule adds one reason that names the step, node or edge. Port of
//! `tools/explain-mr/src/core/gen/validate.ts`, with rules 8 to 14 added.

use std::collections::HashSet;

use serde_json::{Map, Value};

use crate::model::{AlsoFile, DiffFile, DiffIndex, Excerpt, ExcerptNote, Hunk, Look, LookKind, NodeKind, RestGroup, Step, WEdge, WNode};

use super::prompt::RefSet;

const MIN_STEPS: usize = 3;
const MAX_STEPS: usize = 6;
const MIN_NODES: usize = 2;
const MAX_NODES: usize = 12;
const MIN_WORDS: usize = 12;
const MAX_WORDS: usize = 120;
const MAX_EXCERPT_LINES: usize = 40;
/// How many `{` positions [`extract_json`] tries before giving up.
const MAX_JSON_STARTS: usize = 64;
/// Reasons past this many are counted, not listed: they end up in a prompt and in `meta.fallbackReasons`.
const MAX_REASONS: usize = 40;
const MIN_LOOK_CHARS: usize = 10;
const MAX_LOOK_CHARS: usize = 200;
const MAX_REST_GROUPS: usize = 6;
const MAX_EXCERPTS: usize = 4;
const MAX_CAPTION_CHARS: usize = 120;
const MAX_NOTES: usize = 4;
const MAX_NOTE_TITLE_CHARS: usize = 60;
const MAX_NOTE_BODY_CHARS: usize = 280;
const MAX_ALSO: usize = 8;
const MAX_ALSO_NOTE_CHARS: usize = 120;
const MAX_QUESTIONS: usize = 3;
const MAX_QUESTION_CHARS: usize = 160;

const NODE_KINDS: [(&str, NodeKind); 9] = [
    ("file", NodeKind::File),
    ("module", NodeKind::Module),
    ("function", NodeKind::Function),
    ("type", NodeKind::Type),
    ("data", NodeKind::Data),
    ("actor", NodeKind::Actor),
    ("external", NodeKind::External),
    ("test", NodeKind::Test),
    ("config", NodeKind::Config),
];

/// The parts of a walkthrough the model writes: what [`validate`] returns for a good answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checked {
    pub title: String,
    pub summary: String,
    pub nodes: Vec<WNode>,
    pub edges: Vec<WEdge>,
    pub steps: Vec<Step>,
    pub rest: Vec<RestGroup>,
}

/// The title and summary of a rejected answer that did parse, for the fallback summary.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Partial {
    pub title: Option<String>,
    pub summary: Option<String>,
}

impl Partial {
    /// Fields set here win; the rest stay as they were (`{...old, ...new}`).
    pub fn merge(&mut self, newer: Partial) {
        if newer.title.is_some() {
            self.title = newer.title;
        }
        if newer.summary.is_some() {
            self.summary = newer.summary;
        }
    }
}

/// A rejected answer: why, and what of it can still be used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rejected {
    pub reasons: Vec<String>,
    pub partial: Partial,
}

/// The index of the `}` that closes the `{` at `start`, skipping braces inside strings. Works on bytes: `{`, `}`,
/// `"` and `\` never occur inside a multi-byte UTF-8 sequence.
fn matching_brace(bytes: &[u8], start: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut in_string = false;
    let mut i = start;
    while i < bytes.len() {
        let ch = bytes[i];
        if in_string {
            if ch == b'\\' {
                i += 1;
            } else if ch == b'"' {
                in_string = false;
            }
        } else if ch == b'"' {
            in_string = true;
        } else if ch == b'{' {
            depth += 1;
        } else if ch == b'}' {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

/// The JSON object in a model answer: the text itself, or what a code fence or prose wraps. Scans from the first
/// `{` to its matching `}`; if that is not JSON, tries the next `{`. `None` when the answer holds no JSON object.
pub fn extract_json(text: &str) -> Option<Value> {
    let bytes = text.as_bytes();
    let mut from = 0;
    for _ in 0..MAX_JSON_STARTS {
        let start = from + text[from..].find('{')?;
        if let Some(end) = matching_brace(bytes, start)
            && let Ok(parsed @ Value::Object(_)) = serde_json::from_str::<Value>(&text[start..=end])
        {
            return Some(parsed);
        }
        from = start + 1;
    }
    None
}

fn clip_chars(text: &str, max: usize) -> String {
    if text.chars().count() > max {
        let cut: String = text.chars().take(max).collect();
        format!("{cut}…")
    } else {
        text.to_string()
    }
}

/// A value from the answer, shown in a reason: clipped, on one line, text in quotes.
fn shown(value: Option<&Value>) -> String {
    let Some(value) = value else { return "nothing".to_string() };
    match value {
        Value::String(text) => quote(&clip_chars(text, 60)),
        other => clip_chars(&other.to_string(), 60),
    }
}

fn shown_str(text: &str) -> String {
    quote(&clip_chars(text, 60))
}

fn quote(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| format!("\"{text}\""))
}

fn non_empty(value: Option<&Value>) -> Option<String> {
    let trimmed = value?.as_str()?.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

fn without_cr(text: &str) -> &str {
    text.strip_suffix('\r').unwrap_or(text)
}

/// The first index at which `lines` (marker + text each) equals a contiguous run of the hunk's lines.
fn find_run(hunk: &Hunk, lines: &[&str]) -> Option<usize> {
    let wanted: Vec<(char, &str)> = lines
        .iter()
        .filter_map(|line| {
            let mut chars = line.chars();
            let marker = chars.next()?;
            Some((marker, without_cr(chars.as_str())))
        })
        .collect();
    if wanted.len() != lines.len() || wanted.len() > hunk.lines.len() {
        return None;
    }
    (0..=hunk.lines.len() - wanted.len()).find(|&start| {
        wanted.iter().enumerate().all(|(i, (marker, text))| {
            let line = &hunk.lines[start + i];
            line.marker.as_char() == *marker && without_cr(&line.text) == *text
        })
    })
}

struct Located<'a> {
    hunk: &'a Hunk,
    file: &'a DiffFile,
}

fn word_count(text: &str) -> usize {
    text.split_whitespace().count()
}

fn plural_nodes(n: usize) -> String {
    format!("there are {n} nodes; {MIN_NODES} to {MAX_NODES} are needed")
}

fn read_nodes(raw: &Map<String, Value>, reasons: &mut Vec<String>) -> (Vec<WNode>, HashSet<String>) {
    let mut nodes = Vec::new();
    let mut ids = HashSet::new();
    let Some(list) = raw.get("nodes").and_then(Value::as_array) else {
        reasons.push(format!("nodes must be a list of {MIN_NODES} to {MAX_NODES} nodes"));
        return (nodes, ids);
    };
    if list.len() < MIN_NODES || list.len() > MAX_NODES {
        reasons.push(plural_nodes(list.len()));
    }
    let kind_names = NODE_KINDS.iter().map(|(name, _)| *name).collect::<Vec<_>>().join(", ");
    for (index, node) in list.iter().enumerate() {
        let name = format!("node {}", index + 1);
        let Some(node) = node.as_object() else {
            reasons.push(format!("{name} is not an object"));
            continue;
        };
        let id = non_empty(node.get("id"));
        let label = non_empty(node.get("label"));
        let kind = node
            .get("kind")
            .and_then(Value::as_str)
            .and_then(|k| NODE_KINDS.iter().find(|(name, _)| *name == k).map(|(_, kind)| *kind));
        match &id {
            None => reasons.push(format!("{name}: id is missing or empty")),
            Some(id) if ids.contains(id) => {
                reasons.push(format!("{name}: id {} is used by more than one node", shown_str(id)));
            }
            Some(_) => {}
        }
        if label.is_none() {
            reasons.push(format!("{name}: label is missing or empty"));
        }
        if kind.is_none() {
            reasons.push(format!("{name}: kind {} is not one of {kind_names}", shown(node.get("kind"))));
        }
        if node.get("detail").is_some_and(|d| !d.is_string()) {
            reasons.push(format!("{name}: detail must be text"));
        }
        let Some(id) = id else { continue };
        ids.insert(id.clone());
        let (Some(label), Some(kind)) = (label, kind) else { continue };
        nodes.push(WNode { id, label, kind, detail: non_empty(node.get("detail")) });
    }
    (nodes, ids)
}

fn read_edges(
    raw: &Map<String, Value>,
    node_ids: &HashSet<String>,
    reasons: &mut Vec<String>,
) -> (Vec<WEdge>, HashSet<(String, String)>) {
    let mut edges = Vec::new();
    let mut keys = HashSet::new();
    let none: Vec<Value> = Vec::new();
    let list = match raw.get("edges") {
        None | Some(Value::Null) => &none,
        Some(Value::Array(list)) => list,
        Some(_) => {
            reasons.push("edges must be a list".to_string());
            return (edges, keys);
        }
    };
    for (index, edge) in list.iter().enumerate() {
        let name = format!("edge {}", index + 1);
        let ends = edge
            .as_object()
            .and_then(|e| Some((e.get("from")?.as_str()?, e.get("to")?.as_str()?, e)));
        let Some((from, to, edge)) = ends else {
            reasons.push(format!("{name} needs \"from\" and \"to\" node ids"));
            continue;
        };
        let unknown: Vec<String> =
            [from, to].into_iter().filter(|id| !node_ids.contains(*id)).map(shown_str).collect();
        if !unknown.is_empty() {
            let verb = if unknown.len() > 1 { "are not node ids" } else { "is not a node id" };
            reasons.push(format!("{name}: {} {verb}", unknown.join(" and ")));
            continue;
        }
        if edge.get("label").is_some_and(|l| !l.is_string()) {
            reasons.push(format!("{name}: label must be text"));
            continue;
        }
        if !keys.insert((from.to_string(), to.to_string())) {
            continue;
        }
        edges.push(WEdge { from: from.to_string(), to: to.to_string(), label: non_empty(edge.get("label")) });
    }
    (edges, keys)
}

/// Rules 3 and 4 for one excerpt. Returns the line the run starts at and its length when the run was found.
fn check_excerpt(name: &str, step: &Map<String, Value>, located: Option<&Located>, reasons: &mut Vec<String>) -> Option<(usize, usize)> {
    let Some(excerpt) = step.get("excerpt").and_then(Value::as_str) else {
        reasons.push(format!("{name}: excerpt must be text, not {}", shown(step.get("excerpt"))));
        return None;
    };
    let lines: Vec<&str> = excerpt.split('\n').collect();
    let unmarked = lines.iter().position(|line| !matches!(line.chars().next(), Some('+' | '-' | ' ')));
    let mut found = None;
    if lines.len() > MAX_EXCERPT_LINES {
        reasons.push(format!("{name}: excerpt has {} lines; 1 to {MAX_EXCERPT_LINES} are allowed", lines.len()));
    } else if let Some(at) = unmarked {
        reasons.push(format!(
            "{name}: excerpt line {} does not start with \"+\", \"-\" or a space (an empty unchanged line is one space)",
            at + 1
        ));
    } else if let Some(located) = located {
        match find_run(located.hunk, &lines) {
            Some(start) => found = Some((start, lines.len())),
            None => reasons.push(format!(
                "{name}: excerpt is not a run of consecutive lines of {}; copy the lines exactly, in order, with their markers, skipping none",
                located.hunk.ref_
            )),
        }
    }
    if unmarked.is_none() && !lines.iter().any(|line| !line.chars().skip(1).collect::<String>().trim().is_empty()) {
        reasons.push(format!("{name}: excerpt is blank; at least one line needs text after its marker"));
    }
    found
}

/// Rule 2 for one excerpt: its `hunk` names a hunk that exists and was shown in the prompt.
fn locate<'a>(
    name: &str,
    object: &Map<String, Value>,
    by_ref: &'a std::collections::HashMap<&str, Located<'a>>,
    included: &RefSet,
    reasons: &mut Vec<String>,
) -> Option<&'a Located<'a>> {
    let Some(reference) = object.get("hunk").and_then(Value::as_str) else {
        reasons.push(format!("{name}: hunk must be a hunk ref such as \"H1\", not {}", shown(object.get("hunk"))));
        return None;
    };
    match by_ref.get(reference) {
        None => {
            reasons.push(format!("{name}: hunk {} does not exist in the diff", shown_str(reference)));
            None
        }
        Some(found) if !included.contains(&found.hunk.ref_) => {
            reasons.push(format!("{name}: hunk {} was not shown (lockfile, binary, deleted or omitted) and cannot be used", found.hunk.ref_));
            None
        }
        Some(found) => Some(found),
    }
}

/// Rule 9 for one excerpt: `caption`, absent or null for none, else text of at most 120 characters (empty is none).
fn check_caption(name: &str, object: &Map<String, Value>, reasons: &mut Vec<String>) -> String {
    let Some(value) = object.get("caption").filter(|v| !v.is_null()) else { return String::new() };
    let Some(text) = value.as_str().map(str::trim) else {
        reasons.push(format!("{name}: caption must be text, not {}", shown(Some(value))));
        return String::new();
    };
    let chars = text.chars().count();
    if chars > MAX_CAPTION_CHARS {
        reasons.push(format!("{name}: caption has {chars} characters; at most {MAX_CAPTION_CHARS} are allowed"));
        return String::new();
    }
    text.to_string()
}

/// Rules 10 and 11 for one excerpt of `lines` lines: `notes`, absent or null for none, else 0 to 4 objects `{ line, title, body }`: `line` a
/// whole number inside the excerpt (0 to `lines - 1`), `title` of 1 to 60 characters, `body` of 1 to 280.
fn check_notes(name: &str, object: &Map<String, Value>, lines: Option<usize>, reasons: &mut Vec<String>) -> Vec<ExcerptNote> {
    let Some(value) = object.get("notes").filter(|v| !v.is_null()) else { return Vec::new() };
    let Some(list) = value.as_array() else {
        reasons.push(format!("{name}: notes must be a list of {{ \"line\", \"title\", \"body\" }} objects"));
        return Vec::new();
    };
    if list.len() > MAX_NOTES {
        reasons.push(format!("{name}: there are {} notes; 0 to {MAX_NOTES} are allowed per excerpt", list.len()));
    }
    let mut out = Vec::new();
    for (i, item) in list.iter().take(MAX_NOTES).enumerate() {
        let label = format!("{name}, note {}", i + 1);
        let Some(item) = item.as_object() else {
            reasons.push(format!("{label} is not an object"));
            continue;
        };
        let before = reasons.len();
        let line = match item.get("line").and_then(Value::as_u64) {
            None => {
                reasons.push(format!("{label}: line must be a whole number (the excerpt's line, counted from 0), not {}", shown(item.get("line"))));
                None
            }
            Some(n) => match lines {
                Some(count) if !usize::try_from(n).is_ok_and(|n| n < count) => {
                    reasons.push(format!("{label}: line {n} is outside the excerpt, which has {count} lines (0 to {})", count - 1));
                    None
                }
                _ => u32::try_from(n).ok(),
            },
        };
        let title = non_empty(item.get("title"));
        match &title {
            None => reasons.push(format!("{label}: title is missing or empty")),
            Some(t) if t.chars().count() > MAX_NOTE_TITLE_CHARS => {
                reasons.push(format!("{label}: title has {} characters; at most {MAX_NOTE_TITLE_CHARS} are allowed", t.chars().count()));
            }
            Some(_) => {}
        }
        let body = non_empty(item.get("body"));
        match &body {
            None => reasons.push(format!("{label}: body is missing or empty")),
            Some(b) if b.chars().count() > MAX_NOTE_BODY_CHARS => {
                reasons.push(format!("{label}: body has {} characters; at most {MAX_NOTE_BODY_CHARS} are allowed", b.chars().count()));
            }
            Some(_) => {}
        }
        if let (Some(line), Some(title), Some(body)) = (line, title, body)
            && reasons.len() == before
        {
            out.push(ExcerptNote { line, title, body });
        }
    }
    out
}

/// Rules 2 to 4 and 9 to 11 for one excerpt object. `Some` when it passed every check.
fn read_excerpt(
    name: &str,
    object: &Map<String, Value>,
    by_ref: &std::collections::HashMap<&str, Located<'_>>,
    included: &RefSet,
    reasons: &mut Vec<String>,
) -> Option<Excerpt> {
    let before = reasons.len();
    let located = locate(name, object, by_ref, included, reasons);
    let run = check_excerpt(name, object, located, reasons);
    let caption = check_caption(name, object, reasons);
    let lines = object.get("excerpt").and_then(Value::as_str).map(|text| text.split('\n').count());
    let notes = check_notes(name, object, lines, reasons);
    let (Some(located), Some((start, count))) = (located, run) else { return None };
    if reasons.len() > before {
        return None;
    }
    let end = start + count - 1;
    let (Ok(line_start), Ok(line_end)) = (u32::try_from(start), u32::try_from(end)) else { return None };
    Some(Excerpt {
        hunk_id: located.hunk.id.clone(),
        hunk_ref: located.hunk.ref_.clone(),
        path: located.file.path.clone(),
        line_start,
        line_end,
        excerpt: located.hunk.lines[start..=end].iter().map(|line| format!("{}{}", line.marker.as_char(), line.text)).collect::<Vec<_>>().join("\n"),
        caption,
        notes,
        stale: false,
    })
}

/// The step's excerpts: the list `excerpts` of 1 to 4, or, when the step has none, the single `hunk` and `excerpt` of the step itself (the shape
/// before there were several). Each passes rules 2 to 4 and 9 to 11, and two of them may not overlap in one hunk (rule 8). `Some` only when
/// every excerpt did.
fn read_excerpts(
    name: &str,
    step: &Map<String, Value>,
    by_ref: &std::collections::HashMap<&str, Located<'_>>,
    included: &RefSet,
    reasons: &mut Vec<String>,
) -> Option<Vec<Excerpt>> {
    let Some(value) = step.get("excerpts").filter(|v| !v.is_null()) else {
        return read_excerpt(name, step, by_ref, included, reasons).map(|e| vec![e]);
    };
    let Some(list) = value.as_array() else {
        reasons.push(format!("{name}: excerpts must be a list of 1 to {MAX_EXCERPTS} excerpts, not {}", shown(Some(value))));
        return None;
    };
    if list.is_empty() || list.len() > MAX_EXCERPTS {
        reasons.push(format!("{name}: there are {} excerpts; 1 to {MAX_EXCERPTS} are needed", list.len()));
    }
    let before = reasons.len();
    let mut read: Vec<Option<Excerpt>> = Vec::new();
    for (i, item) in list.iter().take(MAX_EXCERPTS).enumerate() {
        let label = format!("{name} excerpt {}", i + 1);
        read.push(match item.as_object() {
            Some(object) => read_excerpt(&label, object, by_ref, included, reasons),
            None => {
                reasons.push(format!("{label} is not an object"));
                None
            }
        });
    }
    for (b, second) in read.iter().enumerate().filter_map(|(i, e)| e.as_ref().map(|e| (i, e))) {
        if let Some((a, _)) = read[..b].iter().enumerate().filter_map(|(i, e)| e.as_ref().map(|e| (i, e))).find(|(_, first)| {
            first.hunk_id == second.hunk_id && first.line_start <= second.line_end && second.line_start <= first.line_end
        }) {
            reasons.push(format!("{name}: excerpts {} and {} overlap in {}; each line may be quoted once", a + 1, b + 1, second.hunk_ref));
        }
    }
    let all: Option<Vec<Excerpt>> = read.into_iter().collect();
    all.filter(|list| !list.is_empty() && reasons.len() == before)
}

/// Rule 5 for one step's `focus` and `edges`.
fn check_links(
    name: &str,
    step: &Map<String, Value>,
    node_ids: &HashSet<String>,
    edge_keys: &HashSet<(String, String)>,
    reasons: &mut Vec<String>,
) -> (Vec<String>, Vec<(String, String)>) {
    let mut focus: Vec<String> = Vec::new();
    match step.get("focus").and_then(Value::as_array) {
        Some(list) if !list.is_empty() => {
            let strangers: Vec<String> = list
                .iter()
                .filter(|id| !id.as_str().is_some_and(|id| node_ids.contains(id)))
                .map(|id| shown(Some(id)))
                .collect();
            if strangers.is_empty() {
                for id in list.iter().filter_map(Value::as_str) {
                    if !focus.iter().any(|seen| seen == id) {
                        focus.push(id.to_string());
                    }
                }
            } else {
                reasons.push(format!("{name}: focus names {}, not a node id", strangers.join(", ")));
            }
        }
        _ => reasons.push(format!("{name}: focus needs at least one node id")),
    }

    let mut step_edges = Vec::new();
    let none: Vec<Value> = Vec::new();
    let list = match step.get("edges") {
        None | Some(Value::Null) => &none,
        Some(Value::Array(list)) => list,
        Some(_) => {
            reasons.push(format!("{name}: edges must be a list of [from, to] pairs"));
            return (focus, step_edges);
        }
    };
    let mut problems: Vec<String> = Vec::new();
    for pair in list {
        let ends = pair.as_array().filter(|p| p.len() == 2).and_then(|p| Some((p[0].as_str()?, p[1].as_str()?)));
        let Some((from, to)) = ends else {
            push_unique(&mut problems, "an entry is not a [from, to] pair of node ids".to_string());
            continue;
        };
        if !node_ids.contains(from) || !node_ids.contains(to) {
            push_unique(&mut problems, format!("[{}, {}] names a node that does not exist", shown_str(from), shown_str(to)));
        } else if !edge_keys.contains(&(from.to_string(), to.to_string())) {
            push_unique(&mut problems, format!("[{}, {}] is not in the top-level edges", shown_str(from), shown_str(to)));
        } else {
            step_edges.push((from.to_string(), to.to_string()));
        }
    }
    if !problems.is_empty() {
        problems.truncate(3);
        reasons.push(format!("{name}: edges: {}", problems.join("; ")));
    }
    (focus, step_edges)
}

/// Rules 6 and 12 for one step: `look`, absent or null for none, else an object with a `reason` of 10 to 200 characters and, optionally, a
/// `kind` that is one of the five.
fn check_look(name: &str, step: &Map<String, Value>, reasons: &mut Vec<String>) -> Option<Look> {
    let value = step.get("look").filter(|v| !v.is_null())?;
    let Some(object) = value.as_object() else {
        reasons.push(format!("{name}: look must be an object with a reason"));
        return None;
    };
    let before = reasons.len();
    let kind = match object.get("kind").filter(|v| !v.is_null()) {
        None => None,
        Some(raw) => match raw.as_str().and_then(|word| LookKind::ALL.into_iter().find(|k| k.as_str() == word)) {
            Some(kind) => Some(kind),
            None => {
                let all: Vec<&str> = LookKind::ALL.iter().map(|k| k.as_str()).collect();
                reasons.push(format!("{name}: look.kind {} is not one of {}", shown(Some(raw)), all.join(", ")));
                None
            }
        },
    };
    let Some(reason) = object.get("reason").and_then(Value::as_str) else {
        reasons.push(format!("{name}: look must be an object with a reason"));
        return None;
    };
    let reason = reason.trim();
    let chars = reason.chars().count();
    if !(MIN_LOOK_CHARS..=MAX_LOOK_CHARS).contains(&chars) {
        reasons.push(format!("{name}: look.reason has {chars} characters; {MIN_LOOK_CHARS} to {MAX_LOOK_CHARS} are needed"));
        return None;
    }
    (reasons.len() == before).then(|| Look { reason: reason.to_string(), kind })
}

/// Rule 13 for one step: `also`, absent or null for none, else 0 to 8 objects `{ path, note }` of files of the diff; `note` is optional, at most
/// 120 characters. A path listed twice is kept once.
fn check_also(name: &str, step: &Map<String, Value>, known: &HashSet<&str>, reasons: &mut Vec<String>) -> Vec<AlsoFile> {
    let Some(value) = step.get("also").filter(|v| !v.is_null()) else { return Vec::new() };
    let Some(list) = value.as_array() else {
        reasons.push(format!("{name}: also must be a list of {{ \"path\", \"note\" }} objects"));
        return Vec::new();
    };
    if list.len() > MAX_ALSO {
        reasons.push(format!("{name}: also has {} files; 0 to {MAX_ALSO} are allowed", list.len()));
    }
    let mut out: Vec<AlsoFile> = Vec::new();
    for (i, item) in list.iter().take(MAX_ALSO).enumerate() {
        let Some(item) = item.as_object() else {
            reasons.push(format!("{name}: also {} must be an object with a path, not {}", i + 1, shown(Some(item))));
            continue;
        };
        let Some(path) = item.get("path").and_then(Value::as_str) else {
            reasons.push(format!("{name}: also {} has no path", i + 1));
            continue;
        };
        if !known.contains(path) {
            reasons.push(format!("{name}: also path {} is not a changed file of this diff", shown_str(path)));
            continue;
        }
        let note = match item.get("note").filter(|v| !v.is_null()) {
            None => None,
            Some(raw) => match raw.as_str().map(str::trim) {
                None => {
                    reasons.push(format!("{name}: also note for {path} must be text, not {}", shown(Some(raw))));
                    continue;
                }
                Some(text) if text.chars().count() > MAX_ALSO_NOTE_CHARS => {
                    reasons.push(format!("{name}: also note for {path} has {} characters; at most {MAX_ALSO_NOTE_CHARS} are allowed", text.chars().count()));
                    continue;
                }
                Some("") => None,
                Some(text) => Some(text.to_string()),
            },
        };
        if !out.iter().any(|a| a.path == path) {
            out.push(AlsoFile { path: path.to_string(), note });
        }
    }
    out
}

/// Rule 14 for one step: `questions`, absent or null for none, else 0 to 3 texts of at most 160 characters.
fn check_questions(name: &str, step: &Map<String, Value>, reasons: &mut Vec<String>) -> Vec<String> {
    let Some(value) = step.get("questions").filter(|v| !v.is_null()) else { return Vec::new() };
    let Some(list) = value.as_array() else {
        reasons.push(format!("{name}: questions must be a list of texts"));
        return Vec::new();
    };
    if list.len() > MAX_QUESTIONS {
        reasons.push(format!("{name}: there are {} questions; 0 to {MAX_QUESTIONS} are allowed", list.len()));
    }
    let mut out = Vec::new();
    for (i, item) in list.iter().take(MAX_QUESTIONS).enumerate() {
        let Some(text) = item.as_str().map(str::trim).filter(|t| !t.is_empty()) else {
            reasons.push(format!("{name}: question {} must be text, not {}", i + 1, shown(Some(item))));
            continue;
        };
        let chars = text.chars().count();
        if chars > MAX_QUESTION_CHARS {
            reasons.push(format!("{name}: question {} has {chars} characters; at most {MAX_QUESTION_CHARS} are allowed", i + 1));
            continue;
        }
        out.push(text.to_string());
    }
    out
}

/// Rule 7: `rest`, absent or null for none, else 0 to 6 groups of files of the diff, each file in one group.
fn read_rest(raw: &Map<String, Value>, diff: &DiffIndex, reasons: &mut Vec<String>) -> Vec<RestGroup> {
    let Some(value) = raw.get("rest").filter(|v| !v.is_null()) else { return Vec::new() };
    let Some(list) = value.as_array() else {
        reasons.push("rest must be a list".to_string());
        return Vec::new();
    };
    if list.len() > MAX_REST_GROUPS {
        reasons.push(format!("there are {} rest groups; 0 to {MAX_REST_GROUPS} are needed", list.len()));
    }
    let known: HashSet<&str> = diff.files.iter().map(|f| f.path.as_str()).collect();
    let mut placed: std::collections::HashMap<String, Vec<usize>> = std::collections::HashMap::new();
    let mut order: Vec<String> = Vec::new();
    let mut groups = Vec::new();
    for (index, group) in list.iter().enumerate() {
        let number = index + 1;
        let name = format!("rest group {number}");
        let before = reasons.len();
        let Some(group) = group.as_object() else {
            reasons.push(format!("{name} is not an object"));
            continue;
        };
        let title = non_empty(group.get("title"));
        if title.is_none() {
            reasons.push(format!("{name}: title is missing or empty"));
        }
        let note = non_empty(group.get("note"));
        if note.is_none() {
            reasons.push(format!("{name}: note is missing or empty"));
        }
        let mut files: Vec<String> = Vec::new();
        match group.get("files").and_then(Value::as_array) {
            None => reasons.push(format!("{name}: files must be a list of paths")),
            Some(list) if list.is_empty() => reasons.push(format!("{name}: has no files")),
            Some(list) => {
                for file in list {
                    let Some(path) = file.as_str() else {
                        reasons.push(format!("{name}: files must be a list of paths, not {}", shown(Some(file))));
                        continue;
                    };
                    if !known.contains(path) {
                        reasons.push(format!("{name}: {path} is not a changed file of this diff"));
                        continue;
                    }
                    let slots = placed.entry(path.to_string()).or_default();
                    if slots.is_empty() {
                        order.push(path.to_string());
                    }
                    slots.push(number);
                    if !files.iter().any(|f| f == path) {
                        files.push(path.to_string());
                    }
                }
            }
        }
        if let (Some(title), Some(note)) = (title, note)
            && reasons.len() == before
        {
            groups.push(RestGroup { title, note, files });
        }
    }
    for path in order {
        let slots = &placed[&path];
        if slots.len() > 1 {
            let mut names: Vec<usize> = slots.clone();
            names.dedup();
            let text = if names.len() == 1 {
                format!("rest group {}", names[0])
            } else {
                let (last, head) = names.split_last().unwrap_or((&0, &[]));
                format!(
                    "rest groups {} and {last}",
                    head.iter().map(usize::to_string).collect::<Vec<_>>().join(", ")
                )
            };
            reasons.push(format!("{path} is in {text}; each file goes in one"));
        }
    }
    groups
}

fn push_unique(list: &mut Vec<String>, item: String) {
    if !list.contains(&item) {
        list.push(item);
    }
}

/// Checks a parsed answer against the diff. `included` are the hunks the prompt showed
/// ([`super::prompt::BuiltPrompt::included_refs`]). On success the steps carry `hunk_id`, `path`, `line_start`,
/// `line_end` and the excerpt as it stands in the hunk.
pub fn validate(raw: &Value, diff: &DiffIndex, included: &RefSet) -> Result<Checked, Rejected> {
    let Some(raw) = raw.as_object() else {
        return Err(Rejected { reasons: vec!["the answer is not a JSON object".to_string()], partial: Partial::default() });
    };
    let mut reasons: Vec<String> = Vec::new();

    // Rule 1: title and summary.
    let title = non_empty(raw.get("title"));
    let summary = non_empty(raw.get("summary"));
    if title.is_none() {
        reasons.push("title is missing or empty".to_string());
    }
    if summary.is_none() {
        reasons.push("summary is missing or empty".to_string());
    }
    let partial = Partial { title: title.clone(), summary: summary.clone() };

    // Rule 1: nodes. Rule 5: top-level edges join existing nodes.
    let (nodes, node_ids) = read_nodes(raw, &mut reasons);
    let (edges, edge_keys) = read_edges(raw, &node_ids, &mut reasons);

    let mut by_ref: std::collections::HashMap<&str, Located> = std::collections::HashMap::new();
    for file in &diff.files {
        for hunk in &file.hunks {
            by_ref.insert(hunk.ref_.as_str(), Located { hunk, file });
        }
    }
    let known: HashSet<&str> = diff.files.iter().map(|f| f.path.as_str()).collect();

    // Rule 1: step count; then rules 1 to 5 per step.
    let mut steps: Vec<Step> = Vec::new();
    match raw.get("steps").and_then(Value::as_array) {
        None => reasons.push(format!("steps must be a list of {MIN_STEPS} to {MAX_STEPS} steps")),
        Some(list) => {
            if list.len() < MIN_STEPS || list.len() > MAX_STEPS {
                reasons.push(format!("there are {} steps; {MIN_STEPS} to {MAX_STEPS} are needed", list.len()));
            }
            let looked = list.iter().filter(|s| s.as_object().is_some_and(|s| s.get("look").is_some_and(|l| !l.is_null()))).count();
            let most = list.len().div_ceil(2);
            if looked > most {
                reasons.push(format!(
                    "{looked} of {} steps are marked look; at most {most} may be (a tour where everything is \"look closely\" says nothing)",
                    list.len()
                ));
            }
            for (index, step) in list.iter().enumerate() {
                let name = format!("step {}", index + 1);
                let Some(step) = step.as_object() else {
                    reasons.push(format!("{name} is not an object"));
                    continue;
                };
                let before = reasons.len();

                // Rule 1.
                let step_title = non_empty(step.get("title"));
                if step_title.is_none() {
                    reasons.push(format!("{name}: title is missing or empty"));
                }
                // A generated `ui` block at the end of the narration is checked and kept or dropped here (see `rich`); the words are counted without it.
                let narration = non_empty(step.get("narration")).map(|text| super::rich::tidy(&text)).filter(|text| !text.is_empty());
                match &narration {
                    None => reasons.push(format!("{name}: narration is missing or empty")),
                    Some(text) => {
                        let words = word_count(&super::rich::prose(text));
                        if !(MIN_WORDS..=MAX_WORDS).contains(&words) {
                            reasons.push(format!(
                                "{name}: narration has {words} words; {MIN_WORDS} to {MAX_WORDS} are accepted, 20 to 90 asked for"
                            ));
                        }
                    }
                }

                // Rules 2 to 4 and 8 to 11: the step's excerpts, each in its hunk, with their captions and notes.
                let excerpts = read_excerpts(&name, step, &by_ref, included, &mut reasons);

                // Rule 5.
                let (focus, step_edges) = check_links(&name, step, &node_ids, &edge_keys, &mut reasons);

                // Rules 6 and 12.
                let look = check_look(&name, step, &mut reasons);

                // Rules 13 and 14.
                let also = check_also(&name, step, &known, &mut reasons);
                let questions = check_questions(&name, step, &mut reasons);

                let (Some(step_title), Some(narration), Some(excerpts)) = (step_title, narration, excerpts) else {
                    continue;
                };
                if reasons.len() > before {
                    continue;
                }
                let mut built = Step {
                    id: format!("s{}", index + 1),
                    title: step_title,
                    narration,
                    focus,
                    edges: step_edges,
                    look,
                    also,
                    questions,
                    ..Step::default()
                };
                built.set_excerpts(excerpts);
                steps.push(built);
            }
        }
    }

    // Rule 7: the rest groups.
    let rest = read_rest(raw, diff, &mut reasons);

    match (reasons.is_empty(), title, summary) {
        (true, Some(title), Some(summary)) => Ok(Checked { title, summary, nodes, edges, steps, rest }),
        _ => {
            if reasons.len() > MAX_REASONS {
                let more = reasons.len() - MAX_REASONS;
                reasons.truncate(MAX_REASONS);
                reasons.push(format!("and {more} more failed checks"));
            }
            Err(Rejected { reasons, partial })
        }
    }
}
