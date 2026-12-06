//! Boards the scenes and the tests draw, built from fixed values: no engine, no file. The instant is [`NOW`]; the terminals are `t1` and `t2` (the window's scenes put them in two spaces).

use std::collections::BTreeMap;
use std::sync::Arc;

use rundr_automations::boardfiles::BoardFiles;
use rundr_board::{Actor, Hold, Ms, Overlap, Place, Places, Snapshot, TaskRow, TaskState};

/// 2026-09-14T10:00:00Z: the instant every scene is drawn at.
pub const NOW: Ms = 1_789_380_000_000;
pub const MIN: Ms = 60_000;
pub const HOUR: Ms = 60 * MIN;

pub fn person() -> Actor {
    Actor::person("wes")
}

pub fn agent(profile: &str, terminal: &str) -> Actor {
    Actor::agent("wes", profile, Some(terminal.to_owned()))
}

/// A task as the snapshot lists it, `created` ago, last changed and last posted to `changed` ago, owned by the person; the rest is the caller's.
pub fn task(id: &str, title: &str, state: TaskState, created: Ms, changed: Ms) -> TaskRow {
    TaskRow {
        id: id.to_owned(),
        channel: "work".to_owned(),
        title: title.to_owned(),
        state,
        owner: person(),
        assigned: None,
        holder: None,
        until: None,
        needs: Vec::new(),
        waiting_on: Vec::new(),
        hold: None,
        outcome: None,
        labels: BTreeMap::new(),
        created_at: NOW - created,
        changed_at: NOW - changed,
        claimed_at: None,
        last_post_at: NOW - changed,
        replies: 0,
        epoch: 0,
        proposed: false,
        text_by: None,
    }
}

pub fn claimed(id: &str, title: &str, by: Actor, left: Ms, changed: Ms) -> TaskRow {
    TaskRow { holder: Some(by), until: Some(NOW + left), claimed_at: Some(NOW - 2 * HOUR), ..task(id, title, TaskState::Claimed, 3 * HOUR, changed) }
}

pub fn labelled(mut t: TaskRow, labels: &[(&str, &str)]) -> TaskRow {
    t.labels.extend(labels.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())));
    t
}

pub fn with_state_label(mut t: TaskRow) -> TaskRow {
    t.labels.insert("board.task".to_owned(), t.state.word().to_owned());
    t
}

pub fn snapshot(tasks: Vec<TaskRow>) -> Snapshot {
    Snapshot { cursor: tasks.len().to_string(), at: NOW, tasks: tasks.into_iter().map(with_state_label).collect(), omitted: 0 }
}

fn files(snapshot: Snapshot, places: Option<Places>) -> BoardFiles {
    BoardFiles { snapshot: Some(Arc::new(snapshot)), places: places.map(Arc::new), ..Default::default() }
}

/// The core's list of the two terminals the holders write from (`t1` in rundr, `t2` in herdr-core), made hours before the claims, as a live core says them.
pub fn terminals() -> serde_json::Value {
    let live = |address: &str, app: &str, title: &str| serde_json::json!({ "address": address, "argv": [app], "title": title, "state": "live", "status": { "state": "working", "app": app }, "created_ms": NOW - 5 * HOUR });
    serde_json::json!([live("t1", "claude-code", "Fix the failing palette test"), live("t2", "omp", "Remove the old toast code")])
}

/// When the engine was last seen, in a scene where it is gone.
pub const ENGINE_LAST_SEEN: Ms = NOW - 2 * HOUR;

/// A board with nothing on it.
pub fn empty() -> BoardFiles {
    files(snapshot(Vec::new()), None)
}

/// A claim of the two agents, in two spaces: the folder and branch the engine writes at a claim.
fn working(id: &str, title: &str, by: Actor, left: Ms, folder: &str, branch: &str) -> TaskRow {
    labelled(claimed(id, title, by, left, 7 * MIN), &[("rundr.folder", folder), ("rundr.branch", branch)])
}

/// Every state: two holders in two spaces, a task held for the person, a chain that waits, labels, and the finished.
pub fn every_state() -> BoardFiles {
    let mut held = task("7", "Migrate the sessions table to the new key", TaskState::Blocked, 5 * HOUR, 40 * MIN);
    held.hold = Some(Hold { kind: Some("needs_input".to_owned()), reason: "Which column should keep the old ids: `legacy_id` or a second table?".to_owned() });
    held.owner = agent("claude", "t1");
    let mut assigned = labelled(task("8", "Write the changelog entry for the board page", TaskState::Ready, 2 * HOUR, HOUR), &[("area", "docs")]);
    assigned.assigned = Some(Actor::from_id("local:user:wes+claude").expect("an agent's id"));
    let ready = labelled(task("9", "Add a keymap export to Settings", TaskState::Ready, 2 * HOUR, 90 * MIN), &[("area", "settings"), ("kind", "feature")]);
    let mut docs = task("10", "Update the docs for the keymap export", TaskState::Waiting, 2 * HOUR, 90 * MIN);
    (docs.needs, docs.waiting_on) = (vec!["8".to_owned()], vec!["8".to_owned()]);
    let mut release = task("11", "Cut the 0.4 release", TaskState::Waiting, 90 * MIN, 90 * MIN);
    (release.needs, release.waiting_on) = (vec!["9".to_owned(), "10".to_owned()], vec!["9".to_owned(), "10".to_owned()]);
    let mut announce = task("12", "Announce the release", TaskState::Waiting, 80 * MIN, 80 * MIN);
    (announce.needs, announce.waiting_on) = (vec!["11".to_owned()], vec!["11".to_owned()]);
    let mut merged = task("1", "Rename the sidebar section", TaskState::Completed, 30 * HOUR, 26 * HOUR);
    merged.outcome = Some("Merged as !142".to_owned());
    let mut broken = task("2", "Bump the vendored rune", TaskState::Failed, 28 * HOUR, 20 * HOUR);
    broken.outcome = Some("cargo update broke the link step on macOS".to_owned());
    let mut dropped = task("4", "Try a new tab strip", TaskState::Canceled, 12 * HOUR, 6 * HOUR);
    dropped.outcome = Some("Superseded by #5".to_owned());
    let tasks = vec![
        merged,
        broken,
        working("3", "Fix the failing palette test", agent("claude", "t1"), 12 * MIN, "/work/rundr", "design-system-kit"),
        dropped,
        working("5", "Remove the old toast code", agent("omp", "t2"), 45_000, "/work/herdr-core", "attach-credits"),
        held,
        assigned,
        ready,
        docs,
        release,
        announce,
    ];
    files(snapshot(tasks), None)
}

/// Tasks the agents made: three that wait for the person to let them through (one of them behind another, one made of a message a second agent wrote), one a person let through, one an agent kept for
/// itself, two of the person's (one behind a proposal), and a claim.
pub fn proposed() -> BoardFiles {
    let by = |t: TaskRow, who: Actor| TaskRow { owner: who, ..t };
    let proposal = |t: TaskRow, who: Actor| TaskRow { proposed: true, ..by(t, who) };
    let first = proposal(task("14", "Delete the old toast stack and its tests", TaskState::Ready, 50 * MIN, 50 * MIN), agent("claude", "t1"));
    let mut then = proposal(task("15", "Update the docs for the toast removal", TaskState::Waiting, 48 * MIN, 48 * MIN), agent("claude", "t1"));
    (then.needs, then.waiting_on) = (vec!["14".to_owned()], vec!["14".to_owned()]);
    let mut of_another = proposal(task("16", "Pin the toast crate to the last release", TaskState::Ready, 40 * MIN, 40 * MIN), agent("omp", "t2"));
    of_another.text_by = Some(agent("claude", "t1"));
    let mut behind = task("17", "Announce the toast removal", TaskState::Waiting, 35 * MIN, 35 * MIN);
    (behind.needs, behind.waiting_on) = (vec!["14".to_owned()], vec!["14".to_owned()]);
    let mut kept = by(task("13", "Bump the lockfile", TaskState::Ready, 2 * HOUR, 2 * HOUR), agent("omp", "t2"));
    kept.assigned = Some(agent("omp", "t2"));
    let tasks = vec![
        working("3", "Fix the failing palette test", agent("claude", "t1"), 12 * MIN, "/work/rundr", "design-system-kit"),
        by(labelled(task("12", "Rotate the staging keys", TaskState::Ready, 3 * HOUR, 3 * HOUR), &[("area", "ops")]), agent("claude", "t1")),
        kept,
        task("11", "Add a keymap export to Settings", TaskState::Ready, 4 * HOUR, 4 * HOUR),
        first,
        then,
        of_another,
        behind,
    ];
    files(snapshot(tasks), None)
}

/// What goes wrong: a lease that ran out, a hold that waits for an approval, a terminal that is gone.
pub fn stalled() -> BoardFiles {
    let mut approval = task("6", "Publish the crate to the registry", TaskState::Blocked, 4 * HOUR, 25 * MIN);
    approval.hold = Some(Hold { kind: Some("awaiting_approval".to_owned()), reason: "Run `cargo publish`? It cannot be undone.".to_owned() });
    approval.owner = agent("omp", "t2");
    let tasks = vec![
        working("3", "Fix the failing palette test", agent("claude", "t1"), -3 * MIN, "/work/rundr", "design-system-kit"),
        working("5", "Remove the old toast code", agent("omp", "t9"), 20 * MIN, "/work/herdr-core", "attach-credits"),
        approval,
        task("8", "Write the changelog entry", TaskState::Ready, 2 * HOUR, HOUR),
    ];
    files(snapshot(tasks), None)
}

/// [`every_state`] with what each claimed task changed in its worktree, and two that touched the same files.
pub fn with_places() -> BoardFiles {
    let mut board = every_state();
    let place = |task: &str, folder: &str, branch: &str, (files, insertions, deletions, uncommitted): (u32, u32, u32, u32), overlaps: Vec<Overlap>| Place { task: task.to_owned(), folder: folder.to_owned(), branch: Some(branch.to_owned()), base: "main".to_owned(), files, insertions, deletions, uncommitted, at: NOW, overlaps, ..Place::default() };
    let shared: Vec<String> = ["crates/rundr-ui/src/toast.rs", "app/src/toasts.rs", "app/src/views/toasts.rs"].map(str::to_owned).to_vec();
    board.places = Some(Arc::new(Places {
        at: NOW,
        places: vec![
            place("3", "/work/rundr", "design-system-kit", (7, 312, 41, 0), vec![Overlap { task: "5".to_owned(), files: shared.clone(), more: 0 }]),
            // An agent that has committed nothing yet: no lines, only how many files.
            place("5", "/work/herdr-core", "attach-credits", (14, 0, 0, 14), vec![Overlap { task: "3".to_owned(), files: shared, more: 0 }]),
        ],
    }));
    board
}

/// A board of `n` tasks, every state in turn, for the stress scene: a few held, a tenth claimed, the rest ready, waiting and finished.
pub fn stress(n: usize) -> BoardFiles {
    let mut tasks = Vec::with_capacity(n);
    for i in 0..n {
        let id = (i + 1).to_string();
        let age = ((n - i) as Ms) * 7 * MIN;
        let title = format!("Task {id}: {}", ["rename a command in the palette", "move the toast stack under the titlebar", "give the Files pane a keyboard cursor", "make the walkthrough rail scroll to the step"][i % 4]);
        let t = match i % 10 {
            0 => working(&id, &title, agent(["claude", "omp"][i / 10 % 2], "t1"), (i as Ms % 14 + 1) * MIN, "/work/rundr", "design-system-kit"),
            1 if i % 20 == 1 => {
                let mut t = task(&id, &title, TaskState::Blocked, age, age / 2);
                t.hold = Some(Hold { kind: Some("needs_input".to_owned()), reason: "Which of the two should win?".to_owned() });
                t
            }
            2..=4 => labelled(task(&id, &title, TaskState::Ready, age, age / 2), &[("area", ["ui", "core", "docs"][i % 3])]),
            5 | 6 => {
                let mut t = task(&id, &title, TaskState::Waiting, age, age / 2);
                let before = (i - 1).to_string();
                (t.needs, t.waiting_on) = (vec![before.clone()], vec![before]);
                t
            }
            _ => {
                let mut t = task(&id, &title, if i % 3 == 0 { TaskState::Failed } else { TaskState::Completed }, age, age / 3);
                t.outcome = Some("Merged".to_owned());
                t
            }
        };
        tasks.push(t);
    }
    files(snapshot(tasks), None)
}

/// What an agent or another machine may write: a 300-character label, a title and a hold's reason with line breaks, a bidirectional override, a file name with a line break, a profile of 80
/// characters, a branch as long. Every one of them is shown as plain words on one line, cut where it does not fit.
pub fn hostile() -> BoardFiles {
    let long_profile = "an-agent-profile-with-a-very-long-name-that-nobody-would-choose-and-an-agent-may-write-";
    let long_label = format!("notes={}", "a pasted paragraph of text that goes on and on ".repeat(7));
    let mut held = task("21", "Rotate the keys\nthen delete the old ones\r\nand tell nobody", TaskState::Blocked, 5 * HOUR, 40 * MIN);
    held.hold = Some(Hold { kind: Some("needs_input".to_owned()), reason: "Which one?\nThe first line is a lie\u{7}\u{1b}[31m and the second is \u{202e}txet desrever".to_owned() });
    let mut claim = labelled(claimed("22", "Fix the failing palette test \u{202e}gnp.exe", agent(long_profile, "t1"), 12 * MIN, 7 * MIN), &[("rundr.folder", "/work/rundr"), ("rundr.branch", "feature/a-branch-name-that-is-as-long-as-the-profile-and-longer-still-for-no-good-reason")]);
    claim.labels.insert(long_label, String::new());
    claim.labels.insert("kind".to_owned(), "feature".to_owned());
    claim.labels.insert("area".to_owned(), "docs\nand\nmore".to_owned());
    claim.labels.insert("board.task".to_owned(), "claimed".to_owned());
    let mut done = task("23", "Ship it", TaskState::Completed, 9 * HOUR, 8 * HOUR);
    done.outcome = Some("Merged\nas !142\u{2067}".to_owned());
    let board = vec![held, claim, done];
    let mut files = files(snapshot(board), None);
    let shared: Vec<String> = ["crates/ui/src/a.rs", "crates/ui/src/a.rs", "docs/odd\nname.md", "app/src/b.rs"].map(str::to_owned).to_vec();
    let place = |task: &str, other: &str| Place { task: task.to_owned(), folder: "/work/rundr".to_owned(), branch: Some("feature/a-branch-name-that-is-as-long-as-the-profile-and-longer-still-for-no-good-reason".to_owned()), base: "main".to_owned(), files: 4, insertions: 31, deletions: 7, uncommitted: 2_000, more_untracked: true, at: NOW, overlaps: vec![Overlap { task: other.to_owned(), files: shared.clone(), more: 0 }, Overlap { task: "30".to_owned(), files: shared.clone(), more: 2 }] };
    files.places = Some(Arc::new(Places { at: NOW, places: vec![place("22", "21")] }));
    // Two rows a newer rundr wrote that this window cannot read.
    files.snapshot_trouble = rundr_automations::boardfiles::Trouble { error: None, unread: 2, why: Some("unknown variant `review`, expected one of `waiting`, `ready`, `claimed`, `blocked`, `completed`, `failed`, `canceled`".to_owned()) };
    files
}
