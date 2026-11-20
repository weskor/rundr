//! The checks between the model's answer and a walkthrough on disk. Pure. The answer is parsed field by field;
//! nothing from it is trusted until it has been matched against the diff:
//!
//! 1. 3 to 6 steps, 2 to 12 nodes, unique node ids, known kinds, non-empty title, summary and narration, narration
//!    of 12 to 120 words;
//! 2. every step names an existing hunk that was shown in the prompt;
//! 3. every excerpt is 1 to 40 marked lines equal to one contiguous run of that hunk, in order, marker and text (a
//!    trailing `\r` aside);
//! 4. no excerpt is blank-only;
//! 5. every node a step or an edge names exists, and every step edge is a top-level edge.
//!
//! Every failed rule adds one reason that names the step, node or edge. Port of
//! `tools/explain-mr/src/core/gen/validate.ts`.

use std::collections::HashSet;

use serde_json::{Map, Value};

use crate::model::{DiffFile, DiffIndex, Hunk, NodeKind, Step, WEdge, WNode};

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

    // Rule 1: step count; then rules 1 to 5 per step.
    let mut steps: Vec<Step> = Vec::new();
    match raw.get("steps").and_then(Value::as_array) {
        None => reasons.push(format!("steps must be a list of {MIN_STEPS} to {MAX_STEPS} steps")),
        Some(list) => {
            if list.len() < MIN_STEPS || list.len() > MAX_STEPS {
                reasons.push(format!("there are {} steps; {MIN_STEPS} to {MAX_STEPS} are needed", list.len()));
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
                let narration = non_empty(step.get("narration"));
                match &narration {
                    None => reasons.push(format!("{name}: narration is missing or empty")),
                    Some(text) => {
                        let words = word_count(text);
                        if !(MIN_WORDS..=MAX_WORDS).contains(&words) {
                            reasons.push(format!(
                                "{name}: narration has {words} words; {MIN_WORDS} to {MAX_WORDS} are accepted, 20 to 90 asked for"
                            ));
                        }
                    }
                }

                // Rule 2.
                let mut located: Option<&Located> = None;
                match step.get("hunk").and_then(Value::as_str) {
                    None => reasons.push(format!(
                        "{name}: hunk must be a hunk ref such as \"H1\", not {}",
                        shown(step.get("hunk"))
                    )),
                    Some(reference) => match by_ref.get(reference) {
                        None => reasons.push(format!("{name}: hunk {} does not exist in the diff", shown_str(reference))),
                        Some(found) if !included.contains(&found.hunk.ref_) => reasons.push(format!(
                            "{name}: hunk {} was not shown (lockfile, binary, deleted or omitted) and cannot be used",
                            found.hunk.ref_
                        )),
                        Some(found) => located = Some(found),
                    },
                }

                // Rules 3 and 4.
                let run = check_excerpt(&name, step, located, &mut reasons);

                // Rule 5.
                let (focus, step_edges) = check_links(&name, step, &node_ids, &edge_keys, &mut reasons);

                let (Some(step_title), Some(narration), Some(located), Some((line_start, count))) =
                    (step_title, narration, located, run)
                else {
                    continue;
                };
                if reasons.len() > before {
                    continue;
                }
                let line_end = line_start + count - 1;
                let (Ok(start), Ok(end)) = (u32::try_from(line_start), u32::try_from(line_end)) else { continue };
                steps.push(Step {
                    id: format!("s{}", index + 1),
                    title: step_title,
                    narration,
                    hunk_id: located.hunk.id.clone(),
                    hunk_ref: located.hunk.ref_.clone(),
                    path: located.file.path.clone(),
                    line_start: start,
                    line_end: end,
                    excerpt: located.hunk.lines[line_start..=line_end]
                        .iter()
                        .map(|line| format!("{}{}", line.marker.as_char(), line.text))
                        .collect::<Vec<_>>()
                        .join("\n"),
                    focus,
                    edges: step_edges,
                });
            }
        }
    }

    match (reasons.is_empty(), title, summary) {
        (true, Some(title), Some(summary)) => Ok(Checked { title, summary, nodes, edges, steps }),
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
