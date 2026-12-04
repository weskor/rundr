//! The stress scenes (`perf-…`): the window at a size no one has by hand, for `rundr --scene NAME --measure` (`measure.rs`, `docs/architecture.md`, "Performance"). Each is generated in a loop, from fixed values, and
//! comes with a workload: the input a script gives it, or a function that changes the state at every frame (the drive), so every frame measured is a frame that did work. Nothing here is checked in as data.
//! A scene that is not a stress scene has no workload: it is still, and `drive` does nothing.

use super::*;
use std::cell::RefCell;

pub use rundr_perf::measure::Workload;

/// The stress scenes and the motion and frame-time scenes of the proof folders.
pub const SCENES: &[super::Scene] = &[
    ("frame-times", frame_times),
    ("motion-toast", motion_toast),
    ("motion-status", motion_status),
    ("motion-results", motion_results),
    ("perf-review-unified", review_unified),
    ("perf-review-split", review_split),
    ("perf-tree-filter", tree_filter),
    ("perf-walk-read", walk_read),
    ("perf-overview-threads", overview_threads),
    ("perf-sidebar", sidebar),
    ("perf-grid", grid),
    ("perf-palette", palette),
    ("perf-automations", super::automations::stress),
    ("perf-automations-history", super::automations::stress_history),
];

/// Lists them in the window's tables (a developer build's: a release build has none of them).
pub fn register(r: &mut crate::hosts::Registry) {
    for (name, build) in SCENES {
        r.scene(name, *build);
    }
}

/// The workload of the stress scene `name`.
pub fn workload(name: &str) -> Option<Workload> {
    Some(match name {
        "perf-review-unified" | "perf-review-split" | "perf-overview-threads" => Workload { frames: 300, script: scroll_script, size: None },
        "perf-tree-filter" => Workload { frames: 240, script: |n| typing_script(n, "src/d04/m042", 3, Some("change-tree-filter")), size: None },
        "perf-walk-read" => Workload { frames: 240, script: read_script, size: None },
        "perf-sidebar" | "perf-grid" => Workload { frames: 240, script: |_| "[]".to_owned(), size: (name == "perf-grid").then_some("1886x1280") },
        "perf-palette" => Workload { frames: 240, script: |n| typing_script(n, "go to space 9", 2, None), size: None },
        "perf-automations" | "perf-automations-history" => Workload { frames: 300, script: if name == "perf-automations" { |n| wheel_script(n, "auto-list-scroll") } else { |n| wheel_script(n, "autos-history-scroll") }, size: None },
        _ => return None,
    })
}

type Drive = Box<dyn FnMut(&mut Rundr, u64, f64) -> bool>;

thread_local! {
    /// What changes the state at each frame of the scene that was set up: `(state, frame, seconds on the window's clock) -> whether it changed`.
    static DRIVE: RefCell<Option<(u64, Drive)>> = const { RefCell::new(None) };
}

/// Sets what changes the state at each frame of this run.
pub(super) fn set_drive(f: impl FnMut(&mut Rundr, u64, f64) -> bool + 'static) {
    DRIVE.with_borrow_mut(|d| *d = Some((0, Box::new(f))));
}

/// The window's poll, once a frame: the drive of a stress scene changes the state and says whether it did. Nothing else ever has one, so a window that is not a stress scene pays a thread-local read.
pub fn drive(s: &mut Rundr, t: f64) -> bool {
    // Taken out while it runs: it may reach the state, which never reaches it.
    let Some((frame, mut f)) = DRIVE.with_borrow_mut(Option::take) else { return false };
    let changed = f(s, frame, t);
    DRIVE.with_borrow_mut(|d| *d = Some((frame + 1, f)));
    changed
}

// ---- the scripts ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------

/// The time of frame `k` at 120 frames a second, a hair early so the event is in that frame and not the next.
fn at(k: usize) -> f64 {
    (k as f64 / 120.0 - 1e-6).max(0.0)
}

fn script(events: Vec<serde_json::Value>) -> String {
    serde_json::Value::Array(events).to_string()
}

/// Scrolling a long page: the wheel at every frame, a held `ctrl-d` (half a page) at every fifth, and back up after a hundred frames.
fn scroll_script(frames: usize) -> String {
    script((1..frames).map(|k| {
        let up = (k / 100) % 2 == 1;
        if k % 5 == 0 { json!({ "t": at(k), "type": "key", "name": if up { "u" } else { "d" }, "ctrl": true, "repeat": true }) } else { json!({ "t": at(k), "type": "wheel", "x": 760, "y": 420, "dy": if up { 96 } else { -96 } }) }
    }).collect())
}

/// A scroller, by its key: the wheel at every frame, down, then up.
fn wheel_script(frames: usize, key: &str) -> String {
    script((1..frames).map(|k| json!({ "t": at(k), "type": "wheel", "key": key, "dy": if (k / 100) % 2 == 1 { 96 } else { -96 } })).collect())
}

/// Typing `typed` a character a frame, then deleting it, over and over (after `first` frames, and a tap on `focus` where the field has to be given the keyboard).
fn typing_script(frames: usize, typed: &str, first: usize, focus: Option<&str>) -> String {
    let mut events: Vec<serde_json::Value> = focus.map(|key| json!({ "t": 0.0, "type": "tap", "key": key })).into_iter().collect();
    let n = typed.len();
    let mut k = first;
    while k + 2 * n < frames {
        events.extend(typed.chars().enumerate().map(|(i, c)| json!({ "t": at(k + i), "type": "type", "text": c.to_string() })));
        events.extend((0..n).map(|i| json!({ "t": at(k + n + i), "type": "key", "name": "Backspace" })));
        k += 2 * n + 2;
    }
    script(events)
}

/// Reading a long walkthrough: the page scrolls at every frame, and every tenth the step changes, forward and back, so a step with the large diagram is in front half the time.
fn read_script(frames: usize) -> String {
    let mut events = Vec::new();
    for k in 1..frames {
        if k % 10 == 0 {
            events.push(json!({ "t": at(k), "type": "key", "name": if (k / 10) % 2 == 1 { "l" } else { "h" } }));
        } else {
            events.push(json!({ "t": at(k), "type": "wheel", "x": 760, "y": 420, "dy": if (k / 60) % 2 == 1 { 64 } else { -64 } }));
        }
    }
    script(events)
}

// ---- the Changes view ----------------------------------------------------------------------------------------------------------------------------------------------------------------------

/// 200 files of 50 changed lines each (10,000 lines) in Review, unified, scrolled by a script.
pub fn review_unified(s: &mut Rundr) {
    use crate::change::ChangeView;
    change_space(s, 3);
    s.changes.insert("sp1".into(), ChangeView::ready(1, rundr_change::fixture_stress::lines(200, 50), None));
}

/// The same change in the split layout.
pub fn review_split(s: &mut Rundr) {
    use crate::change::ChangeView;
    change_space(s, 2);
    s.settings.change_layout = rundr_settings::ChangeLayout::Split;
    let mut v = ChangeView::new(1);
    v.fit_layout(rundr_settings::ChangeLayout::Split, 0.0);
    v.fill(rundr_change::fixture_stress::lines(200, 50), None);
    s.changes.insert("sp1".into(), v);
}

/// 5,000 files of one changed line each: the file tree, its filter typed into by a script.
pub fn tree_filter(s: &mut Rundr) {
    use crate::change::ChangeView;
    change_space(s, 3);
    s.changes.insert("sp1".into(), ChangeView::ready(1, rundr_change::fixture_stress::tree(5000), None));
}

/// A walkthrough of 40 steps, the first with a large flowchart, in the Read layout.
pub fn walk_read(s: &mut Rundr) {
    use crate::change::ChangeView;
    change_space(s, 3);
    s.settings.walk_layout = Settings::default().walk_layout;
    let mut v = ChangeView::ready(1, rundr_change::fixture_stress::read_loaded(), None);
    v.install_walkthrough(Some(rundr_change::fixture_stress::walk(40)));
    v.lesson.walk.step = 0;
    in_player(s, v);
}

/// The Overview of a request with 400 threads of discussion.
pub fn overview_threads(s: &mut Rundr) {
    use crate::change::ChangeView;
    use rundr_change::{discuss::Talk, fixture_overview, fixture_stress};
    use rundr_explain::forge::{Checks, Review};
    use rundr_explain::model::Forge;
    change_space(s, 3);
    let now = rundr_core::model::now_ms();
    let loaded = fixture_stress::lines(200, 50);
    let index = loaded.index.clone();
    let (discussions, placements) = fixture_stress::threads(now, &index, 400);
    let range = (index.base.clone(), index.head.clone());
    found(s, "sp1", request(Forge::Gitlab, 565, "Carry the section git prints after the second @@", "acme/rundr", Checks::Running, Review::ChangesRequested, "main"));
    s.requests.talks.insert("sp1".into(), Talk::new(discussions, placements, Some(range)));
    s.changes.insert("sp1".into(), ChangeView::ready(1, loaded, None));
    s.sync_talks();
    s.requests.details.insert("sp1".into(), crate::requests::Detail::new(rundr_change::request::Fetch::Ready, Some(fixture_overview::details(now))));
    in_overview(s);
}

// ---- the window --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------

const WORDS: [&str; 4] = ["working", "blocked", "done", "idle"];

/// What the core says of agent `address` now: its record's word and report, and the model's.
fn say(s: &mut Rundr, address: &str, word: &str) {
    s.model.set_word(address, Some(word.into()), Some("claude-code".into()), true);
    if let Some(record) = s.live.get_mut(address) {
        record["status"] = json!(word);
        record["report"] = json!({ "state": word, "app": "claude-code" });
    }
}

/// 40 spaces and 60 agents (a second tab in twenty of the spaces) whose statuses change at every frame: the sidebar's rows and its Agents list are rebuilt for ten of them each time.
pub fn sidebar(s: &mut Rundr) {
    base(s);
    let records: Vec<serde_json::Value> = (0..60)
        .map(|i| json!({ "address": format!("t{i}"), "argv": ["/bin/zsh"], "title": format!("Task {i}: fix the failing test in module {}", i % 17), "state": "live", "status": { "state": WORDS[i % 4], "app": "claude-code" } }))
        .collect();
    listing(s, json!(records));
    for i in 0..40 {
        let (space, tab, pane, address) = (format!("sp{i}"), format!("tab{i}"), format!("p{i}"), format!("t{i}"));
        s.model.add_space(&space, &format!("project-{i}"), &format!("/work/project-{i}"), Tab::new(&tab, "main", &pane, &address));
        repo(s, &address, &format!("/work/project-{i}"), &format!("/work/project-{i}"), &format!("feature/part-{}", i % 9));
        if i < 20 {
            let (tab, pane, address) = (format!("tab{}", 40 + i), format!("p{}", 40 + i), format!("t{}", 40 + i));
            s.model.add_tab(&space, Tab::new(&tab, "agent", &pane, &address));
        }
    }
    for i in 0..60 {
        say(s, &format!("t{i}"), WORDS[i % 4]);
    }
    s.model.active = Some("sp0".into());
    screen(s, "p0", "t0", TESTS);
    focus(s, "p0");
    set_drive(|s, frame, _| {
        for j in 0..10u64 {
            let i = ((frame * 7 + j * 6) % 60) as usize;
            say(s, &format!("t{i}"), WORDS[((frame + j) % 4) as usize]);
        }
        true
    });
}

/// One terminal whose whole grid (the window is made big enough for 200 by 60) is coloured text that changes at every frame: the terminal renderer's CPU path, the screen read and its quads.
pub fn grid(s: &mut Rundr) {
    one_pane(s);
    screen(s, "p1", "t1", "");
    focus(s, "p1");
    set_drive(|s, frame, _| {
        let Some(slot) = s.terms.get("p1") else { return false };
        let (cols, rows) = slot.term.size();
        let mut bytes = String::with_capacity(cols as usize * rows as usize * 4);
        bytes.push_str("\x1b[H");
        for row in 0..rows as u64 {
            for chunk in 0..(cols as u64).div_ceil(5) {
                let colour = (row * 7 + chunk * 3 + frame) % 216 + 16;
                let bold = if (row + chunk + frame) % 5 == 0 { "1;" } else { "" };
                bytes.push_str(&format!("\x1b[{bold}38;5;{colour}m"));
                bytes.extend((0..5).map(|k| char::from(b'a' + ((row + chunk * 5 + k + frame) % 26) as u8)));
            }
            if row + 1 < rows as u64 {
                bytes.push_str("\r\n");
            }
        }
        slot.term.write(bytes.as_bytes());
        true
    });
}

/// The palette over two panes with 2,000 more commands to rank: [`palette_extra`], a script types into it.
pub fn palette(s: &mut Rundr) {
    super::palette(s);
    EXTRA_COMMANDS.set(2_000);
}

thread_local! {
    static EXTRA_COMMANDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many commands a stress scene adds to the palette (none anywhere else): `go to space N`.
pub fn palette_extra() -> usize {
    EXTRA_COMMANDS.get()
}

// ---- motion: what the window does when the world changes under it --------------------------------------------------------------------------------------------------------------------------

/// Does `change` once, at the first frame after `at` seconds on the window's clock.
fn once_at(at: f64, change: impl Fn(&mut Rundr) + 'static) {
    let done = std::cell::Cell::new(false);
    set_drive(move |s, _, t| {
        if t < at || done.replace(true) {
            return false;
        }
        change(s);
        true
    });
}

/// A toast that arrives at 0.3 s (nothing caused it: a copy finished): the first frames after it came, and when it times out and leaves.
pub fn motion_toast(s: &mut Rundr) {
    two_panes(s);
    once_at(0.3, |s| s.toast("Copied", "The path is on the clipboard.", false, None));
}

/// An agent's status changes at 0.3 s (the one that worked finished): its sidebar row, its tab and the Agents list.
pub fn motion_status(s: &mut Rundr) {
    waiting(s);
    once_at(0.3, |s| say(s, "t1", "done"));
}

/// A list of results lands at 0.26 s, a hair after its skeleton began to show: the skeleton is held for its minimum and then gives way to the rows at once.
pub fn motion_results(s: &mut Rundr) {
    s.machine_add.hosts = None;
    super::with_machines(s);
    s.open_overlay(super::Overlay::AddMachine);
    once_at(0.26, |s| {
        s.machine_add.hosts = Some(crate::machine_add::parse_config("Host vps\n  HostName 203.0.113.7\n  User deploy\nHost mini\n  HostName mini.local\nHost box\n  HostName 192.168.1.20\n  User wes\n"));
    });
}

/// The window with the frame-time overlay on over a second of frames made up for it (a headless run reports none of its own).
pub fn frame_times(s: &mut Rundr) {
    waiting(s);
    rundr_perf::frames::fill_for_scene();
}
