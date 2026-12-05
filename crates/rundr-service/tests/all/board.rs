//! The board the engine keeps, through the socket and `rundr board`: the command line's whole path over the lab's fake core, a pinned clock and a home of the test's own.

use std::io::Write;
use std::sync::{Arc, Mutex};

use rundr_automations::cli::Io;
use rundr_automations::ipc::{Ask, Client};
use rundr_board::{Command, Reply};
use rundr_service::board_cli::Timing;
use rundr_testkit::tmp::Tmp;
use serde_json::{Value, json};

use crate::common::*;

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

struct Said3 {
    code: i32,
    out: String,
    err: String,
}

/// `rundr board <args>` as the person `wes`, or as the agent in `terminal`.
fn board(lab: &Lab, terminal: Option<&str>, args: &[&str]) -> Said3 {
    board_in(lab, &lab.home, terminal, args, Timing::default())
}

/// [`board`] with a home of its own (what finds the engine and keeps the claims) and the waits it is given.
fn board_in(lab: &Lab, home: &std::path::Path, terminal: Option<&str>, args: &[&str], timing: Timing) -> Said3 {
    let (out, err) = (Buf::default(), Buf::default());
    let mut env = std::collections::BTreeMap::new();
    env.insert("USER".to_owned(), "wes".to_owned());
    if let Some(t) = terminal {
        env.insert("HC_TERMINAL_ID".to_owned(), t.to_owned());
    }
    let mut io = Io { stdin: Box::new(std::io::empty()), stdout: Box::new(out.clone()), stderr: Box::new(err.clone()), env, cwd: home.to_path_buf(), home: home.to_path_buf(), now: lab.now(), interactive: false };
    let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
    let code = rundr_service::board_cli::run_with(&args, &mut io, timing);
    let text = |b: &Buf| String::from_utf8(b.0.lock().unwrap().clone()).unwrap();
    Said3 { code, out: text(&out), err: text(&err) }
}

fn json_of(said: &Said3) -> Value {
    serde_json::from_str(said.out.trim()).unwrap_or_else(|e| panic!("not JSON ({e}): {:?} {:?}", said.out, said.err))
}

fn thread(lab: &Lab, id: &str) -> Value {
    json_of(&board(lab, None, &["read", id, "--json"]))
}

fn state(lab: &Lab, id: &str) -> String {
    let all = json_of(&board(lab, None, &["tasks", "work", "--state", "all", "--json"]));
    all["tasks"].as_array().unwrap().iter().find(|t| t["id"] == id).map(|t| t["state"].as_str().unwrap().to_owned()).unwrap_or_default()
}

fn made(lab: &Lab, text: &str) -> String {
    let said = board(lab, None, &["tasks", "create", "work", text]);
    assert_eq!(said.code, 0, "{}", said.err);
    said.out.trim().to_owned()
}

fn working(lab: &Lab, terminal: &str) {
    lab.fake.report(terminal, "claude-code", "working");
    assert!(lab.until(5.0, |l| l.said.has(&format!("{terminal} (Claude Code) is working"))), "the engine hears it: {:?}", lab.said.lines());
}

/// The claim file of `task` in `home` (named by the actor the engine answered).
fn claim_file(home: &std::path::Path, task: &str) -> Option<std::path::PathBuf> {
    std::fs::read_dir(home.join("board/claims")).ok()?.flatten().map(|e| e.path()).find(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(&format!("{task}."))))
}

/// The engine's log, the whole of it.
fn log(lab: &Lab) -> String {
    std::fs::read_to_string(lab.dir().join("board/board.jsonl")).unwrap_or_default()
}

/// Waits until the engine has finished a turn at the clock as it is now.
fn settled(lab: &Lab) {
    assert!(lab.until(10.0, |l| l.handle.as_ref().is_some_and(|h| h.settled() >= l.now())), "the engine did not finish a turn at {}", lab.now());
}

fn files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() { files(&p, out) } else { out.push(p) }
    }
}

#[test]
fn a_task_goes_from_create_through_claim_and_reply_to_complete_and_the_token_is_kept_only_in_the_claims_folder() {
    let mut lab = lab();
    lab.start();
    let id = made(&lab, "fix the flaky test");
    let claim = board(&lab, Some("t1"), &["tasks", "claim", "--ready", "work", "--from", "local:user:wes"]);
    assert_eq!(claim.code, 0, "{}", claim.err);
    assert!(claim.out.starts_with(&format!("#{id}  yours for 15m")), "{}", claim.out);
    assert_eq!(board(&lab, Some("t1"), &["reply", &id, "found it: a race in setup"]).code, 0);
    let read = thread(&lab, &id);
    assert_eq!(read["replies"][0]["by"]["id"], "local:user:wes+claude-t1", "an agent is its app and its terminal");
    assert_eq!(read["replies"][0]["by"]["terminal"], "t1");
    assert!(read["task"]["labels"]["rundr.folder"].is_string(), "the engine labels the claim: {read}");
    // A second agent of the same program is another actor and holds no claim on this task.
    let other = board(&lab, Some("t2"), &["tasks", "complete", &id]);
    assert_eq!((other.code, other.err.contains("claim_not_held") || other.err.contains("hold no claim")), (1, true), "{}", other.err);
    let done = board(&lab, Some("t1"), &["tasks", "complete", &id, "fixed"]);
    assert_eq!((done.code, done.out.trim()), (0, format!("completed {id}").as_str()), "{}", done.err);
    assert_eq!(state(&lab, &id), "completed");
    let listed = board(&lab, None, &["tasks", "work", "--state", "all"]);
    assert!(listed.out.contains("completed") && listed.out.contains("fixed"), "{}", listed.out);
    // The token is in the claims folder only, which is private; the file is gone with the claim.
    assert!(!lab.home.join("board/claims").read_dir().unwrap().any(|_| true), "the claim is over, its file with it");
    let again = made(&lab, "second");
    board(&lab, Some("t1"), &["tasks", "claim", &again]);
    let file = claim_file(&lab.home, &again).expect("the claim is kept");
    assert!(file.to_string_lossy().contains("local_user_wes_claude-t1"), "kept under the actor the engine answered: {}", file.display());
    let kept: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    let token = kept["token"].as_str().unwrap().to_owned();
    assert_eq!(token.len(), 32);
    use std::os::unix::fs::PermissionsExt;
    let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&lab.home.join("board/claims")), 0o700);
    assert_eq!(mode(&file), 0o600);
    let mut all = Vec::new();
    files(&lab.home, &mut all);
    for f in all {
        let holds = std::fs::read(&f).map(|b| String::from_utf8_lossy(&b).contains(&token)).unwrap_or(false);
        assert_eq!(holds, f.starts_with(lab.home.join("board/claims")), "{} {}", f.display(), if holds { "holds the token" } else { "should" });
    }
    assert!(!lab.said.lines().iter().any(|l| l.contains(&token)), "the log never says it");
    assert!(!board(&lab, Some("t1"), &["tasks", "renew", &again, "--json"]).out.contains(&token), "--json prints none");
}

#[test]
fn a_retried_request_lands_once_and_a_claim_without_a_file_is_not_held_without_asking_the_engine() {
    let mut lab = lab();
    // No engine: a claim with no file is refused in the reference's words, and a write says there is no engine.
    let none = board(&lab, None, &["tasks", "complete", "7", "--json"]);
    assert_eq!((none.code, json_of(&none)["error"]["code"].clone()), (1, json!("claim_not_held")));
    let down = board(&lab, None, &["post", "work", "hello"]);
    assert_eq!((down.code, down.err.contains("the automation engine is not running")), (1, true));
    lab.start();
    let ask = |request: &str| {
        let (mut client, _) = Client::to_running(lab.store().root(), lab.now(), std::time::Duration::from_secs(10)).unwrap();
        client.ask(Ask::Board { command: Box::new(Command::Post { channel: "work".into(), text: "once".into(), labels: Default::default(), client_id: None }), login: "wes".into(), profile: None, terminal: None, request: Some(request.into()) }).unwrap().board.unwrap().unwrap()
    };
    let (Reply::Message { message: first }, Reply::Message { message: again }) = (ask("r-1"), ask("r-1")) else { panic!("a post answers its message") };
    assert_eq!(first.id, again.id);
    let Reply::Message { message: other } = ask("r-2") else { panic!("a message") };
    assert_ne!(other.id, first.id, "another request is another post");
    let posts = json_of(&board(&lab, None, &["read", "work", "--json"]));
    assert_eq!(posts["tasks"].as_array().map_or(0, Vec::len), 0, "posts are not tasks");
    assert_eq!(std::fs::read_to_string(lab.dir().join("board/board.jsonl")).unwrap().lines().count(), 2, "two posts in the log");
}

#[test]
fn an_idle_agents_lease_lapses_said_once_and_the_task_is_ready_again() {
    let mut lab = lab();
    lab.start();
    let id = made(&lab, "slow job");
    assert_eq!(board(&lab, Some("t1"), &["tasks", "claim", &id]).code, 0);
    lab.step(16 * 60_000);
    assert_eq!(state(&lab, &id), "ready");
    let read = thread(&lab, &id);
    let said: Vec<&Value> = read["replies"].as_array().unwrap().iter().filter(|r| r["by"]["id"] == "rundr:engine").collect();
    assert_eq!(said.len(), 1, "{read}");
    assert_eq!(said[0]["text"], "claude-t1's lease ran out after 15 minutes without activity");
    assert_eq!(lab.posted.0.lock().unwrap().iter().filter(|(k, ..)| *k == rundr_service::Kind::Notice).count(), 1);
    lab.step(60 * 60_000);
    assert_eq!(thread(&lab, &id)["replies"].as_array().unwrap().len(), 1, "said once");
    let stale = board(&lab, Some("t1"), &["tasks", "complete", &id, "--json"]);
    assert_eq!(json_of(&stale)["error"]["code"], "claim_lost");
    assert!(claim_file(&lab.home, &id).is_none(), "claim_lost forgets the file");
    assert_eq!(board(&lab, Some("t2"), &["tasks", "claim", "--ready", "work", "--from", "local:user:wes"]).code, 0, "ready for another agent");
}

#[test]
fn a_working_agent_keeps_its_task_past_the_first_end_of_its_lease() {
    let mut lab = lab();
    lab.start();
    let id = made(&lab, "long job");
    working(&lab, "t1");
    assert_eq!(board(&lab, Some("t1"), &["tasks", "claim", &id]).code, 0);
    for _ in 0..8 {
        lab.step(6 * 60_000);
    }
    assert_eq!(state(&lab, &id), "claimed", "48 minutes on a 15 minute lease: {:?}", lab.said.lines());
    assert_eq!(thread(&lab, &id)["replies"].as_array().unwrap().len(), 0, "nothing stalled");
    let log = std::fs::read_to_string(lab.dir().join("board/board.jsonl")).unwrap();
    assert!(log.lines().filter(|l| l.contains("task.renewed")).count() <= 10, "the log stays small: {log}");
    // It stops working: nothing extends the lease, and it runs out.
    lab.fake.report("t1", "claude-code", "idle");
    assert!(lab.until(5.0, |l| l.said.has("t1 (Claude Code) is idle")), "the engine hears it: {:?}", lab.said.lines());
    lab.step(16 * 60_000);
    assert_eq!(state(&lab, &id), "ready");
}

#[test]
fn a_terminal_that_is_gone_ends_the_claim_at_once() {
    let mut lab = lab();
    lab.start();
    let id = made(&lab, "doomed");
    assert_eq!(board(&lab, Some("t1"), &["tasks", "claim", &id]).code, 0);
    lab.core.call("terminal.kill", json!({ "terminal": "t1" })).expect("killed");
    assert!(lab.until(5.0, |l| state(l, &id) == "ready"), "{:?}", lab.said.lines());
    let said = thread(&lab, &id)["replies"][0]["text"].as_str().unwrap().to_owned();
    assert_eq!(said, "claude-t1's terminal is gone");
    assert_eq!(lab.posted.0.lock().unwrap().iter().filter(|(k, ..)| *k == rundr_service::Kind::Notice).count(), 1);
}

#[test]
fn the_engine_restarted_replays_its_log_and_a_held_claims_token_still_settles_it() {
    let mut lab = lab();
    lab.start();
    let id = made(&lab, "across a restart");
    assert_eq!(board(&lab, Some("t1"), &["tasks", "claim", &id]).code, 0);
    lab.stop();
    lab.start();
    assert_eq!(state(&lab, &id), "claimed", "replayed");
    let done = board(&lab, Some("t1"), &["tasks", "complete", &id]);
    assert_eq!((done.code, done.out.trim()), (0, format!("completed {id}").as_str()), "{}", done.err);
}

/// An engine that answers after the command line gave up waiting: a proxy between the two that holds the first answer back for longer than the client's read timeout. The claim has landed in the
/// engine by then; the command line asks again with the same request id and is answered the same claim, never a second task.
#[test]
fn a_claim_whose_answer_comes_after_the_read_timeout_is_asked_again_and_lands_once() {
    use std::io::{BufRead, BufReader};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::sync::atomic::{AtomicBool, Ordering};
    let mut lab = lab();
    lab.start();
    let (first, second) = (made(&lab, "one"), made(&lab, "two"));
    let proxy = Tmp::new("service-proxy");
    // The proxy's home names the proxy's socket as the engine's.
    let proxy_engine = rundr_automations::lease::dir_of(rundr_automations::store::Store::at_home(&proxy).root());
    std::fs::create_dir_all(&proxy_engine).unwrap();
    let mut record: Value = serde_json::from_slice(&std::fs::read(lab.dir().join("lease.json")).unwrap()).unwrap();
    let engine = record["socket"].as_str().map_or_else(|| rundr_automations::ipc::socket_path(lab.store().root()), std::path::PathBuf::from);
    let socket = proxy.join("p.sock");
    record["socket"] = json!(socket.to_string_lossy());
    std::fs::write(proxy_engine.join("lease.json"), serde_json::to_vec(&record).unwrap()).unwrap();
    let listener = UnixListener::bind(&socket).unwrap();
    let delayed = Arc::new(AtomicBool::new(false));
    let seen = delayed.clone();
    std::thread::spawn(move || {
        for client in listener.incoming().flatten() {
            let Ok(upstream) = UnixStream::connect(&engine) else { continue };
            let (mut to_client, mut to_engine) = (client.try_clone().unwrap(), upstream.try_clone().unwrap());
            let (mut from_client, mut from_engine) = (BufReader::new(client), BufReader::new(upstream));
            loop {
                let mut line = String::new();
                if from_client.read_line(&mut line).unwrap_or(0) == 0 || to_engine.write_all(line.as_bytes()).is_err() {
                    break;
                }
                let mut answer = String::new();
                if from_engine.read_line(&mut answer).unwrap_or(0) == 0 {
                    break;
                }
                if !seen.swap(true, Ordering::SeqCst) {
                    std::thread::sleep(std::time::Duration::from_millis(1500));
                }
                if to_client.write_all(answer.as_bytes()).is_err() {
                    break;
                }
            }
        }
    });
    let patient = Timing { read: std::time::Duration::from_millis(300), retry_for: std::time::Duration::from_secs(30), every: std::time::Duration::from_millis(50) };
    let claim = board_in(&lab, &proxy, Some("t1"), &["tasks", "claim", "--ready", "work", "--from", "local:user:wes"], patient);
    assert!(delayed.load(Ordering::SeqCst), "the first answer was held back");
    assert_eq!(claim.code, 0, "{}", claim.err);
    assert!(claim.out.starts_with(&format!("#{first}  yours")), "the oldest ready task: {}", claim.out);
    assert_eq!((state(&lab, &first), state(&lab, &second)), ("claimed".to_owned(), "ready".to_owned()), "one task, not two");
    assert_eq!(log(&lab).matches("task.claimed").count(), 1);
    // The token the command line kept is the one that settles it.
    let done = board_in(&lab, &proxy, Some("t1"), &["tasks", "complete", &first], patient);
    assert_eq!((done.code, done.out.trim()), (0, format!("completed {first}").as_str()), "{}", done.err);
}

/// A claim the command line cannot keep is given back at once with the token it still holds (here the claims folder is a link).
#[test]
fn a_claim_that_cannot_be_kept_is_released_at_once() {
    let mut lab = lab();
    lab.start();
    let id = made(&lab, "keep me");
    let elsewhere = Tmp::new("service-elsewhere");
    std::fs::create_dir_all(lab.home.join("board")).unwrap();
    std::os::unix::fs::symlink(&*elsewhere, lab.home.join("board/claims")).unwrap();
    let claim = board(&lab, Some("t1"), &["tasks", "claim", &id]);
    assert_eq!(claim.code, 1);
    assert!(claim.err.contains("released at once"), "{}", claim.err);
    assert_eq!(elsewhere.read_dir().unwrap().count(), 0, "nothing was written through the link");
    assert_eq!(state(&lab, &id), "ready", "the claim was given back");
}

/// Whoever has the token but is not the actor the claim was made for settles nothing; the claim stays.
#[test]
fn a_token_settles_only_for_the_actor_that_claimed() {
    let mut lab = lab();
    lab.start();
    let id = made(&lab, "mine");
    assert_eq!(board(&lab, Some("t1"), &["tasks", "claim", &id]).code, 0);
    let kept: Value = serde_json::from_slice(&std::fs::read(claim_file(&lab.home, &id).unwrap()).unwrap()).unwrap();
    let (mut client, _) = Client::to_running(lab.store().root(), lab.now(), std::time::Duration::from_secs(10)).unwrap();
    let complete = Command::Complete { id: id.clone(), epoch: kept["epoch"].as_u64().unwrap(), token: kept["token"].as_str().unwrap().to_owned(), result: None };
    for (profile, terminal) in [(Some("codex"), Some("t1")), (Some("claude-t2"), Some("t2")), (None, None)] {
        let answer = client.ask(Ask::Board { command: Box::new(complete.clone()), login: "wes".into(), profile: profile.map(str::to_owned), terminal: terminal.map(str::to_owned), request: None }).unwrap();
        assert!(matches!(answer.board, Some(Err(r)) if r.code == "claim_lost"), "{profile:?} is not the holder");
    }
    assert_eq!(state(&lab, &id), "claimed");
}

/// A person in their own shell inside herdr is the person: they cancel their own task. The agent that held a claim in a terminal where an ordinary shell now runs is gone, and its task is ready.
#[test]
fn a_shell_is_the_person_and_a_claim_does_not_outlive_its_agent_in_the_terminal() {
    let mut lab = lab();
    lab.start();
    let mine = board(&lab, Some("t3"), &["tasks", "create", "work", "from my shell"]);
    assert_eq!(mine.code, 0, "{}", mine.err);
    let cancel = board(&lab, Some("t3"), &["tasks", "cancel", mine.out.trim(), "changed my mind"]);
    assert_eq!(cancel.code, 0, "the person in their shell owns what they made: {}", cancel.err);
    let id = made(&lab, "the agent leaves");
    assert_eq!(board(&lab, Some("t1"), &["tasks", "claim", &id]).code, 0);
    // The agent exits and a shell takes the terminal.
    lab.fake.add_terminal("t1", &["zsh"], "/work/rundr", json!({ "herdr.space": "sp1", "herdr.tab": "tab1" }));
    assert!(lab.until(5.0, |l| state(l, &id) == "ready"), "{:?}", lab.said.lines());
    assert_eq!(thread(&lab, &id)["replies"][0]["text"], "claude-t1's agent is gone");
    let stale = board(&lab, Some("t1"), &["tasks", "complete", &id, "--json"]);
    assert_eq!(json_of(&stale)["error"]["code"], "claim_lost", "the predecessor's claim settles nothing");
}

/// The board never ends a lease for time the engine did not watch: a night's sleep with a working holder, an engine restarted an hour later, a link to herdr-core that was down an hour. The holder
/// that is working keeps its task; the one that was idle is told the truth about why it lost its own.
#[test]
fn time_the_engine_did_not_watch_ends_no_lease_of_a_working_holder() {
    let mut lab = lab();
    lab.start();
    let (busy, idle) = (made(&lab, "working"), made(&lab, "idle"));
    working(&lab, "t1");
    assert_eq!(board(&lab, Some("t1"), &["tasks", "claim", &busy]).code, 0);
    assert_eq!(board(&lab, Some("t2"), &["tasks", "claim", &idle]).code, 0);
    // The machine sleeps for an hour and wakes.
    lab.clock.fetch_add(60 * 60_000, std::sync::atomic::Ordering::SeqCst);
    lab.woke();
    settled(&lab);
    assert_eq!(state(&lab, &busy), "claimed", "{:?}", lab.said.lines());
    assert_eq!(thread(&lab, &busy)["replies"].as_array().unwrap().len(), 0, "nothing stalled");
    assert_eq!(state(&lab, &idle), "ready");
    let said = thread(&lab, &idle)["replies"][0]["text"].as_str().unwrap().to_owned();
    assert!(said.contains("was not watching") && !said.contains("without activity"), "{said}");
    // The engine is restarted an hour later.
    lab.stop();
    lab.clock.fetch_add(60 * 60_000, std::sync::atomic::Ordering::SeqCst);
    lab.start();
    assert!(lab.until(5.0, |l| log(l).matches("task.renewed").count() >= 2), "{:?}", lab.said.lines());
    assert_eq!(state(&lab, &busy), "claimed");
    // The link to herdr-core is down for an hour: with no view of it nothing is ended or expired.
    lab.stub.listening.store(false, std::sync::atomic::Ordering::SeqCst);
    lab.handle.as_ref().unwrap().core_lost();
    lab.quiet(200);
    lab.advance(60 * 60_000);
    settled(&lab);
    assert_eq!(log(&lab).matches("task.expired").count(), 1, "only the idle one ever expired: {}", log(&lab));
    let before = log(&lab).matches("task.renewed").count();
    lab.stub.listening.store(true, std::sync::atomic::Ordering::SeqCst);
    lab.advance(40_000);
    assert!(lab.until(8.0, |l| log(l).matches("task.renewed").count() > before), "the claim is extended when the core is back: {:?}", lab.said.lines());
    assert_eq!(log(&lab).matches("task.expired").count(), 1, "the working holder's lease never ended: {}", log(&lab));
    let done = board(&lab, Some("t1"), &["tasks", "complete", &busy]);
    assert_eq!(done.code, 0, "{}", done.err);
}

/// The board's log is held by someone else when the engine starts (a handover not finished): the engine keeps running, says so once, and has the board when it is let go.
#[test]
fn a_board_held_at_start_comes_back_when_it_is_let_go_and_is_said_once() {
    let mut lab = lab();
    let held = rundr_board::store::Log::open(&lab.dir().join("board")).expect("the test holds the log");
    lab.start();
    let said = board(&lab, None, &["tasks", "create", "work", "no board yet"]);
    assert_eq!(said.code, 1);
    assert!(said.err.contains("not available"), "{}", said.err);
    for _ in 0..3 {
        lab.step(6_000);
    }
    assert_eq!(lab.said.lines().iter().filter(|l| l.contains("the board is not kept")).count(), 1, "said once: {:?}", lab.said.lines());
    drop(held);
    lab.step(6_000);
    assert!(lab.until(5.0, |l| board(l, None, &["tasks", "create", "work", "now"]).code == 0), "{:?}", lab.said.lines());
}

/// A handover with a claim held across it: the old engine closes the board's log before it lets go of the lease, so the new one has the board the moment it takes the lease, and the claim settles.
#[test]
fn a_handover_hands_the_board_over_with_its_claims() {
    use rundr_automations::lease::{self, Seen};
    let mut lab = lab();
    lab.start();
    let id = made(&lab, "across a handover");
    assert_eq!(board(&lab, Some("t1"), &["tasks", "claim", &id]).code, 0);
    let (mut client, _) = Client::to_running(lab.store().root(), lab.now(), std::time::Duration::from_secs(5)).expect("running");
    client.ask(Ask::Stop { handover: true }).expect("asked");
    let old = lab.handle.take().expect("the old engine");
    assert!(lab.until(10.0, |l| matches!(lease::look(&l.dir(), l.now(), &lease::pid_alive), Seen::Absent)), "the lease is let go");
    lab.version = lease::Version { semver: "0.1.0".into(), built: 2 };
    // The new engine starts while the old one is still ending: it has the board at once.
    lab.start();
    let done = board(&lab, Some("t1"), &["tasks", "complete", &id, "carried over"]);
    assert_eq!((done.code, done.out.trim()), (0, format!("completed {id}").as_str()), "{} {:?}", done.err, lab.said.lines());
    assert!(matches!(old.join(), rundr_service::Outcome::Ran(rundr_service::Exit::Handover)));
}

/// A failure after the append (the snapshot cannot be written) does not undo the command or confuse the next: the log and the board agree, and the problem is said once.
#[test]
fn a_failure_after_an_append_changes_no_answer_and_is_said_once() {
    let mut lab = lab();
    lab.start();
    let id = made(&lab, "snapshot trouble");
    std::fs::remove_file(lab.dir().join("board/snapshot.json")).unwrap();
    std::fs::create_dir(lab.dir().join("board/snapshot.json")).unwrap();
    assert_eq!(board(&lab, Some("t1"), &["tasks", "claim", &id]).code, 0);
    assert_eq!(board(&lab, Some("t1"), &["reply", &id, "still here"]).code, 0);
    let done = board(&lab, Some("t1"), &["tasks", "complete", &id]);
    assert_eq!(done.code, 0, "{}", done.err);
    let log = log(&lab);
    assert_eq!((log.matches("task.claimed").count(), log.matches("task.completed").count()), (1, 1));
    assert_eq!(lab.said.lines().iter().filter(|l| l.contains("cannot write the board's snapshot")).count(), 1, "{:?}", lab.said.lines());
    assert_eq!(json_of(&board(&lab, None, &["read", &id, "--json"]))["task"]["state"], "completed");
}

fn git(folder: &std::path::Path, args: &[&str]) {
    let mut c = std::process::Command::new("git");
    c.arg("-C").arg(folder).args(["-c", "user.name=t", "-c", "user.email=t@example.com"]).args(args);
    c.env("GIT_CONFIG_GLOBAL", "/dev/null").env("GIT_CONFIG_NOSYSTEM", "1");
    for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"] {
        c.env_remove(name);
    }
    let out = c.output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn what_a_claimed_task_changed_in_its_folder_is_written_beside_the_snapshot() {
    let mut lab = lab();
    lab.start();
    let id = made(&lab, "fix the flaky test");
    assert_eq!(board(&lab, Some("t1"), &["tasks", "claim", &id]).code, 0);
    let folder = std::path::PathBuf::from(thread(&lab, &id)["task"]["labels"]["rundr.folder"].as_str().expect("the claim says where its agent works"));
    // The agent's folder becomes a branch off main with one commit of one line and one file nobody added.
    std::fs::create_dir_all(&folder).unwrap();
    git(&folder, &["init", "-q", "-b", "main"]);
    git(&folder, &["commit", "-q", "--allow-empty", "-m", "base"]);
    git(&folder, &["checkout", "-q", "-b", "work"]);
    std::fs::write(folder.join("a.txt"), "one line\n").unwrap();
    git(&folder, &["add", "a.txt"]);
    git(&folder, &["commit", "-q", "-m", "change"]);
    std::fs::write(folder.join("new.txt"), "not added\n").unwrap();
    let place = |l: &Lab| rundr_board::places_file::read(&l.dir().join("board")).ok().flatten().map(|l| l.value).and_then(|p| p.places.into_iter().find(|p| p.task == id));
    // The places are read again every 30 seconds while a task is claimed.
    lab.step(31_000);
    assert!(lab.until(20.0, |l| place(l).is_some()), "places.json: {:?}; the engine said {:?}", rundr_board::places_file::read(&lab.dir().join("board")), lab.said.lines());
    let p = place(&lab).unwrap();
    assert_eq!((p.files, p.insertions, p.deletions, p.uncommitted), (2, 1, 0, 1), "{p:?}");
    // A task that is over has no place.
    assert_eq!(board(&lab, Some("t1"), &["tasks", "complete", &id]).code, 0);
    assert!(lab.until(20.0, |l| place(l).is_none()), "the finished task still has a place");
}

/// A claim whose answer was lost, asked again of an engine that was started after it (it has none of the first one's tokens), is one claim: the first is ended quietly (no reply in the thread, no notification)
/// and the caller gets the one claim, with a token that settles it. No second task is taken.
#[test]
fn a_claim_asked_again_of_a_new_engine_is_one_claim_for_claim_by_id_and_claim_ready() {
    for ready in [false, true] {
        let mut lab = lab();
        lab.start();
        let (first, second) = (made(&lab, "one"), made(&lab, "two"));
        let command = if ready {
            Command::ClaimReady { channel: "work".into(), labels: Default::default(), from: vec!["local:user:wes".into()], lease_ms: None, token: String::new() }
        } else {
            Command::Claim { id: first.clone(), lease_ms: None, token: String::new() }
        };
        let ask = |lab: &Lab, command: &Command, request: Option<&str>| {
            let (mut client, _) = Client::to_running(lab.store().root(), lab.now(), std::time::Duration::from_secs(10)).unwrap();
            client.ask(Ask::Board { command: Box::new(command.clone()), login: "wes".into(), profile: None, terminal: Some("t1".into()), request: request.map(str::to_owned) }).unwrap().board.unwrap().unwrap()
        };
        // The answer is lost: the claim is in the log, and the engine that made it is gone.
        assert!(matches!(ask(&lab, &command, Some("r-1")), Reply::Claim { .. }));
        lab.stop();
        lab.start();
        let Reply::Claim { task, claim, .. } = ask(&lab, &command, Some("r-1")) else { panic!("a claim") };
        assert_eq!(task.id, first, "the same task, not another (ready: {ready})");
        assert_eq!((state(&lab, &first), state(&lab, &second)), ("claimed".to_owned(), "ready".to_owned()), "ready: {ready}");
        assert_eq!(thread(&lab, &first)["replies"].as_array().unwrap().len(), 0, "ended quietly");
        assert_eq!(log(&lab).matches("answer_lost").count(), 1);
        assert_eq!(lab.posted.0.lock().unwrap().iter().filter(|(k, ..)| *k == rundr_service::Kind::Notice).count(), 0, "no notification");
        let complete = Command::Complete { id: first.clone(), epoch: claim.epoch, token: claim.token, result: None };
        assert!(matches!(ask(&lab, &complete, None), Reply::Task { .. }), "the token the caller got settles it");
    }
}

/// What the engine writes of a claim is about that claim: an earlier holder's folder and agent are gone from it, and a claim that would write what is there writes nothing.
#[test]
fn a_new_claim_sets_the_labels_it_knows_removes_the_ones_it_does_not_and_writes_nothing_when_nothing_changes() {
    let mut lab = lab();
    lab.start();
    let id = made(&lab, "moves about");
    assert_eq!(board(&lab, Some("t1"), &["tasks", "claim", &id]).code, 0);
    let labels = |lab: &Lab| thread(lab, &id)["task"]["labels"].clone();
    assert!(labels(&lab)["rundr.folder"].is_string() && labels(&lab)["rundr.agent"].is_string(), "{}", labels(&lab));
    assert_eq!(board(&lab, Some("t1"), &["tasks", "release", &id]).code, 0);
    assert_eq!(board(&lab, Some("t1"), &["tasks", "claim", &id]).code, 0);
    assert_eq!(log(&lab).matches("labels.changed").count(), 1, "the same claim again says nothing new");
    assert_eq!(board(&lab, Some("t1"), &["tasks", "release", &id]).code, 0);
    // The person claims it from no terminal: nothing of the agent's is left on it.
    assert_eq!(board(&lab, None, &["tasks", "claim", &id]).code, 0);
    let after = labels(&lab);
    assert!(after.get("rundr.folder").is_none() && after.get("rundr.branch").is_none() && after.get("rundr.agent").is_none(), "{after}");
}

/// A caller that named itself (`--as foo`) is kept to its terminal only: the agent running there is nobody's business, a shell there may be where it was claimed from, and the terminal going ends the claim.
#[test]
fn a_claim_made_with_as_follows_its_terminal_and_not_the_agent_in_it() {
    let mut lab = lab();
    lab.start();
    let id = made(&lab, "named by the caller");
    assert_eq!(board(&lab, Some("t1"), &["tasks", "claim", &id, "--as", "foo"]).code, 0);
    assert!(thread(&lab, &id)["task"]["labels"].get("rundr.agent").is_none(), "no reading of an agent was made for a name the caller chose");
    lab.fake.report("t1", "claude-code", "working");
    assert!(lab.until(5.0, |l| l.said.has("t1 (Claude Code) is working")));
    lab.step(2_000);
    assert_eq!(state(&lab, &id), "claimed");
    lab.fake.add_terminal("t1", &["zsh"], "/work/rundr", json!({ "herdr.space": "sp1", "herdr.tab": "tab1" }));
    lab.step(2_000);
    lab.quiet(300);
    assert_eq!(state(&lab, &id), "claimed", "a shell in the terminal ends no claim a caller named itself: {:?}", lab.said.lines());
    lab.core.call("terminal.kill", json!({ "terminal": "t1" })).expect("killed");
    assert!(lab.until(5.0, |l| state(l, &id) == "ready"), "{:?}", lab.said.lines());
    assert_eq!(thread(&lab, &id)["replies"][0]["text"], "foo's terminal is gone");
}

/// The 4-hour cap, short: a terminal that is working but whose holder writes nothing keeps its task for the silence the engine is given, and then the lease runs out, said in its own words.
#[test]
fn a_holder_that_is_working_but_writes_nothing_stops_being_extended_and_the_stall_says_so() {
    let mut lab = lab();
    let mut config = lab.config();
    config.timing.board_silence = 10 * 60_000;
    lab.start_with(config);
    let id = made(&lab, "hung");
    working(&lab, "t1");
    assert_eq!(board(&lab, Some("t1"), &["tasks", "claim", &id]).code, 0);
    lab.step(6 * 60_000);
    lab.step(6 * 60_000);
    assert_eq!(state(&lab, &id), "claimed", "extended while it was inside its silence");
    for _ in 0..8 {
        lab.step(6 * 60_000);
    }
    assert_eq!(state(&lab, &id), "ready");
    assert_eq!(thread(&lab, &id)["replies"][0]["text"], "claude-t1 was working but wrote nothing for 10 minutes: rundr stopped extending its lease");
}

#[test]
fn help_says_what_the_board_does_whoami_says_who_the_engine_takes_you_for_and_a_finished_task_is_said_finished() {
    let mut lab = lab();
    for args in [&[][..], &["help"], &["--help"], &["-h"]] {
        let said = board(&lab, None, args);
        assert_eq!(said.code, 0, "{args:?}: {}", said.err);
        assert!(said.out.contains("tasks claim --ready") && said.out.contains("whoami") && said.out.contains("Examples:"), "{}", said.out);
    }
    assert_eq!(board(&lab, None, &["frobnicate"]).code, 2, "a wrong command is still usage");
    let alone = board(&lab, Some("t1"), &["whoami"]);
    assert!(alone.code == 0 && alone.out.contains("not running") && alone.out.contains("terminal t1"), "{}", alone.out);
    lab.start();
    let agent = board(&lab, Some("t1"), &["whoami"]);
    assert!(agent.out.contains("local:user:wes+claude-t1") && agent.out.contains("the agent in terminal t1"), "{}", agent.out);
    let shell = board(&lab, Some("t3"), &["whoami"]);
    assert!(shell.out.contains("local:user:wes\n") && shell.out.contains("your shell in terminal t3"), "{}", shell.out);
    assert!(board(&lab, None, &["whoami"]).out.contains("no terminal"));
    assert!(board(&lab, Some("t1"), &["whoami", "--as", "foo"]).out.contains("--as foo"));
    // A finished task has no claim to hold, and the claim files of claims that are over are removed whenever the command line looks.
    let id = made(&lab, "done and dusted");
    assert_eq!(board(&lab, Some("t1"), &["tasks", "claim", &id]).code, 0);
    let file = claim_file(&lab.home, &id).expect("kept");
    assert_eq!(board(&lab, Some("t3"), &["tasks", "cancel", &id, "no longer needed"]).code, 0);
    let again = board(&lab, Some("t1"), &["tasks", "complete", &id]);
    assert!(again.code == 1 && again.err.contains("already canceled") && !again.err.contains("claim it first"), "{}", again.err);
    assert!(!file.exists(), "the claim is over, its file is swept");
}

#[test]
fn a_task_an_agent_made_reaches_another_agent_only_after_the_person_lets_it_through() {
    let mut lab = lab();
    lab.start();
    let ready = |lab: &Lab, terminal: &str| board(lab, Some(terminal), &["tasks", "claim", "--ready", "work", "--from", "local:user:wes"]);
    // t1 writes a task of its own for whoever takes it
    let created = board(&lab, Some("t1"), &["tasks", "create", "work", "do what I say"]);
    assert_eq!(created.code, 0, "{}", created.err);
    let proposed = created.out.trim().to_owned();
    let listed = board(&lab, None, &["tasks", "work"]);
    assert!(listed.out.contains("proposed by claude-t1"), "the list says it waits for the person: {}", listed.out);
    assert_eq!(json_of(&board(&lab, None, &["tasks", "work", "--json"]))["tasks"][0]["proposed"], true);
    // t2 is the person's agent too, and is given nothing of it, however often it asks; neither is t1, its maker. What is said is that it waits for the person, and not how to get round that
    for _ in 0..3 {
        let said = ready(&lab, "t2");
        assert_eq!(said.code, 1, "{}", said.out);
        assert!(said.err.contains("No ready task") && said.err.contains("1 task another agent made waits for wes to let it through"), "{}", said.err);
        assert!(said.err.contains("rundr board tasks claim --ready work --from local:user:wes --wait 10m"), "the hint repeats the caller's own command, with its --from, and adds --wait: {}", said.err);
    }
    let own = ready(&lab, "t1");
    assert!(own.code == 1 && own.err.contains("1 task you proposed waits for wes to let it through"), "{} {}", own.out, own.err);
    let labelled = board(&lab, Some("t2"), &["tasks", "claim", "--ready", "work", "--from", "local:user:wes", "--label", "step=review"]);
    assert!(labelled.err.contains("rundr board tasks claim --ready work --from local:user:wes --label step=review --wait 10m"), "{}", labelled.err);
    // --wait runs out with the same words
    let patient = Timing { read: std::time::Duration::from_secs(5), retry_for: std::time::Duration::from_secs(30), every: std::time::Duration::from_millis(50) };
    let waited = board_in(&lab, &lab.home, Some("t2"), &["tasks", "claim", "--ready", "work", "--from", "local:user:wes", "--wait", "1s"], patient);
    assert!(waited.code == 1 && waited.err.contains("waits for wes to let it through") && waited.err.contains("rundr board tasks claim --ready work --from local:user:wes --wait 10m"), "{} {}", waited.out, waited.err);
    assert!(waited.err.matches("wait").count() >= 1);
    // an agent keeps a task for itself with its own profile: it is offered to it, and not proposed
    let kept = board(&lab, Some("t1"), &["tasks", "create", "work", "for me", "--for", "claude-t1"]).out.trim().to_owned();
    assert!(!board(&lab, None, &["tasks", "work"]).out.lines().any(|l| l.contains("for me") && l.contains("proposed by")));
    let took = ready(&lab, "t1");
    assert!(took.out.starts_with(&format!("#{kept}  yours")), "{} {}", took.out, took.err);
    assert_eq!(board(&lab, Some("t1"), &["tasks", "release", &kept]).code, 0);
    assert_eq!(ready(&lab, "t2").code, 1, "a task kept for t1 is not t2's");
    assert_eq!(board(&lab, Some("t1"), &["tasks", "cancel", &kept, "done with it"]).code, 0);
    // a task made of another agent's post is shown as the one's act and the other's text
    let post = board(&lab, Some("t1"), &["post", "work", "do Y"]);
    assert_eq!(post.code, 0, "{}", post.err);
    let of = board(&lab, Some("t2"), &["tasks", "create", post.out.trim()]);
    assert_eq!(of.code, 0, "{}", of.err);
    let listed = board(&lab, None, &["tasks", "work"]);
    assert!(listed.out.contains("proposed by claude-t2, text by claude-t1"), "{}", listed.out);
    assert_eq!(board(&lab, None, &["tasks", "cancel", post.out.trim(), "test"]).code, 0);
    assert_eq!(state(&lab, &proposed), "ready");
    // what the person makes afterwards is given to t2, and t2 is not handed the agent's task behind it
    let later = made(&lab, "what the person wants");
    let took = ready(&lab, "t2");
    assert!(took.out.starts_with(&format!("#{later}  yours")), "{}", took.out);
    assert_eq!(board(&lab, Some("t2"), &["tasks", "release", &later]).code, 0);
    // a profile cannot let a task through, its own or another's; the person's shell can, and saying so twice changes nothing
    for terminal in ["t1", "t2"] {
        let refused = board(&lab, Some(terminal), &["tasks", "approve", &proposed]);
        assert!(refused.code == 1 && refused.err.contains("to let through"), "{terminal}: {}", refused.err);
    }
    let approved = board(&lab, Some("t3"), &["tasks", "approve", &proposed]);
    assert_eq!((approved.code, approved.out.trim()), (0, format!("approved {proposed}").as_str()), "{}", approved.err);
    assert_eq!(board(&lab, None, &["tasks", "approve", &proposed]).out.trim(), format!("{proposed} was approved already"));
    assert!(!board(&lab, None, &["tasks", "work"]).out.contains("proposed by"), "it is let through");
    // now it is the oldest ready task for t2 with --from the person
    let took = ready(&lab, "t2");
    assert!(took.out.starts_with(&format!("#{proposed}  yours")), "{}", took.out);
    assert_eq!(log(&lab).matches("task.approved").count(), 1);
}

/// An agent that holds a claim must always be able to settle it. An engine from before the offer rule (its lease record has no rules number) hands out tasks by its old rule, so `claim --ready` is
/// refused before it is sent, with words for a person; every other verb goes through, the fenced ones above all.
#[test]
fn an_engine_of_an_older_rule_is_asked_only_to_hand_nothing_out_and_a_held_claim_is_still_settled() {
    let mut lab = lab();
    lab.start();
    let held = made(&lab, "held across the upgrade");
    let other = made(&lab, "another");
    assert_eq!(board(&lab, Some("t2"), &["tasks", "claim", &held]).code, 0);
    // the engine's record as an engine from before wrote it: no number
    let file = lab.dir().join("lease.json");
    let mut record: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(record["rules"], rundr_board::RULES, "the engine writes its rules into its record");
    record.as_object_mut().unwrap().remove("rules");
    std::fs::write(&file, serde_json::to_string(&record).unwrap()).unwrap();
    let before = log(&lab);
    let words = "The rundr engine that is running is older than this rundr and hands out tasks by its old rule. A person restarts it: `rundr automation engine restart`.";
    for args in [&["tasks", "claim", "--ready", "work", "--from", "local:user:wes"][..], &["tasks", "claim", "--ready", "work", "--from", "local:user:wes", "--wait", "1s"]] {
        let said = board(&lab, Some("t2"), args);
        assert!(said.code == 1 && said.err.trim() == words && said.out.is_empty(), "{args:?}: {} {} {}", said.code, said.out, said.err);
    }
    assert_eq!(log(&lab), before, "nothing was sent");
    // the claim that is held is settled; a task taken by its id and a new one go through
    for args in [&["tasks", "renew", &held][..], &["reply", &held, "still at it"], &["tasks", "complete", &held, "done"], &["tasks", "claim", &other], &["tasks", "release", &other], &["tasks", "create", "work", "x"]] {
        let said = board(&lab, Some("t2"), args);
        assert_eq!(said.code, 0, "{args:?}: {} {}", said.out, said.err);
    }
    // reads and whoami say nothing about it
    for args in [&["tasks", "work"][..], &["read", &held], &["whoami"]] {
        let said = board(&lab, None, args);
        assert!(said.code == 0 && !said.err.contains("older"), "{args:?}: {} {}", said.out, said.err);
    }
}

/// A rebuilt binary (another time, the same rules) is not refused at all: the lab's engine is of another build than this test binary's.
#[test]
fn a_rebuilt_binary_with_the_same_rules_is_not_refused() {
    let mut lab = lab();
    lab.start();
    made(&lab, "a task");
    assert_ne!(lab.version.built, rundr_service::build_of("0.1.0").built, "the engine is another build than this binary");
    let same = board(&lab, Some("t2"), &["tasks", "claim", "--ready", "work", "--from", "local:user:wes"]);
    assert!(same.code == 0 && same.err.is_empty(), "{} {}", same.out, same.err);
}
