//! The fake core against what was measured of herdr-core 0.1.22 (an isolated real core, `lab/exp1.py` in the Task C proof folder), and the one thing the app asks of it that no other
//! client does: typing into a terminal it does not show ([`Core::type_once`]).

use std::time::Duration;

use serde_json::{Value, json};

use crate::fake::{self, DEFAULT_SIZE, Options};
use crate::hc::{Core, error_kind};

fn display() -> Value {
    json!({ "fg": "#ffffff", "bg": "#000000", "cursor": "#ffffff" })
}

fn started(argv: &[&str]) -> (std::sync::Arc<Core>, fake::Fake, String) {
    let (core, fake) = fake::start(Options { machines: vec!["vps".into()], ..Options::default() }).expect("a fake core");
    let address = core.run(argv.iter().map(|a| (*a).to_owned()).collect(), Some("/".into()), json!({ "herdr.space": "sp1" }), None).expect("a terminal");
    (core, fake, address)
}

#[test]
fn a_terminal_is_as_small_as_its_smallest_viewer_and_a_viewer_at_its_own_size_changes_nothing() {
    let (core, fake, t) = started(&["sleep", "30"]);
    assert_eq!(fake.size(&t), DEFAULT_SIZE, "nobody views it: 200 by 120, as the real core measured");
    let a = core.attach(&t, 100, 30, display()).expect("attach");
    assert_eq!(fake.size(&t), (100, 30), "a viewer sets it to its own size");
    let b = core.attach_with_history(&t, 100, 30, 0, display()).expect("a second viewer at the same size");
    assert_eq!(fake.size(&t), (100, 30));
    assert_eq!(fake.size_changes(&t), vec![(100, 30)], "the second viewer, at the terminal's own size, did not resize it");
    core.detach(b.channel);
    let c = core.attach(&t, 60, 20, display()).expect("a smaller viewer");
    assert_eq!(fake.size(&t), (60, 20), "the smallest viewer wins for everybody");
    core.detach(c.channel);
    assert!(fake.wait_until(Duration::from_secs(2), |f| f.size(&t) == (100, 30)), "and it grows back when that viewer leaves");
    core.detach(a.channel);
    assert!(fake.wait_until(Duration::from_secs(2), |f| f.size(&t) == DEFAULT_SIZE && f.viewers(&t) == 0));
}

#[test]
fn type_once_types_at_the_terminals_own_size_without_a_resize_a_focus_frame_or_a_viewer_left_behind() {
    let (core, fake, t) = started(&["sleep", "30"]);
    let window = core.attach(&t, 120, 40, display()).expect("the window's own viewer");
    let before = fake.size_changes(&t);
    core.type_once(&t, 120, 40, display(), b"hello \xE2\x9C\x93\r").expect("typed");
    assert!(fake.wait_until(Duration::from_secs(2), |f| f.typed(&t) == b"hello \xE2\x9C\x93\r" && f.viewers(&t) == 1), "the bytes arrived, and only the window's viewer is left");
    assert_eq!(fake.size_changes(&t), before, "the program was not resized");
    assert_eq!(fake.focus_frames(&t), 0, "no focus frame: the terminal is not marked as looked at");
    assert_eq!(fake.attaches(), 2);
    core.detach(window.channel);
}

#[test]
fn type_once_on_a_terminal_nobody_views_uses_its_default_size_and_leaves_it_there() {
    let (core, fake, t) = started(&["sleep", "30"]);
    let (cols, rows) = fake.size(&t);
    core.type_once(&t, cols, rows, display(), b"x").expect("typed");
    assert!(fake.wait_until(Duration::from_secs(2), |f| f.typed(&t) == b"x" && f.viewers(&t) == 0));
    assert!(fake.size_changes(&t).is_empty(), "a viewer at the terminal's own size never resized it: {:?}", fake.size_changes(&t));
}

#[test]
fn type_once_says_why_it_could_not_type() {
    let (core, fake, t) = started(&["sleep", "30"]);
    let missing = core.type_once("t99", 80, 24, display(), b"x").unwrap_err();
    assert_eq!(error_kind(&missing), Some("not_found"));
    core.call("terminal.kill", json!({ "terminal": t })).expect("kill");
    let finished = core.type_once(&t, 80, 24, display(), b"x").unwrap_err();
    assert_eq!(error_kind(&finished), Some("finished"));
    fake.add_terminal("vps/t1", &["claude"], "/srv", json!({}));
    fake.machine_down("vps", "the connection to vps dropped: Connection reset by peer");
    let down = core.type_once("vps/t1", 80, 24, display(), b"x").unwrap_err();
    assert_eq!(error_kind(&down), Some("unavailable"));
    assert!(format!("{down:#}").contains("the connection to vps dropped"), "the core's own words are the error: {down:#}");
    assert!(fake.typed("vps/t1").is_empty());
    fake.machine_up("vps");
    core.type_once("vps/t1", 80, 24, display(), b"typed there").expect("a remote terminal is typed into the same way");
    assert!(fake.wait_until(Duration::from_secs(2), |f| f.typed("vps/t1") == b"typed there"));
}

#[test]
fn a_program_that_runs_is_typed_what_the_viewer_sent_and_reports_itself_once_it_is_up() {
    let (core, fake) = fake::start(Options { ready: "READY".into(), report: Some("claude".into()), ..Options::default() }).expect("a fake core");
    let address = core.run(vec!["sh".into(), "-c".into(), "echo READY; read line; echo got:$line".into()], Some("/".into()), json!({}), None).expect("a terminal");
    assert!(fake.wait_until(Duration::from_secs(5), |f| f.live()["terminals"][0]["reported"] == true), "the report follows the program's own output");
    assert_eq!(fake.live()["terminals"][0]["status"]["app"], "claude");
    core.type_once(&address, 200, 120, display(), b"hi there\n").expect("typed");
    assert!(fake.wait_until(Duration::from_secs(5), |f| f.screen(&address).contains("got:hi there")), "the program read exactly what was typed: {}", fake.screen(&address));
}

/// What a program painted is what a watch-only viewer is first given: its text and its modes, read without typing, resizing or staying (the core's `observe` attach, measured in `lab/exp1.out`
/// of the "blocked" proof folder: a real herdr-core 0.1.22 paints the modes (`?2004h`, `?1049h`) before the text).
#[test]
fn observe_paint_gives_what_a_new_viewer_is_painted_without_typing_resizing_or_staying() {
    let (core, fake, t) = started(&["sleep", "30"]);
    fake.drive(&t, b"\x1b[?2004h\x1b[H\x1b[2J> hello".to_vec(), |_| Vec::new());
    let window = core.attach(&t, 120, 40, display()).expect("the window's own viewer");
    let (sizes, attaches) = (fake.size_changes(&t), fake.attaches());
    let paint = core.observe_paint(&t, 120, 40, display()).expect("a paint");
    assert_eq!(paint, b"\x1b[?2004h\x1b[H\x1b[2J> hello");
    assert_eq!(fake.attaches(), attaches + 1);
    assert_eq!(fake.viewers(&t), 1, "the watcher never counted as a viewer: only the window's is there");
    assert_eq!(fake.size_changes(&t), sizes, "it did not resize the program");
    assert!(fake.typed(&t).is_empty() && fake.focus_frames(&t) == 0, "it typed nothing and sent no focus frame");
    core.detach(window.channel);
}

#[test]
fn observe_paint_of_a_terminal_that_is_gone_is_the_cores_own_error() {
    let (core, _fake) = fake::start(Options::default()).expect("a fake core");
    let err = core.observe_paint("t99", 80, 24, display()).expect_err("there is no such terminal");
    assert_eq!(error_kind(&err), Some("not_found"));
}
