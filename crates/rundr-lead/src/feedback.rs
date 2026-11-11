//! What reviewers wrote: unresolved threads as text an agent can act on.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub author: String,
    pub body: String,
}

/// Which version of the file a thread's line number counts in: the file before the change (a comment on a deleted
/// line, or one the forge put on the old side) or after it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThreadSide {
    Old,
    #[default]
    New,
}

/// An unresolved review thread. `path` is `None` for a review's own summary (changes requested).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Thread {
    pub path: Option<String>,
    /// The line, counted on `side` of the request's own diff (its pushed head).
    pub line: Option<u32>,
    #[serde(default)]
    pub side: ThreadSide,
    /// The code it points at has changed since: its line number is of an older commit.
    pub outdated: bool,
    /// The text of the line it was written on, when the forge says (GitHub's diff hunk ends with it): what lets a
    /// reader check that a line number still points at the same code.
    #[serde(default)]
    pub anchor: Option<String>,
    pub notes: Vec<Note>,
}

impl Thread {
    /// A thread with no place in a diff: a review's own summary.
    pub fn summary(notes: Vec<Note>) -> Thread {
        Thread { path: None, line: None, side: ThreadSide::New, outdated: false, anchor: None, notes }
    }
}

/// The threads to read, as numbered blocks: `1. src/x.rs:42 (outdated)`, then each note as `@author: body`
/// indented under it. Empty input says so.
pub fn format_threads(threads: &[Thread]) -> String {
    if threads.is_empty() {
        return "no unresolved review threads\n".into();
    }
    let mut out = String::new();
    for (i, t) in threads.iter().enumerate() {
        let place = match (&t.path, t.line) {
            (Some(p), Some(l)) => format!("{p}:{l}"),
            (Some(p), None) => p.clone(),
            (None, _) => "review".into(),
        };
        let side = if t.side == ThreadSide::Old && t.line.is_some() { " (the line as it was before the change)" } else { "" };
        out += &format!("{}. {place}{side}{}\n", i + 1, if t.outdated { " (outdated: the code has changed since)" } else { "" });
        for n in &t.notes {
            let mut lines = n.body.trim().lines();
            out += &format!("   @{}: {}\n", n.author, lines.next().unwrap_or(""));
            for l in lines {
                out += &format!("{}\n", format!("   {l}").trim_end());
            }
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thread_names_its_file_line_author_and_every_line_of_the_body() {
        let t = vec![
            Thread {
                path: Some("src/x.rs".into()),
                line: Some(42),
                side: ThreadSide::New,
                anchor: None,
                outdated: false,
                notes: vec![Note { author: "ann".into(), body: "Rename this.\nIt shadows `id`.\n".into() }, Note { author: "bob".into(), body: "+1".into() }],
            },
            Thread::summary(vec![Note { author: "ann".into(), body: "Please add tests".into() }]),
            Thread { path: Some("src/y.rs".into()), line: Some(7), side: ThreadSide::Old, anchor: None, outdated: false, notes: vec![Note { author: "bob".into(), body: "why remove?".into() }] },
        ];
        let text = format_threads(&t);
        assert!(text.contains("1. src/x.rs:42\n   @ann: Rename this.\n   It shadows `id`.\n   @bob: +1\n"), "{text}");
        assert!(text.contains("2. review\n   @ann: Please add tests"), "{text}");
        assert!(text.contains("3. src/y.rs:7 (the line as it was before the change)"), "an old-side line number says which file it counts in: {text}");
        assert!(format_threads(&[]).contains("no unresolved"));
    }
}
