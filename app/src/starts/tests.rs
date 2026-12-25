//! Starting a terminal never waits for herdr-core: against the fake core made slow, or made to never answer, every command that starts a terminal returns at once with its pane in the window, what is typed
//! into the pane goes to its terminal when the core answers in time and is let go when it does not, and a pane closed while it starts leaves no terminal behind. A window test
//! (`docs/architecture.md`, "Testing"): the handlers are timed, over a real client of the fake core. The window's own clock is passed in (`starts_tick`), the core's is real.

use std::time::{Duration, Instant};

use rune::{AppSpec, Key, KeyEvent, Mods, Tx};
use rundr_core::fake::{self, Fake, Options, RunReply};
use rundr_shell::start::{NOT_SENT, SLOW_AFTER, State};
use rundr_testkit::tmp::Tmp;
use serde_json::{Value, json};

use crate::state::{Host, Rundr};

/// How long a handler may take to put its pane in the window and hand the request to a worker: "a few ms", with room for a loaded machine.
const AT_ONCE: Duration = Duration::from_millis(50);

fn no_state() -> Rundr {
    unreachable!("the window under test is given its state")
}

/// A window over a scene's spaces, connected to a fake core whose `terminal.run` answers as `reply` says.
fn world(reply: RunReply) -> (Rundr, Fake, Tmp) {
    let home = Tmp::new("starts");
    rundr_settings::set_test_home(home.to_path_buf());
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), no_state, crate::views::view));
    let mut s = Rundr::new(Host { handle: app.handle() });
    let (_, build) = crate::scenes::table().iter().find(|(n, _)| *n == "automations-empty").expect("the scene");
    build(&mut s);
    let (core, fake) = fake::start(Options { run_reply: reply, ..Options::default() }).expect("a fake core");
    s.link.core = Some(core);
    s.link.documents.entry(String::new()).or_default().available = true;
    fake.add_terminal("t1", &["sh"], "/work/rundr", json!({ "herdr.space": "sp1", "herdr.tab": "tab1" }));
    s.known.live = rundr_core::listing::shape_listing(&fake.live());
    (s, fake, home)
}

/// The pane a command made, from its reply.
fn run(s: &mut Rundr, name: &str, args: Value) -> String {
    let reply = s.run_as(name, args, true, &mut Tx::default());
    assert_eq!(reply["error"], Value::Null, "{name}: {reply}");
    assert_eq!(reply["pending"], json!(true), "{name} says the terminal is on its way: {reply}");
    reply["pane"].as_str().expect("the pane").to_owned()
}

fn type_text(s: &mut Rundr, pane: &str, text: &str) {
    for c in text.chars() {
        let key = if c == '\n' { Key::Enter } else { Key::Text(c.to_string()) };
        assert!(s.start_key(pane, &KeyEvent { key, mods: Mods::default() }, &mut Tx::default()), "the pane takes the key");
    }
}

/// A plain function key is a program's: in a pane that is still starting F6 is held like any other key (the pane says it was not sent); only Ctrl+F6 is the window's, as in a terminal.
#[test]
fn f6_in_a_starting_pane_is_not_the_windows_region_move() {
    let (mut s, _fake, _home) = world(RunReply::Never);
    let pane = run(&mut s, "tab.new", json!({}));
    let f6 = |ctrl| KeyEvent { key: Key::Function(6), mods: Mods { ctrl, ..Mods::default() } };
    assert!(s.start_key(&pane, &f6(false), &mut Tx::default()), "F6 is taken by the pane: not held, and said so");
    assert!(!s.start_key(&pane, &f6(true), &mut Tx::default()), "Ctrl+F6 goes on to the window");
}

fn is_starting(s: &Rundr, pane: &str) -> bool {
    rundr_shell::starts::is_starting(&s.model, pane)
}

#[test]
fn every_command_that_starts_a_terminal_returns_at_once_whatever_the_core_does() {
    for reply in [RunReply::After(Duration::from_secs(3)), RunReply::Never] {
        let (mut s, _fake, _home) = world(reply);
        let commands = [
            ("tab.new", json!({})),
            ("space.new", json!({ "folder": "/work/x" })),
            ("pane.split", json!({ "direction": "right" })),
            ("terminal.open", json!({})),
            ("terminal.open", json!({ "place": "down" })),
            ("tab.new", json!({ "argv": ["rundr-no-such-agent"], "task": "go" })),
        ];
        for (name, args) in commands {
            let at = Instant::now();
            let pane = run(&mut s, name, args);
            assert!(at.elapsed() < AT_ONCE, "{name} took {:?} against {reply:?}", at.elapsed());
            assert!(is_starting(&s, &pane), "{name}: its pane is in the window, a placeholder");
        }
        assert_eq!(s.starts.take_answers().len(), 0, "the core has not answered");
    }
}

#[test]
fn what_was_typed_goes_to_the_terminal_of_its_pane_when_the_core_answers_in_time_and_to_no_other() {
    let (mut s, fake, _home) = world(RunReply::After(Duration::from_millis(300)));
    let pane = run(&mut s, "tab.new", json!({}));
    type_text(&mut s, &pane, "ls\n");
    // Focus moves to another tab; what the first pane holds stays with it.
    s.model.focus_pane("p1");
    assert!(fake.wait_until(Duration::from_secs(5), |f| !f.runs().is_empty()), "the core answers");
    std::thread::sleep(Duration::from_millis(50));
    s.starts_answered(&mut Tx::default());
    let address = s.model.address_of(&pane).expect("the pane is the terminal now");
    assert_eq!(fake.runs().len(), 1);
    // Its attach (a worker's, answered by a posted update that a window test cannot take) lands: what was typed is written once, to this terminal.
    let core = s.link.core.clone().expect("a core");
    s.model.focus_pane(&pane);
    let key = s.pane_key(&pane);
    s.sync_terms();
    let token = s.panes.terms[&key].token;
    let attached = core.attach(&address, 80, 24, json!({}));
    s.attached(&key, token, (80, 24), attached, &mut Tx::default());
    assert!(fake.wait_until(Duration::from_secs(5), |f| f.typed(&address) == b"ls\r"), "typed: {:?}", fake.typed(&address));
    assert!(fake.typed("t1").is_empty(), "nothing reached the terminal that was there");
}

#[test]
fn nothing_typed_is_delivered_by_a_core_that_answers_after_the_pane_said_still_starting() {
    let (mut s, fake, _home) = world(RunReply::After(Duration::from_millis(400)));
    let pane = run(&mut s, "tab.new", json!({}));
    type_text(&mut s, &pane, "rm");
    s.starts_tick(SLOW_AFTER + 0.1, &mut Tx::default());
    let item = s.starts.get(&pane).expect("still asking");
    assert!(matches!(item.state, State::Slow { .. }) && item.said == Some(NOT_SENT), "it says so in its pane");
    type_text(&mut s, &pane, "x");
    assert!(fake.wait_until(Duration::from_secs(5), |f| !f.runs().is_empty()));
    std::thread::sleep(Duration::from_millis(50));
    s.starts_answered(&mut Tx::default());
    let address = s.model.address_of(&pane).expect("a late yes still fills the pane");
    let core = s.link.core.clone().expect("a core");
    let key = s.pane_key(&pane);
    s.sync_terms();
    let token = s.panes.terms[&key].token;
    s.attached(&key, token, (80, 24), core.attach(&address, 80, 24, json!({})), &mut Tx::default());
    std::thread::sleep(Duration::from_millis(100));
    assert!(fake.typed(&address).is_empty() && fake.typed("t1").is_empty(), "nothing typed in the wait was sent anywhere");
}

#[test]
fn a_pane_closed_while_it_starts_leaves_no_terminal_when_the_core_answers_late() {
    let (mut s, fake, _home) = world(RunReply::After(Duration::from_millis(300)));
    let before = s.model.all_addresses();
    let pane = run(&mut s, "tab.new", json!({}));
    let reply = s.run_as("pane.close", json!({ "pane": pane }), true, &mut Tx::default());
    assert_eq!(reply["error"], Value::Null);
    assert!(s.model.address_of(&pane).is_none() && !is_starting(&s, &pane), "the tab went with its only pane");
    assert!(fake.wait_until(Duration::from_secs(5), |f| !f.runs().is_empty()), "the core makes it anyway");
    std::thread::sleep(Duration::from_millis(50));
    s.starts_answered(&mut Tx::default());
    let made = fake.runs()[0].address.clone();
    assert_eq!(s.model.all_addresses(), before, "nothing appeared");
    let live = |f: &Fake| f.live()["terminals"].as_array().is_some_and(|t| t.iter().all(|r| r["address"] != made.as_str()));
    assert!(fake.wait_until(Duration::from_secs(5), live), "the terminal it made was ended: {}", fake.live());
}

#[test]
fn a_pane_that_is_still_asking_after_ten_seconds_has_failed_and_try_again_asks_once_more() {
    let (mut s, fake, _home) = world(RunReply::Never);
    let pane = run(&mut s, "tab.new", json!({}));
    let tx = &mut Tx::default();
    assert!(!s.starts_tick(1.9, tx));
    assert!(s.starts_tick(2.0, tx) && matches!(s.starts.get(&pane).unwrap().state, State::Slow { .. }));
    assert!(s.starts_tick(10.0, tx));
    let failed = s.starts.get(&pane).and_then(|i| i.state.failure().map(str::to_owned)).expect("failed");
    assert!(failed.contains("10 seconds"), "{failed}");
    // The core is back: the same request goes again, with the same token.
    let token = s.starts.get(&pane).expect("the pane is still there").token.clone();
    fake.set_run_reply(RunReply::Now);
    s.start_retry(&pane, tx);
    assert!(fake.wait_until(Duration::from_secs(5), |f| f.runs().len() == 1));
    assert_eq!(fake.runs()[0].labels[rundr_shell::starts::LABEL], json!(token));
    std::thread::sleep(Duration::from_millis(50));
    s.starts_answered(tx);
    assert!(s.model.address_of(&pane).is_some(), "the pane is the terminal");
}

#[test]
fn quitting_returns_at_once_and_the_goodbye_writes_the_last_layout_after_the_window_is_gone() {
    let (mut s, fake, _home) = world(RunReply::Now);
    let first = rundr_core::mirror::Document::capture(&s.model, None);
    fake.set_document(serde_json::to_value(&first).expect("a document"));
    let slot = s.link.documents.get_mut("").expect("the local machine");
    slot.version = 1;
    slot.document = Some(first);
    // A tab is made and answered; the layout has not been written yet.
    let pane = run(&mut s, "tab.new", json!({}));
    assert!(fake.wait_until(Duration::from_secs(5), |f| !f.runs().is_empty()));
    std::thread::sleep(Duration::from_millis(50));
    s.starts_answered(&mut Tx::default());
    let address = s.model.address_of(&pane).expect("the terminal");
    s.link.documents.get_mut("").expect("the local machine").pending = None;
    let mut bye = rundr_shell::goodbye::Goodbye::default();
    let at = Instant::now();
    s.drain_documents(&mut bye);
    assert!(at.elapsed() < AT_ONCE, "the window's quit took {:?}", at.elapsed());
    assert!(!bye.is_empty(), "the last write is left to the goodbye");
    assert!(bye.start().wait().is_empty(), "and it is done within the cap");
    let written = s.link.core.clone().expect("a core").call("doc.get", json!({ "name": "herdr-app" })).expect("the document");
    assert!(written.to_string().contains(&format!("\"{address}\"")), "the core has the layout with the new terminal: {written}");
}

/// The key of the element that has the keyboard in a drawn window.
fn keyboard(rt: &rune::Runtime<Rundr>) -> String {
    rt.elements().iter().find(|e| e.focused && !e.exiting).and_then(|e| e.key.clone()).unwrap_or_default()
}

fn frames(rt: &mut rune::Runtime<Rundr>) {
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
}

/// The window drawn, over a fake core that answers at once.
fn drawn() -> (rune::Runtime<Rundr>, Fake, Tmp) {
    let (s, fake, home) = world(RunReply::Now);
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = rune::Runtime::with_text(s, crate::views::view, (1280.0, 800.0), rune::Env::new(true, 1.0), text);
    rt.update(|s, tx| s.sync(tx));
    frames(&mut rt);
    (rt, fake, home)
}

/// A command that starts a terminal, and the core's word that it is there (`landed`). The pane, with its terminal in it.
fn started(rt: &mut rune::Runtime<Rundr>, fake: &Fake, n: usize, name: &str, args: Value, listing_first: bool) -> String {
    let pane = asked(rt, name, args);
    landed(rt, fake, n, &pane, listing_first);
    pane
}

/// A command that starts a terminal: its pane, which is starting and holds the keyboard.
fn asked(rt: &mut rune::Runtime<Rundr>, name: &str, args: Value) -> String {
    rt.update(|s, tx| s.run(name, args, tx));
    frames(rt);
    let pane = rt.state.panes.focused_key.clone().expect("the new pane is the focused one");
    assert_eq!(keyboard(rt), crate::starts::element_key(&pane), "{name}: the pane that is starting holds the keyboard");
    pane
}

/// The core's word that the terminal of `pane` (the `n`th this window asked for) is there: its listing before the worker's answer, or the answer alone.
fn landed(rt: &mut rune::Runtime<Rundr>, fake: &Fake, n: usize, pane: &str, listing_first: bool) {
    assert!(fake.wait_until(Duration::from_secs(5), |f| f.runs().len() > n && f.live()["terminals"].as_array().map_or(0, Vec::len) > n + 1), "the core made the terminal");
    if listing_first {
        rt.update(|s, tx| {
            s.known.live = rundr_core::listing::shape_listing(&fake.live());
            let token = s.starts.get(pane).expect("the pane waits").token.clone();
            let address = s.known.live.iter().find(|(_, r)| r.label("rundr.start") == Some(token.as_str())).map(|(a, _)| a.clone()).expect("the listing has the terminal");
            assert!(s.start_claims(&token, &address, tx), "the terminal is for the pane that waits");
        });
    }
    // The worker's answer is in the mailbox when its thread has put it there: it is asked for until the pane has its terminal.
    let until = Instant::now() + Duration::from_secs(5);
    while !rt.state.panes.terms.contains_key(pane) && Instant::now() < until {
        rt.update(|s, tx| s.starts_answered(tx));
        std::thread::sleep(Duration::from_millis(5));
    }
    frames(rt);
    assert!(rt.state.panes.terms.contains_key(pane), "the pane has its terminal");
}

fn terminal_of(rt: &rune::Runtime<Rundr>, pane: &str) -> String {
    rt.state.panes.terms.get(pane).map(|slot| slot.term.key().to_owned()).expect("the pane has its terminal")
}

/// The terminal of a new tab and of a split has the keyboard when it is there, whichever comes first: the worker's answer, or the core's listing with the terminal in it. When the listing came first the
/// keyboard stayed with the placeholder that was gone, and Rune handed it to a neighbour: in a split the terminal beside it, which then took what was typed for the new one.
#[test]
fn a_new_terminal_has_the_keyboard_whether_the_cores_listing_or_its_answer_comes_first() {
    for listing_first in [false, true] {
        let (mut rt, fake, _home) = drawn();
        for (n, (name, args)) in [("tab.new", json!({})), ("pane.split", json!({ "direction": "right" }))].into_iter().enumerate() {
            let pane = started(&mut rt, &fake, n, name, args, listing_first);
            assert_eq!(keyboard(&rt), terminal_of(&rt, &pane), "{name}, the listing first: {listing_first}");
        }
    }
}

/// A terminal attached again (the core came back, or started it again) is drawn by a new element: the keyboard that was on the old one is on it, and not on the terminal beside it.
#[test]
fn a_terminal_attached_again_keeps_the_keyboard() {
    let (mut rt, fake, _home) = drawn();
    started(&mut rt, &fake, 0, "tab.new", json!({}), false);
    let pane = started(&mut rt, &fake, 1, "pane.split", json!({ "direction": "right" }), false);
    let before = terminal_of(&rt, &pane);
    rt.update(|s, tx| s.reattach(&pane, tx));
    frames(&mut rt);
    let after = terminal_of(&rt, &pane);
    assert_ne!(before, after, "the pane's terminal is a new element");
    assert_eq!(keyboard(&rt), after);
}

/// A person who opened the palette while the terminal started keeps typing in it: the terminal that arrives takes no key of theirs for its program.
#[test]
fn a_terminal_that_arrives_while_the_palette_is_open_takes_no_key_of_it() {
    for listing_first in [false, true] {
        let (mut rt, fake, _home) = drawn();
        let pane = asked(&mut rt, "tab.new", json!({}));
        rt.update(|s, tx| s.run("app.palette", json!({}), tx));
        frames(&mut rt);
        let field = keyboard(&rt);
        assert_ne!(field, crate::starts::element_key(&pane), "the palette has the keyboard");
        landed(&mut rt, &fake, 0, &pane, listing_first);
        assert_eq!(keyboard(&rt), field, "the keyboard stayed in the palette (the listing first: {listing_first})");
    }
}
