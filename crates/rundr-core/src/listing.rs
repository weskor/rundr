//! What the core's terminal list means: a record shaped for the model (its status word, its program, its title as shown), whether a record still belongs in the tab its labels name, the story of a program
//! that exited at once, and when a terminal's folder is asked about its repo again.

use crate::{mirror, programs, titles};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// What a terminal's folder last said about its repo, and what ran there then.
pub struct FolderCheck {
    pub at: Instant,
    pub cwd: String,
    pub busy: bool,
    pub repo: bool,
}

/// Changes made outside rundr (a commit in another app): looked for this often,
/// in repos, while the window is in front.
const FOLDER_FALLBACK: Duration = Duration::from_secs(60);

/// Whether to ask a terminal's folder for its repo and branch again: only when
/// the answer could have changed. It moved, a command or an agent's turn just
/// ended there (a checkout, a commit), or a repo's fallback is due. A commit or fetch in a local repository is seen by
/// `folders`, which asks again by itself.
pub fn recheck(last: Option<&FolderCheck>, cwd: &str, busy: bool, active: bool) -> bool {
    let Some(last) = last else { return true };
    last.cwd != cwd || (last.busy && !busy) || (active && last.repo && last.at.elapsed() > FOLDER_FALLBACK)
}

/// The word of a core terminal record's `status` (it is either a string or a report object).
pub fn shape_record(obj: &mut serde_json::Map<String, Value>) {
    let report = obj.remove("status").unwrap_or(Value::Null);
    let word = report.get("state").cloned().unwrap_or_else(|| if report.is_string() { report.clone() } else { Value::Null });
    obj.insert("status".into(), word);
    let argv = programs::running_argv(&Value::Object(obj.clone()));
    let app = report.get("app").and_then(Value::as_str);
    let p = programs::of(app, &argv);
    obj.insert(
        "program".into(),
        json!({ "key": p.key, "name": p.name, "icon": p.icon, "tint": p.tint, "shell": p.shell, "agent": p.agent }),
    );
    obj.insert("report".into(), report);
}

/// A record as the core sent it, made safe where it enters: its `title` (as the panes show it: a spinning title would change every listing) and its `name` are text from programs and people, so what
/// the rest of the app reads of them has no control, no bidi override and no zero-width character ([`titles::strip`]). The length is cut by whoever draws it.
pub fn clean_record(record: &mut Value) {
    if let Some(Value::String(title)) = record.get_mut("title") {
        *title = titles::shown_title(&titles::strip(title)).to_owned();
    }
    if let Some(Value::String(name)) = record.get_mut("name") {
        *name = titles::strip(name);
    }
}

/// What the window calls the agent in terminal `addr`: its own name, else its program ("Claude Code"), else "An agent".
pub fn agent_display_name(live: &HashMap<String, Value>, agents: &HashMap<String, crate::model::Agent>, addr: &str) -> String {
    let app = agents.get(addr).and_then(|a| a.app.clone());
    live.get(addr)
        .and_then(|r| r.get("name").and_then(Value::as_str).map(|n| titles::safe(n, titles::ROW)).filter(|s| !s.is_empty()))
        .or_else(|| app.as_deref().map(titles::agent_name))
        .unwrap_or_else(|| "An agent".into())
}

/// The top of an agent's family: a sub-agent lives where its top agent does.
pub fn root_agent(live: &HashMap<String, Value>, addr: &str) -> String {
    let mut cur = addr.to_owned();
    for _ in 0..32 {
        let parent = live.get(&cur).and_then(|r| r.get("parent")).and_then(Value::as_str).filter(|p| !p.is_empty() && live.contains_key(*p));
        match parent {
            Some(p) => cur = p.to_owned(),
            None => break,
        }
    }
    cur
}

/// Where an agent works, as an alert says it: its row for a toast, its body for a notification (what it is doing, then the space) and the space's id. A sub-agent lives where its top agent does.
pub fn alert_place(model: &crate::model::Model, live: &HashMap<String, Value>, home: &str, addr: &str) -> Option<(String, String, String)> {
    let rec = live.get(addr);
    let pane = model.pane_of(&root_agent(live, addr))?;
    let (p, c) = (model.space_of(&pane)?, model.tab_of(&pane)?);
    let program = rec.map(|r| &r["program"]);
    let title = rec.and_then(|r| r["title"].as_str()).map(titles::shown_title).unwrap_or_default();
    let what = |cap| titles::agent_label(&c.name(), &crate::model::Model::tab_name(p, c), program.and_then(|p| p["name"].as_str()), program.and_then(|p| p["key"].as_str()), title, cap);
    // The space never breaks at its hyphen (a non-breaking one). A toast's row and a notification's body have their own lengths of a stranger's title.
    let space = model.space_name(p, home).replace('-', "\u{2011}");
    Some((format!("{} \u{b7} {space}", what(titles::ROW)), format!("{} \u{b7} {space}", what(titles::NOTIFICATION)), p.id.clone()))
}

/// The group of a space's notifications. Not on Linux: there the notification crate sends the group as the server's `x-canonical-private-synchronous` hint, which dunst and mako take for
/// "replaces the one before": the second notice of a space would take the first one's place, and a blocked agent's would be lost.
pub fn space_group(space: &str) -> String {
    if cfg!(target_os = "linux") || space.is_empty() { String::new() } else { format!("space-{space}") }
}

/// A live record as the model sees it, shaped like herdr-app's `terminals_listed`.
pub fn shape_listing(list: &Value) -> HashMap<String, Value> {
    let mut live = HashMap::new();
    for t in list.get("terminals").and_then(Value::as_array).into_iter().flatten() {
        let Some(mut obj) = t.as_object().cloned() else { continue };
        shape_record(&mut obj);
        let mut record = Value::Object(obj);
        clean_record(&mut record);
        if let Some(a) = record.get("address").and_then(Value::as_str) {
            live.insert(a.to_owned(), record);
        }
    }
    live
}

/// Whether the core's record still puts a terminal in this space and tab and
/// it still runs. A listing taken just before it ended still shows it running,
/// and labels outlive the program: putting it back would show a dead pane.
pub fn adoptable(record: &Value, space: &str, tab: Option<&str>, machine: Option<&str>) -> bool {
    let label = record.pointer("/labels/herdr.space").and_then(Value::as_str);
    let labeled_tab = record.pointer("/labels/herdr.tab").and_then(Value::as_str).filter(|s| !s.is_empty());
    record["state"] == "live" && label == Some(mirror::local(space, machine)) && labeled_tab == tab.map(|t| mirror::local(t, machine))
}

/// An early exit's story for a toast: exit code and the last lines it printed.
pub fn launch_failure(record: &Value, output: &str) -> Option<String> {
    let code = record["exit_code"].as_i64().filter(|c| *c != 0)?;
    let elapsed = record["finished_ms"].as_u64()?.checked_sub(record["created_ms"].as_u64()?)?;
    if record["reason"].as_str() != Some("exited") || elapsed > 2000 {
        return None;
    }
    let lines = output.lines().filter(|l| !l.trim().is_empty()).collect::<Vec<_>>();
    let tail = lines[lines.len().saturating_sub(5)..].join("\n");
    Some(if tail.is_empty() { format!("Exit code {code}") } else { format!("Exit code {code}\n{tail}") })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listings_become_records_with_a_word_a_program_and_a_shown_title() {
        let list = json!({"terminals": [
            {"address": "t1", "argv": ["/bin/zsh"], "title": "\u{2733} Fix tests", "state": "live",
             "status": {"state": "working", "app": "claude-code"}},
            {"address": "t2", "argv": ["/bin/zsh"], "state": "live", "status": "idle"},
            {"address": "t3", "argv": ["vim"], "state": "live"},
        ]});
        let live = shape_listing(&list);
        assert_eq!(live["t1"]["status"], "working");
        assert_eq!(live["t1"]["title"], "Fix tests");
        assert_eq!(live["t1"]["program"]["agent"], true);
        assert_eq!(live["t1"]["program"]["name"], "Claude Code");
        assert_eq!(live["t2"]["status"], "idle");
        assert_eq!(live["t2"]["program"]["shell"], true);
        assert_eq!(live["t3"]["status"], Value::Null);
        assert_eq!(live["t3"]["program"]["key"], "vim");
    }

    #[test]
    fn a_finished_terminal_is_not_put_back_in_its_tab() {
        let record = |state: &str| json!({ "state": state, "labels": { "herdr.space": "sp1", "herdr.tab": "tb1" } });
        assert!(adoptable(&record("live"), "sp1", Some("tb1"), None));
        assert!(!adoptable(&record("finished"), "sp1", Some("tb1"), None));
        assert!(!adoptable(&record("live"), "sp1", Some("tb2"), None));
        assert!(adoptable(&record("live"), "vps/sp1", Some("vps/tb1"), Some("vps")));
    }

    #[test]
    fn a_folder_is_asked_again_only_when_its_answer_could_have_changed() {
        let checked = |busy, repo, ago: Duration| FolderCheck { at: Instant::now() - ago, cwd: "/src".into(), busy, repo };
        assert!(recheck(None, "/src", false, true));
        assert!(!recheck(Some(&checked(false, true, Duration::from_secs(1))), "/src", false, true));
        assert!(recheck(Some(&checked(false, true, Duration::from_secs(1))), "/other", false, true), "it moved");
        assert!(recheck(Some(&checked(true, true, Duration::from_secs(1))), "/src", false, true), "a command just ended");
        assert!(recheck(Some(&checked(false, true, Duration::from_secs(61))), "/src", false, true), "the fallback is due");
        assert!(!recheck(Some(&checked(false, true, Duration::from_secs(61))), "/src", false, false), "not while the window is behind");
        assert!(!recheck(Some(&checked(false, false, Duration::from_secs(61))), "/src", false, true), "no repo here");
    }

    #[test]
    fn early_launch_failures_show_exit_code_and_last_output_lines() {
        let mut record = json!({"reason":"exited", "exit_code":127, "created_ms":1000, "finished_ms":3000});
        assert_eq!(launch_failure(&record, "old\none\ntwo\nthree\nfour\nfive\n\n").as_deref(), Some("Exit code 127\none\ntwo\nthree\nfour\nfive"));
        assert_eq!(launch_failure(&record, "").as_deref(), Some("Exit code 127"));
        record["exit_code"] = 0.into();
        assert!(launch_failure(&record, "").is_none());
        record["exit_code"] = 1.into();
        record["finished_ms"] = 3001.into();
        assert!(launch_failure(&record, "").is_none());
        record["finished_ms"] = 999.into();
        assert!(launch_failure(&record, "").is_none());
        record["finished_ms"] = 2000.into();
        record["reason"] = "killed".into();
        assert!(launch_failure(&record, "").is_none());
        assert!(launch_failure(&Value::Null, "").is_none());
    }
}
