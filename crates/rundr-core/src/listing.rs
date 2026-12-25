//! What the core's terminal list means: a record shaped for the model (its status word, its program, its title as shown), whether a record still belongs in the tab its labels name, the story of a program
//! that exited at once, and when a terminal's folder is asked about its repo again.

use crate::terminal::{TerminalRecord, Terminals};
use crate::{mirror, titles};
use serde_json::Value;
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

/// A record as the core sent it, kept as the core's own JSON (the event stream patches it) and made safe where it enters: its `title` (as the panes show it: a spinning title would change every listing) and its `name` are text from programs and people, so what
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
pub fn agent_display_name(live: &Terminals, agents: &HashMap<String, crate::model::Agent>, addr: &str) -> String {
    let app = agents.get(addr).and_then(|a| a.app.clone());
    live.get(addr)
        .map(|r| titles::safe(&r.name, titles::ROW))
        .filter(|s| !s.is_empty())
        .or_else(|| app.as_deref().map(titles::agent_name))
        .unwrap_or_else(|| "An agent".into())
}

/// The top of an agent's family: a sub-agent lives where its top agent does.
pub fn root_agent(live: &Terminals, addr: &str) -> String {
    let mut cur = addr;
    for _ in 0..32 {
        match live.get(cur).and_then(|r| r.parent.as_deref()).filter(|p| live.contains_key(*p)) {
            Some(p) => cur = p,
            None => break,
        }
    }
    cur.to_owned()
}

/// Where an agent works, as an alert says it: its row for a toast, its body for a notification (what it is doing, then the space) and the space's id. A sub-agent lives where its top agent does.
pub fn alert_place(model: &crate::model::Model, live: &Terminals, home: &str, addr: &str) -> Option<(String, String, String)> {
    let rec = live.get(addr);
    let pane = model.pane_of(&root_agent(live, addr))?;
    let (p, c) = (model.space_of(&pane)?, model.tab_of(&pane)?);
    let title = rec.map(|r| titles::shown_title(&r.title)).unwrap_or_default();
    let what = |cap| titles::agent_label(&c.name(), &crate::model::Model::tab_name(p, c), rec.and_then(TerminalRecord::program_name), rec.and_then(TerminalRecord::program_key), title, cap);
    // The space never breaks at its hyphen (a non-breaking one). A toast's row and a notification's body have their own lengths of a stranger's title.
    let space = model.space_name(p, home).replace('-', "\u{2011}");
    Some((format!("{} \u{b7} {space}", what(titles::ROW)), format!("{} \u{b7} {space}", what(titles::NOTIFICATION)), p.id.clone()))
}

/// The group of a space's notifications. Not on Linux: there the notification crate sends the group as the server's `x-canonical-private-synchronous` hint, which dunst and mako take for
/// "replaces the one before": the second notice of a space would take the first one's place, and a blocked agent's would be lost.
pub fn space_group(space: &str) -> String {
    if cfg!(target_os = "linux") || space.is_empty() { String::new() } else { format!("space-{space}") }
}

/// The core's list (`terminal.list`), by address.
pub fn shape_listing(list: &Value) -> Terminals {
    let records = list["terminals"].as_array().into_iter().flatten().map(TerminalRecord::read);
    records.filter(|r| !r.address.is_empty()).map(|r| (r.address.clone(), r)).collect()
}

/// Whether the core's record still puts a terminal in this space and tab and
/// it still runs. A listing taken just before it ended still shows it running,
/// and labels outlive the program: putting it back would show a dead pane.
pub fn adoptable(record: &TerminalRecord, space: &str, tab: Option<&str>, machine: Option<&str>) -> bool {
    record.live && record.labels.get("herdr.space").map(String::as_str) == Some(mirror::local(space, machine)) && record.label("herdr.tab") == tab.map(|t| mirror::local(t, machine))
}

/// An early exit's story for a toast: exit code and the last lines it printed.
pub fn launch_failure(record: &TerminalRecord, output: &str) -> Option<String> {
    let code = record.exit_code.filter(|c| *c != 0)?;
    let elapsed = record.finished_ms?.checked_sub(record.created_ms?)?;
    if record.reason.as_deref() != Some("exited") || elapsed > 2000 {
        return None;
    }
    let lines = output.lines().filter(|l| !l.trim().is_empty()).collect::<Vec<_>>();
    let tail = lines[lines.len().saturating_sub(5)..].join("\n");
    Some(if tail.is_empty() { format!("Exit code {code}") } else { format!("Exit code {code}\n{tail}") })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn listings_become_records_with_a_word_a_program_and_a_shown_title() {
        let list = json!({"terminals": [
            {"address": "t1", "argv": ["/bin/zsh"], "title": "\u{2733} Fix tests", "state": "live",
             "status": {"state": "working", "app": "claude-code"}},
            {"address": "t2", "argv": ["/bin/zsh"], "state": "live", "status": "idle"},
            {"address": "t3", "argv": ["vim"], "state": "live"},
        ]});
        let live = shape_listing(&list);
        assert_eq!(live["t1"].status(), Some("working"));
        assert_eq!(live["t1"].title, "Fix tests");
        assert!(live["t1"].program.agent);
        assert_eq!(live["t1"].program_name(), Some("Claude Code"));
        assert_eq!(live["t2"].status(), Some("idle"));
        assert!(live["t2"].program.shell);
        assert_eq!(live["t3"].status, None);
        assert_eq!(live["t3"].program_key(), Some("vim"));
    }

    #[test]
    fn a_finished_terminal_is_not_put_back_in_its_tab() {
        let record = |state: &str| TerminalRecord::read(&json!({ "state": state, "labels": { "herdr.space": "sp1", "herdr.tab": "tb1" } }));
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
        let mut record = TerminalRecord::read(&json!({"reason":"exited", "exit_code":127, "created_ms":1000, "finished_ms":3000}));
        assert_eq!(launch_failure(&record, "old\none\ntwo\nthree\nfour\nfive\n\n").as_deref(), Some("Exit code 127\none\ntwo\nthree\nfour\nfive"));
        assert_eq!(launch_failure(&record, "").as_deref(), Some("Exit code 127"));
        record.exit_code = Some(0);
        assert!(launch_failure(&record, "").is_none());
        record.exit_code = Some(1);
        record.finished_ms = Some(3001);
        assert!(launch_failure(&record, "").is_none());
        record.finished_ms = Some(999);
        assert!(launch_failure(&record, "").is_none());
        record.finished_ms = Some(2000);
        record.reason = Some("killed".into());
        assert!(launch_failure(&record, "").is_none());
        assert!(launch_failure(&TerminalRecord::default(), "").is_none());
    }
}
