//! A terminal as herdr-core lists it: its record, read once where it enters ([`TerminalRecord::read`]) and typed from there on, so no view or rule looks a word up by its name in JSON.
//!
//! What a record says is what the core said, with two things made of it: the program it runs (`programs`), and the title and the name without the characters that could make them read as something else
//! ([`titles::strip`]).

use crate::programs::{self, Program};
use crate::titles;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

/// Every terminal the core lists, by address.
pub type Terminals = HashMap<String, TerminalRecord>;

/// What a program said of itself, besides its status word.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    /// The program that reported (`claude-code`).
    pub app: Option<String>,
    /// What a block is about (`permission`, `question`).
    pub kind: Option<String>,
}

/// What runs in front in a terminal.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Foreground {
    pub argv: Vec<String>,
    pub cwd: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TerminalRecord {
    /// `t7`, on another machine `vps/t7`.
    pub address: String,
    /// It runs (the core's `state` is `live`); a finished terminal is kept a while.
    pub live: bool,
    /// The name it was given, or empty.
    pub name: String,
    /// The title its program set, as the panes show it, or empty.
    pub title: String,
    /// The word of its status: `working`, `blocked`, `done`, `idle`, `error`. None: it never reported.
    pub status: Option<String>,
    /// When the word last changed, in milliseconds since the epoch.
    pub status_ms: Option<u64>,
    pub report: Report,
    /// Any report was ever received.
    pub reported: bool,
    pub program: Program,
    pub labels: BTreeMap<String, String>,
    /// The terminal of the agent that started it.
    pub parent: Option<String>,
    pub pid: Option<u64>,
    pub cols: u16,
    pub rows: u16,
    /// The folder it was started in.
    pub cwd: Option<String>,
    /// The command it was started with.
    pub argv: Vec<String>,
    pub foreground: Foreground,
    pub created_ms: Option<u64>,
    pub finished_ms: Option<u64>,
    pub exit_code: Option<i64>,
    /// Why it finished (`exited`, `killed`).
    pub reason: Option<String>,
    /// The core keeps it when nothing shows it.
    pub keep: bool,
    /// How many turns its agent has had.
    pub turn: Option<u64>,
}

/// Which program a terminal shows as, from what it reported as and what it runs ([`programs::of`]).
pub type Recognise = fn(Option<&str>, &[String]) -> Program;

impl TerminalRecord {
    /// The record as the core sent it (`terminal.get`, or one of `terminal.list`). What is missing or of another type is empty.
    pub fn read(record: &Value) -> TerminalRecord {
        TerminalRecord::read_as(record, programs::of)
    }

    /// [`TerminalRecord::read`] with a table of programs of the caller's own.
    pub fn read_as(record: &Value, recognise: Recognise) -> TerminalRecord {
        let text = |v: &Value| v.as_str().map(str::to_owned);
        let words = |v: &Value| -> Vec<String> { v.as_array().into_iter().flatten().filter_map(text).collect() };
        let size = |v: &Value| v.as_u64().and_then(|n| u16::try_from(n).ok()).unwrap_or(0);
        // The status is a word or a report.
        let status = &record["status"];
        let report = Report { app: text(&status["app"]).filter(|a| !a.is_empty()), kind: text(&status["kind"]) };
        let (argv, foreground) = (words(&record["argv"]), Foreground { argv: words(&record["foreground"]["argv"]), cwd: text(&record["foreground"]["cwd"]) });
        TerminalRecord {
            address: text(&record["address"]).unwrap_or_default(),
            live: record["state"] == "live",
            name: record["name"].as_str().map(titles::strip).unwrap_or_default(),
            title: record["title"].as_str().map(|t| titles::shown_title(&titles::strip(t)).to_owned()).unwrap_or_default(),
            status: text(&status["state"]).or_else(|| text(status)),
            status_ms: record["status_ms"].as_u64(),
            reported: record["reported"] == true,
            program: recognise(report.app.as_deref(), if foreground.argv.is_empty() { &argv } else { &foreground.argv }),
            report,
            labels: record["labels"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), text(v)?))).collect(),
            parent: text(&record["parent"]).filter(|p| !p.is_empty()),
            pid: record["pid"].as_u64(),
            cols: size(&record["cols"]),
            rows: size(&record["rows"]),
            cwd: text(&record["cwd"]),
            argv,
            foreground,
            created_ms: record["created_ms"].as_u64(),
            finished_ms: record["finished_ms"].as_u64(),
            exit_code: record["exit_code"].as_i64(),
            reason: text(&record["reason"]),
            keep: record["keep"] == true,
            turn: record["turn"].as_u64(),
        }
    }

    /// The label `key`; one set to nothing is none (the core takes a label away by an empty value).
    pub fn label(&self, key: &str) -> Option<&str> {
        self.labels.get(key).map(String::as_str).filter(|v| !v.is_empty())
    }

    pub fn status(&self) -> Option<&str> {
        self.status.as_deref()
    }

    /// What people call the program in it.
    pub fn program_name(&self) -> Option<&str> {
        Some(self.program.name.as_str()).filter(|n| !n.is_empty())
    }

    /// The program's key in the table (`claude`).
    pub fn program_key(&self) -> Option<&str> {
        Some(self.program.key.as_str()).filter(|k| !k.is_empty())
    }

    /// The folder it works in, as the core knows it: its program's, else where it was started.
    pub fn folder(&self) -> Option<&str> {
        self.foreground.cwd.as_deref().or(self.cwd.as_deref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_record_keeps_a_status_as_a_word_or_a_report_and_the_program_in_front() {
        let r = TerminalRecord::read(&json!({
            "address": "t1", "state": "live", "argv": ["zsh"], "foreground": { "argv": ["vim", "x"], "cwd": "/src" }, "cwd": "/",
            "status": { "state": "blocked", "app": "", "kind": "permission" }, "status_ms": 7, "labels": { "herdr.space": "sp1", "herdr.tab": "" }, "parent": "",
        }));
        assert_eq!((r.status(), r.report.kind.as_deref(), r.report.app.as_deref(), r.status_ms), (Some("blocked"), Some("permission"), None, Some(7)));
        assert_eq!((r.program_key(), r.folder(), r.parent.as_deref()), (Some("vim"), Some("/src"), None), "what runs in front, not the shell that started it");
        assert_eq!((r.label("herdr.space"), r.label("herdr.tab")), (Some("sp1"), None));
        assert_eq!(TerminalRecord::read(&json!({ "status": "idle", "argv": ["zsh"], "foreground": { "argv": [] } })).status(), Some("idle"));
        assert!(TerminalRecord::read(&json!({ "argv": ["zsh"], "foreground": { "argv": [] } })).program.shell);
    }

    #[test]
    fn a_record_that_is_not_one_reads_as_an_empty_terminal_that_does_not_run() {
        for odd in [Value::Null, json!(7), json!({ "state": 1, "labels": [], "argv": "zsh", "cols": 1e9, "status": 3 })] {
            let r = TerminalRecord::read(&odd);
            assert!(!r.live && r.status.is_none() && r.labels.is_empty() && r.cols == 0, "{odd}");
        }
    }
}
