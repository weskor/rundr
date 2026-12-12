//! Every exit code of `rundr show`, from the pure grammar and a fake engine on a fake clock: no socket and no second of waiting.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rundr_automations::cli::Io;
use rundr_service::show_cli::{Engine, Failed, Pace, run_with};
use rundr_show::{Answer, Did, Given, MAX_BYTES, Wait};

#[derive(Clone, Default)]
struct Buf(Arc<Mutex<Vec<u8>>>);

impl Write for Buf {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// An engine that says what it was told to, in order, and the last thing again after that.
#[derive(Default)]
struct Fake {
    show: Option<Result<u64, Failed>>,
    waits: VecDeque<Result<Wait, Failed>>,
    clear: Option<Result<(), Failed>>,
    shows: usize,
    asked: usize,
    /// The first this many shows are lost: the engine did not answer.
    show_fails: usize,
    /// The first this many shows (after the lost ones) are turned away as too soon after the last.
    too_fast: usize,
    /// The request id of every show asked.
    ids: Vec<String>,
}

/// A clock that moves only when it is slept on.
#[derive(Default)]
struct Pretend {
    at: Cell<Duration>,
    sleeps: Cell<usize>,
}

struct Said {
    code: i32,
    out: String,
    err: String,
}

fn go(fake: &mut Fake, clock: &Pretend, terminal: Option<&str>, args: &[&str], stdin: Vec<u8>) -> Said {
    let (out, err) = (Buf::default(), Buf::default());
    let mut env = BTreeMap::new();
    if let Some(t) = terminal {
        env.insert("HC_TERMINAL_ID".to_owned(), t.to_owned());
    }
    let mut io = Io { stdin: Box::new(std::io::Cursor::new(stdin)), stdout: Box::new(out.clone()), stderr: Box::new(err.clone()), env, cwd: std::env::temp_dir(), home: std::env::temp_dir(), now: 0, interactive: false };
    let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
    let fake = RefCell::new(fake);
    let mut show = |_: &str, _: &str, id: &str| {
        let mut f = fake.borrow_mut();
        f.shows += 1;
        f.ids.push(id.to_owned());
        if f.shows <= f.show_fails {
            return Err(Failed::Broken("timed out".to_owned()));
        }
        if f.shows <= f.show_fails.saturating_add(f.too_fast) {
            return Err(Failed::TooFast(format!("{} (within 100 ms)", rundr_show::TOO_FAST)));
        }
        f.show.clone().unwrap_or(Ok(1))
    };
    let mut wait = |_: &str| {
        let mut f = fake.borrow_mut();
        f.asked += 1;
        if f.waits.len() > 1 { f.waits.pop_front().unwrap() } else { f.waits.front().cloned().unwrap_or(Ok(Wait::Nothing)) }
    };
    let mut clear = |_: &str| fake.borrow().clear.clone().unwrap_or(Ok(()));
    let ran_for = || clock.at.get();
    let mut sleep = |d: Duration| {
        clock.at.set(clock.at.get() + d);
        clock.sleeps.set(clock.sleeps.get() + 1);
    };
    let code = run_with(&args, &mut io, &mut Engine { show: &mut show, wait: &mut wait, clear: &mut clear }, &mut Pace { ran_for: &ran_for, sleep: &mut sleep });
    let text = |b: &Buf| String::from_utf8(b.0.lock().unwrap().clone()).unwrap();
    Said { code, out: text(&out), err: text(&err) }
}

fn answer() -> Answer {
    Answer { element: "go".into(), event: Did::Press, value: Given::One("fix".into()), values: BTreeMap::new() }
}

const SPEC: &[u8] = b"{}";

#[test]
fn exit_0_is_shown_and_with_a_wait_the_answer_as_one_line_of_json_asked_twice_the_same() {
    let mut fake = Fake { waits: VecDeque::from([Ok(Wait::Pending { seq: 1 }), Ok(Wait::Pending { seq: 1 }), Ok(Wait::Answered { seq: 1, answer: answer() })]), ..Fake::default() };
    let clock = Pretend::default();
    assert_eq!(go(&mut fake, &clock, Some("t1"), &["-"], SPEC.to_vec()).code, 0);
    let first = go(&mut fake, &clock, Some("t1"), &["--wait", "-"], SPEC.to_vec());
    assert_eq!(first.code, 0, "{}", first.err);
    assert_eq!(first.out.lines().count(), 1);
    assert_eq!(serde_json::from_str::<Answer>(first.out.trim()).unwrap(), answer());
    assert!(clock.sleeps.get() >= 2, "it asked again between looks");
    let (again, twice) = (go(&mut fake, &clock, Some("t1"), &["--wait"], vec![]), go(&mut fake, &clock, Some("t1"), &["--wait"], vec![]));
    assert_eq!((again.code, again.out.as_str()), (0, first.out.as_str()));
    assert_eq!(twice.out, first.out);
    assert_eq!(fake.shows, 2, "only the two that had a spec showed");
}

#[test]
fn exit_1_is_a_refusal_the_catalog_a_limit_a_terminal_the_core_does_not_know_or_a_full_table() {
    let clock = Pretend::default();
    for why in ["elements.go.props.tone: one of \"default\", \"primary\", \"danger\"", "rundr show is for an agent in a rundr terminal: herdr-core has no terminal \"x\"", "64 terminals are showing something already"] {
        let mut fake = Fake { show: Some(Err(Failed::Refused(why.into()))), ..Fake::default() };
        let said = go(&mut fake, &clock, Some("t1"), &["-"], SPEC.to_vec());
        assert_eq!((said.code, said.err.trim()), (1, why));
        assert_eq!(go(&mut fake, &clock, Some("t1"), &["--wait", "-"], SPEC.to_vec()).code, 1, "a wait with a spec that is refused waits for nothing");
    }
    let mut fake = Fake::default();
    let nowhere = go(&mut fake, &clock, None, &["-"], SPEC.to_vec());
    assert_eq!(nowhere.code, 1, "no terminal to be in");
    assert!(nowhere.err.contains("rundr show is for an agent in a rundr terminal"), "{}", nowhere.err);
    assert_eq!(fake.shows, 0);
}

#[test]
fn a_spec_of_the_limit_and_one_byte_is_refused_before_the_engine_hears_of_it() {
    let (mut fake, clock) = (Fake::default(), Pretend::default());
    let over = go(&mut fake, &clock, Some("t1"), &["-"], vec![b' '; MAX_BYTES + 1]);
    assert_eq!(over.code, 1, "{}", over.err);
    assert_eq!(fake.shows, 0);
    let at = go(&mut fake, &clock, Some("t1"), &["-"], vec![b' '; MAX_BYTES]);
    assert_eq!((at.code, fake.shows), (0, 1), "the limit itself is the engine's to judge");
}

#[test]
fn exit_2_is_usage_and_an_unknown_option_is_never_ignored() {
    let (mut fake, clock) = (Fake::default(), Pretend::default());
    for args in [vec![], vec!["--wat", "x.json"], vec!["--wait", "--timeout", "0"], vec!["--timeout", "5", "x.json"], vec!["--clear", "x.json"]] {
        let said = go(&mut fake, &clock, Some("t1"), &args, vec![]);
        assert_eq!(said.code, 2, "{args:?}: {}", said.err);
        assert!(said.err.contains("usage:"), "{}", said.err);
    }
    assert_eq!((fake.shows, fake.asked), (0, 0));
}

#[test]
fn exit_3_is_no_engine_for_every_way_of_asking() {
    let clock = Pretend::default();
    let mut fake = Fake { show: Some(Err(Failed::NoEngine)), waits: VecDeque::from([Err(Failed::NoEngine)]), clear: Some(Err(Failed::NoEngine)), ..Fake::default() };
    for args in [vec!["-"], vec!["--wait", "-"], vec!["--wait"], vec!["--clear"]] {
        let said = go(&mut fake, &clock, Some("t1"), &args, SPEC.to_vec());
        assert_eq!(said.code, 3, "{args:?}");
        assert!(said.err.contains("engine is not running"), "{}", said.err);
    }
    assert_eq!(go(&mut fake, &clock, Some("t1"), &["--catalog"], vec![]).code, 0, "the catalog needs no engine");
}

#[test]
fn exit_4_is_the_timeout_with_no_answer_and_it_passes_in_no_time() {
    let mut fake = Fake { waits: VecDeque::from([Ok(Wait::Pending { seq: 1 })]), ..Fake::default() };
    let clock = Pretend::default();
    let said = go(&mut fake, &clock, Some("t1"), &["--wait", "--timeout", "5", "-"], SPEC.to_vec());
    assert_eq!(said.code, 4, "{}", said.err);
    assert!(said.err.contains("has not answered yet") && said.err.contains("`rundr show --wait --showing 1`"), "{}", said.err);
    assert_eq!(said.out, "");
    assert!(clock.at.get() >= Duration::from_secs(5) && clock.at.get() < Duration::from_secs(6), "{:?}", clock.at.get());
    assert!((10..=20).contains(&clock.sleeps.get()), "it asked every 250 to 500 ms: {}", clock.sleeps.get());
}

#[test]
fn exit_5_is_ended_without_an_answer_and_says_which_way() {
    let clock = Pretend::default();
    for (waits, word, args) in [
        (vec![Wait::Pending { seq: 1 }, Wait::Ended], "terminal ended", vec!["--wait", "-"]),
        (vec![Wait::Pending { seq: 1 }, Wait::Nothing], "cleared", vec!["--wait", "-"]),
        (vec![Wait::Pending { seq: 1 }, Wait::Pending { seq: 2 }], "newer", vec!["--wait", "-"]),
        (vec![Wait::Answered { seq: 2, answer: answer() }], "newer", vec!["--wait", "-"]),
        (vec![Wait::Nothing], "nothing is shown", vec!["--wait"]),
        (vec![Wait::Ended], "terminal ended", vec!["--wait"]),
    ] {
        let mut fake = Fake { waits: waits.into_iter().map(Ok).collect(), ..Fake::default() };
        let said = go(&mut fake, &clock, Some("t1"), &args, SPEC.to_vec());
        assert_eq!(said.code, 5, "{word}: {}", said.err);
        assert!(said.err.contains(word), "{word}: {}", said.err);
        assert_eq!(said.out, "");
    }
}

#[test]
fn a_wait_is_for_one_showing_and_an_answer_to_another_is_never_its_answer() {
    let clock = Pretend::default();
    let mut fake = Fake { show: Some(Ok(5)), waits: VecDeque::from([Ok(Wait::Pending { seq: 5 })]), ..Fake::default() };
    let timed_out = go(&mut fake, &clock, Some("t1"), &["--wait", "--timeout", "2", "-"], SPEC.to_vec());
    assert_eq!(timed_out.code, 4, "{}", timed_out.err);
    assert!(timed_out.err.contains("`rundr show --wait --showing 5`"), "the line names the command to run again: {}", timed_out.err);
    // Meanwhile something else showed #6 and the person answered it.
    fake.waits = VecDeque::from([Ok(Wait::Answered { seq: 6, answer: answer() })]);
    let other = go(&mut fake, &clock, Some("t1"), &["--wait", "--showing", "5"], vec![]);
    assert_eq!((other.code, other.out.as_str()), (5, ""), "{}", other.err);
    assert!(other.err.contains("newer"), "{}", other.err);
    fake.waits = VecDeque::from([Ok(Wait::Pending { seq: 6 })]);
    assert_eq!(go(&mut fake, &clock, Some("t1"), &["--wait", "--showing", "5"], vec![]).code, 5, "pending for another number is the end too");
    // Its own answer, read twice the same.
    fake.waits = VecDeque::from([Ok(Wait::Pending { seq: 5 }), Ok(Wait::Answered { seq: 5, answer: answer() })]);
    let first = go(&mut fake, &clock, Some("t1"), &["--wait", "--showing", "5"], vec![]);
    fake.waits = VecDeque::from([Ok(Wait::Answered { seq: 5, answer: answer() })]);
    let again = go(&mut fake, &clock, Some("t1"), &["--wait", "--showing=5"], vec![]);
    assert_eq!((first.code, again.code), (0, 0), "{} {}", first.err, again.err);
    assert_eq!(serde_json::from_str::<Answer>(first.out.trim()).unwrap(), answer());
    assert_eq!(again.out, first.out);
    assert_eq!(fake.shows, 1, "no wait of these showed again");
}

#[test]
fn a_lost_reply_never_ends_a_wait_before_its_timeout_and_is_never_taken_for_a_refused_spec() {
    let clock = Pretend::default();
    let lost = || Err(Failed::Broken("timed out".to_owned()));
    let mut fake = Fake { waits: VecDeque::from([lost(), lost(), Ok(Wait::Pending { seq: 1 }), lost(), Ok(Wait::Answered { seq: 1, answer: answer() })]), ..Fake::default() };
    let said = go(&mut fake, &clock, Some("t1"), &["--wait", "--showing", "1"], vec![]);
    assert_eq!(said.code, 0, "{}", said.err);
    assert_eq!(fake.asked, 5, "every lost ask was asked again");
    // A wait that hears nothing until its time is up is not "not answered yet" (nothing was learned): the engine did not answer, exit 3, with the showing to ask about again.
    let mut fake = Fake { show: Some(Ok(3)), waits: VecDeque::from([lost()]), ..Fake::default() };
    let silent = go(&mut fake, &clock, Some("t1"), &["--wait", "--timeout", "5", "-"], SPEC.to_vec());
    assert_eq!(silent.code, 3, "{}", silent.err);
    assert!(silent.err.contains("did not answer") && silent.err.contains("--showing 3") && !silent.err.contains("has not answered"), "{}", silent.err);
    let mut fake = Fake { waits: VecDeque::from([lost()]), ..Fake::default() };
    let bare = go(&mut fake, &clock, Some("t1"), &["--wait", "--timeout", "5"], vec![]);
    assert_eq!(bare.code, 3);
    assert!(!bare.err.contains("rundr show --wait"), "no command to run is named without a number: {}", bare.err);
    // A late look that was heard ends as before: the last ask decides.
    let mut fake = Fake { waits: VecDeque::from([lost(), Ok(Wait::Pending { seq: 1 })]), ..Fake::default() };
    assert_eq!(go(&mut fake, &Pretend::default(), Some("t1"), &["--wait", "--timeout", "5", "--showing", "1"], vec![]).code, 4);
}

#[test]
fn a_show_whose_reply_is_lost_is_asked_again_with_the_same_request_id_and_gives_up_with_exit_3_not_1() {
    let clock = Pretend::default();
    let mut fake = Fake { show_fails: 2, show: Some(Ok(7)), ..Fake::default() };
    let said = go(&mut fake, &clock, Some("t1"), &["-"], SPEC.to_vec());
    assert_eq!((said.code, said.out.trim()), (0, "shown (#7)"), "{}", said.err);
    assert_eq!(fake.ids.len(), 3);
    assert!(fake.ids.iter().all(|id| *id == fake.ids[0]), "one request id for every try: {:?}", fake.ids);

    let mut fake = Fake { show_fails: usize::MAX, ..Fake::default() };
    let before = clock.at.get();
    let said = go(&mut fake, &clock, Some("t1"), &["--wait", "-"], SPEC.to_vec());
    assert_eq!(said.code, 3, "{}", said.err);
    assert!(said.err.contains("did not answer") && said.err.contains("may or may not") && said.err.contains("safe"), "{}", said.err);
    assert!(!said.err.contains("rundr show --wait"), "no bare wait is named: {}", said.err);
    let kept = clock.at.get() - before;
    assert!(kept >= Duration::from_secs(30) && kept < Duration::from_secs(40), "it kept asking for 30 seconds, not 90: {kept:?}");
    assert!(fake.ids.len() > 10 && fake.ids.iter().all(|id| *id == fake.ids[0]));
}

#[test]
fn a_show_turned_away_as_too_soon_waits_the_gap_and_asks_once_more_and_a_second_refusal_is_exit_1() {
    let clock = Pretend::default();
    // `rundr show a.json && rundr show --wait b.json`: the second is two process starts after the first.
    let mut fake = Fake { too_fast: 1, show: Some(Ok(9)), waits: VecDeque::from([Ok(Wait::Answered { seq: 9, answer: answer() })]), ..Fake::default() };
    let said = go(&mut fake, &clock, Some("t1"), &["--wait", "-"], SPEC.to_vec());
    assert_eq!(said.code, 0, "{}", said.err);
    assert_eq!(fake.shows, 2);
    assert_eq!(fake.ids[0], fake.ids[1], "the same request id");
    assert!(clock.at.get() >= Duration::from_millis(100) && clock.at.get() < Duration::from_secs(1), "it waited the gap, through the pace: {:?}", clock.at.get());

    let mut fake = Fake { too_fast: 2, ..Fake::default() };
    let said = go(&mut fake, &clock, Some("t1"), &["-"], SPEC.to_vec());
    assert_eq!(said.code, 1, "{}", said.err);
    assert_eq!(fake.shows, 2, "asked once more, not more");
}
