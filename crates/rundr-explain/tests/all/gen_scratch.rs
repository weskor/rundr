//! Every scratch directory (`explain-mr-*`, made in the run's own temp root, `GenOpts.tmp`) is removed on every way a run can end: a checked
//! walkthrough, a summary, a kept file, each failure of the CLI, a cancel, a timeout, the owner's kill-and-clean, and the process leaving while a
//! run is still going on. Both CLIs. The shared temp directory is never looked at: each world has a temp root of its own, so a leak is an entry in it.
//! The scratch directory (omp's holds symlinks to the login databases) is the owner's alone.
use crate::common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use common::fake::*;
use common::fixtures::*;
use rundr_explain::generator::llm::{Cancel, Reason};
use rundr_explain::generator::{CliChoice, GenError, GenOpts, Outcome, Status, generate};
use serde_json::json;

const EXISTING: &str = "{\"version\":1,\"kind\":\"walkthrough\",\"title\":\"The walkthrough Wes already has\"}\n";
const CHILD: &str = "RUNDR_SCRATCH_TEST_CHILD";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Who {
    Claude,
    Omp,
}

struct W {
    who: Who,
    repo: GenRepo,
    bin: Bin,
    good: String,
    bad: String,
}

fn world(who: Who) -> W {
    let repo = gen_repo();
    let (_, diff) = rundr_explain::diff::load(&repo.repo.path, &repo.base, &repo.head).expect("diff");
    let answer = good_answer(&diff);
    let mut broken = answer.clone();
    broken["steps"][1]["excerpt"] = json!("+this line is in no hunk");
    let bin = make_bin_with(&repo.work, if who == Who::Claude { Claude::Fake } else { Claude::None }, if who == Who::Omp { OmpBin::Fake } else { OmpBin::None });
    W { who, repo, bin, good: answer.to_string(), bad: broken.to_string() }
}

/// What a clean answer, a broken one and the other ways a call goes wrong look like to each CLI.
impl W {
    fn says(&self, calls: Vec<Call>) {
        match self.who {
            Who::Claude => self.bin.set(&Scenario { calls, ..Scenario::default() }),
            Who::Omp => self.bin.set_omp(&OmpScenario { calls, ..OmpScenario::default() }),
        }
    }

    fn answer(&self, text: &str) -> Call {
        match self.who {
            Who::Claude => answer(text),
            Who::Omp => omp_answer(text),
        }
    }

    fn error_answer(&self) -> Call {
        match self.who {
            Who::Claude => error_envelope("Credit balance is too low"),
            Who::Omp => Stream::new("x").stopping("error", "Credit balance is too low").call(),
        }
    }

    fn out(&self, existing: bool) -> PathBuf {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let path = self.repo.work.path.join(format!("scratch-out-{}", COUNT.fetch_add(1, Ordering::Relaxed))).join("walkthrough.json");
        if existing {
            fs::create_dir_all(path.parent().expect("parent")).expect("dir");
            fs::write(&path, EXISTING).expect("existing file");
        }
        path
    }

    fn opts(&self, out: &Path) -> GenOpts {
        let mut opts = GenOpts::new(self.repo.change.clone());
        opts.out = Some(out.to_path_buf());
        opts.cli = if self.who == Who::Claude { CliChoice::Claude } else { CliChoice::Omp };
        opts.timeout = Duration::from_secs(30);
        opts.env = self.bin.env(&[]);
        opts.home = self.repo.work.path.join("home");
        opts.tmp = self.bin.tmp();
        opts
    }

    fn run(&self, out: &Path, force: bool) -> Result<Outcome, GenError> {
        let mut opts = self.opts(out);
        opts.force = force;
        generate(opts, &|_| {})
    }

    /// Whether the fake has been started for a prompt run (the one that hangs) and has written down its pid (the last thing its record holds).
    fn started(&self) -> bool {
        recorded_pid(&self.bin, self.who)
    }

    fn model_pid(&self) -> i32 {
        match self.who {
            Who::Claude => self.bin.prints()[0].pid,
            Who::Omp => self.bin.omp_prints()[0].pid,
        }
    }

    /// Nothing is left in the run's temp root, and what omp's scratch directory linked to (the login) is still there, untouched.
    fn nothing_left(&self, what: &str) {
        assert!(self.bin.left_in_tmp().is_empty(), "{:?}: {what}: scratch directories were left behind: {:?}", self.who, self.bin.left_in_tmp());
        for (name, text) in [("agent.db", LOGIN_SECRET), ("models.db", "the model catalogue"), ("models.db-wal", "its log")] {
            let kept = fs::read_to_string(self.bin.login_dir().join(name));
            assert_eq!(kept.as_deref().ok(), Some(text), "{:?}: {what}: the login's {name} was changed or removed with the scratch directory", self.who);
        }
    }
}

/// The fake's prompt run has a record with its pid in it (the pid is written last, after the rest of the record).
fn recorded_pid(bin: &Bin, who: Who) -> bool {
    let prints = if who == Who::Claude { bin.prints() } else { bin.omp_prints() };
    prints.iter().any(|r| r.pid > 0)
}

fn model_error(result: Result<Outcome, GenError>) -> Reason {
    match result {
        Err(GenError::Model(err)) => err.reason,
        other => panic!("expected a model CLI error, got {other:?}"),
    }
}

#[test]
fn a_run_that_ends_in_a_walkthrough_a_summary_or_a_kept_file_leaves_nothing_in_the_temp_root() {
    for who in [Who::Claude, Who::Omp] {
        let w = world(who);
        w.says(vec![w.answer(&w.good)]);
        let outcome = w.run(&w.out(false), false).expect("a walkthrough");
        assert_eq!(outcome.status, Status::Walkthrough);
        w.nothing_left("a walkthrough");

        let w = world(who);
        w.says(vec![w.answer(&w.bad), w.answer(&w.bad)]);
        assert_eq!(w.run(&w.out(false), false).expect("a summary").status, Status::Summary);
        w.nothing_left("a summary after two failed checks (two calls, two scratch directories)");

        let w = world(who);
        w.says(vec![w.answer(&w.bad), w.answer(&w.bad)]);
        assert_eq!(w.run(&w.out(true), true).expect("kept").status, Status::KeptExisting);
        w.nothing_left("the existing file kept");

        let w = world(who);
        w.says(vec![w.answer(&w.good)]);
        let out = w.out(true);
        assert!(matches!(w.run(&out, false), Err(GenError::Existing { .. })));
        w.nothing_left("an existing file without force (nothing started)");
    }
}

/// How a case sets the fake up for its world.
type SetUp = Box<dyn Fn(&W)>;

#[test]
fn every_failure_of_the_model_cli_leaves_nothing_in_the_temp_root() {
    for who in [Who::Claude, Who::Omp] {
        let cases: Vec<(&str, Reason, SetUp)> = vec![
            ("a non-zero exit", Reason::Exit, Box::new(|w: &W| w.says(vec![exit_with(1, "boom\n", "")]))),
            ("an error answer", Reason::Envelope, Box::new(|w: &W| w.says(vec![w.error_answer()]))),
            ("empty output", Reason::Empty, Box::new(|w: &W| w.says(vec![empty()]))),
            ("output that is no envelope", Reason::Envelope, Box::new(|w: &W| w.says(vec![raw("not json at all\n")]))),
            ("more output than allowed", Reason::TooLarge, Box::new(|w: &W| w.says(vec![Call::Flood { bytes: 4 * 1024 * 1024 + 64 * 1024 }]))),
        ];
        for (name, want, set_up) in cases {
            let w = world(who);
            set_up(&w);
            let out = w.out(true);
            assert_eq!(model_error(w.run(&out, true)), want, "{who:?}: {name}");
            assert_eq!(fs::read_to_string(&out).expect("file"), EXISTING, "{who:?}: {name}: the file is as it was");
            w.nothing_left(name);
        }
    }
}

#[test]
fn a_preflight_that_refuses_leaves_nothing_in_the_temp_root_for_either_cli() {
    // claude: no --tools in its help, an API-key login, a logged-out login, no claude at all, one that cannot start.
    for (name, claude, scenario) in [
        ("no --tools", Claude::Fake, Scenario { help_without_tools: true, ..Scenario::default() }),
        ("an API-key login", Claude::Fake, Scenario { auth: "api-key", ..Scenario::default() }),
        ("a logged-out claude", Claude::Fake, Scenario { auth: "logged-out", ..Scenario::default() }),
        ("an unreadable status", Claude::Fake, Scenario { auth: "garbage", ..Scenario::default() }),
        ("no claude", Claude::None, Scenario::default()),
        ("a claude that cannot start", Claude::Broken, Scenario::default()),
    ] {
        let w = world(Who::Claude);
        let bin = make_bin(&w.repo.work, claude);
        bin.set(&scenario);
        let mut opts = w.opts(&w.out(false));
        opts.env = bin.env(&[]);
        opts.tmp = bin.tmp();
        assert!(matches!(generate(opts, &|_| {}), Err(GenError::Model(_))), "{name}");
        assert!(bin.left_in_tmp().is_empty(), "claude: {name}: {:?}", bin.left_in_tmp());
    }
    // omp: a missing flag, no login, a tool in the probe, a probe that fails, no default model, an unreadable default, a failing config get, one that cannot start.
    for (name, omp, scenario) in [
        ("no --no-tools", OmpBin::Fake, OmpScenario { missing_flags: vec!["--no-tools"], ..OmpScenario::default() }),
        ("no login", OmpBin::Fake, OmpScenario { accounts: "none", ..OmpScenario::default() }),
        ("an unreadable account list", OmpBin::Fake, OmpScenario { accounts: "garbage", ..OmpScenario::default() }),
        ("a tool in the probe", OmpBin::Fake, OmpScenario { probes: vec![Stream::new("ok").declaring(&["bash"]).call()], ..OmpScenario::default() }),
        ("a probe that exits 1", OmpBin::Fake, OmpScenario { probes: vec![exit_with(1, "boom\n", "")], ..OmpScenario::default() }),
        ("no default model", OmpBin::Fake, OmpScenario { default_model: DefaultModel::Unset, ..OmpScenario::default() }),
        ("a default model that is rejected", OmpBin::Fake, OmpScenario { default_model: DefaultModel::Set("anthropic/x:turbo"), ..OmpScenario::default() }),
        ("an unreadable config", OmpBin::Fake, OmpScenario { default_model: DefaultModel::NotJson, ..OmpScenario::default() }),
        ("a failing config get", OmpBin::Fake, OmpScenario { default_model: DefaultModel::Fails, ..OmpScenario::default() }),
        ("no omp", OmpBin::None, OmpScenario::default()),
        ("an omp that cannot start", OmpBin::Broken, OmpScenario::default()),
    ] {
        let w = world(Who::Omp);
        let bin = make_bin_with(&w.repo.work, Claude::None, omp);
        bin.set_omp(&scenario);
        let mut opts = w.opts(&w.out(false));
        opts.env = bin.env(&[]);
        opts.tmp = bin.tmp();
        assert!(matches!(generate(opts, &|_| {}), Err(GenError::Model(_))), "{name}");
        assert!(bin.left_in_tmp().is_empty(), "omp: {name}: {:?}", bin.left_in_tmp());
        assert!(bin.omp_prints().is_empty(), "{name}: nothing with repository data was sent");
    }
}

#[test]
fn auto_that_tries_omp_and_then_claude_leaves_nothing_in_the_temp_root() {
    // omp is refused, claude answers; and both refused.
    let w = world(Who::Claude);
    let bin = make_bin_with(&w.repo.work, Claude::Fake, OmpBin::Fake);
    bin.set(&Scenario { calls: vec![answer(&w.good)], ..Scenario::default() });
    bin.set_omp(&OmpScenario { accounts: "none", ..OmpScenario::default() });
    let mut opts = w.opts(&w.out(false));
    (opts.cli, opts.env, opts.tmp) = (CliChoice::Auto, bin.env(&[]), bin.tmp());
    assert_eq!(generate(opts, &|_| {}).expect("claude answered").status, Status::Walkthrough);
    assert!(bin.left_in_tmp().is_empty(), "{:?}", bin.left_in_tmp());

    bin.set(&Scenario { auth: "api-key", ..Scenario::default() });
    let mut opts = w.opts(&w.out(false));
    (opts.cli, opts.env, opts.tmp) = (CliChoice::Auto, bin.env(&[]), bin.tmp());
    assert!(matches!(generate(opts, &|_| {}), Err(GenError::Model(_))));
    assert!(bin.left_in_tmp().is_empty(), "{:?}", bin.left_in_tmp());
}

#[test]
fn a_cancel_while_the_model_runs_and_one_raised_before_it_starts_leave_nothing_in_the_temp_root() {
    for who in [Who::Claude, Who::Omp] {
        let w = world(who);
        w.says(vec![hang()]);
        let (cancel, worker) = {
            let mut opts = w.opts(&w.out(false));
            let cancel = Cancel::new();
            opts.cancel = cancel.clone();
            (cancel, std::thread::spawn(move || generate(opts, &|_| {})))
        };
        assert!(wait_for(Duration::from_secs(20), || w.started()), "{who:?}: the model was never started");
        assert!(!w.bin.left_in_tmp().is_empty(), "{who:?}: the run has its scratch directory while it runs");
        cancel.cancel();
        assert_eq!(model_error(worker.join().expect("worker")), Reason::Cancelled, "{who:?}");
        assert!(!is_alive(w.model_pid()), "{who:?}: the model is gone");
        w.nothing_left("a cancel");

        let w = world(who);
        w.says(vec![w.answer(&w.good)]);
        let opts = w.opts(&w.out(false));
        opts.cancel.cancel();
        assert_eq!(model_error(generate(opts, &|_| {})), Reason::Cancelled);
        w.nothing_left("a cancel raised before the start");
    }
}

#[test]
fn the_owner_s_kill_and_clean_removes_the_scratch_directories_at_once_and_the_run_still_ends_without_leaving_any() {
    for who in [Who::Claude, Who::Omp] {
        let w = world(who);
        w.says(vec![hang()]);
        let (cancel, worker) = {
            let mut opts = w.opts(&w.out(false));
            let cancel = Cancel::new();
            opts.cancel = cancel.clone();
            (cancel, std::thread::spawn(move || generate(opts, &|_| {})))
        };
        assert!(wait_for(Duration::from_secs(20), || w.started()), "{who:?}: the model was never started");
        assert!(!w.bin.left_in_tmp().is_empty());
        cancel.kill_and_clean();
        w.nothing_left("right after kill_and_clean, before the worker has ended");
        assert!(wait_for(Duration::from_secs(5), || !is_alive(w.model_pid())), "{who:?}: the model survived the SIGKILL");
        assert!(worker.join().expect("worker").is_err(), "{who:?}: the killed model's run failed");
        w.nothing_left("after the worker ended");
    }
}

#[test]
fn a_temp_root_that_is_not_an_absolute_existing_directory_is_a_spawn_failure_that_creates_nothing() {
    for who in [Who::Claude, Who::Omp] {
        let w = world(who);
        w.says(vec![w.answer(&w.good)]);
        for tmp in [PathBuf::from("relative/tmp"), w.repo.work.path.join("no-such-root")] {
            let mut opts = w.opts(&w.out(false));
            opts.tmp = tmp.clone();
            assert_eq!(model_error(generate(opts, &|_| {})), Reason::Spawn, "{who:?}: {}", tmp.display());
        }
        assert!(!w.repo.work.path.join("no-such-root").exists() && !Path::new("relative").exists());
        w.w_nothing_started();
    }
}

impl W {
    fn w_nothing_started(&self) {
        assert!(self.bin.records().is_empty() && self.bin.omp_records().is_empty(), "{:?}: no CLI was started without a place for its scratch directory", self.who);
    }
}

#[test]
fn the_scratch_directory_and_the_agent_directory_with_the_links_to_the_login_are_the_owner_s_alone() {
    let w = world(Who::Claude);
    w.says(vec![w.answer(&w.good)]);
    w.run(&w.out(false), false).expect("a walkthrough");
    assert_eq!(w.bin.prints()[0].modes[0], "drwx------", "claude: the scratch directory it runs in");

    let w = world(Who::Omp);
    w.says(vec![w.answer(&w.good)]);
    w.run(&w.out(false), false).expect("a walkthrough");
    let records = w.bin.omp_records();
    assert!(records.iter().any(|r| r.kind == "print") && records.iter().any(|r| r.kind == "config"));
    for record in &records {
        if record.kind == "config" {
            // It runs in a scratch directory of its own against the real agent directory (the user's, and not ours to change).
            assert_eq!(record.modes[0], "drwx------", "omp config: its working directory");
        } else {
            assert_eq!(record.modes, ["drwx------"; 3].map(String::from), "omp {}: working directory, scratch directory, agent directory", record.kind);
        }
    }
}

/// Run as a child of [`a_process_that_exits_while_a_run_is_going_on_removes_its_scratch_directories_and_kills_the_model`]: it starts a run that
/// hangs, waits until the model is running and leaves the process with `exit`, as a headless app does when its script ends. In an ordinary run
/// (no `CHILD` in the environment) it has nothing to do.
#[test]
fn scratch_exit_child() {
    let Ok(bin_dir) = std::env::var(CHILD) else { return };
    let get = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name}"));
    let bin = Bin { dir: PathBuf::from(bin_dir) };
    let change = rundr_explain::store::read_change_file(Path::new(&get("RUNDR_SCRATCH_TEST_CHANGE"))).expect("change");
    let who = if get("RUNDR_SCRATCH_TEST_WHO") == "omp" { Who::Omp } else { Who::Claude };
    let mut opts = GenOpts::new(change);
    opts.out = Some(PathBuf::from(get("RUNDR_SCRATCH_TEST_OUT")));
    opts.cli = if who == Who::Omp { CliChoice::Omp } else { CliChoice::Claude };
    opts.timeout = Duration::from_secs(120);
    opts.env = bin.env(&[]);
    opts.home = PathBuf::from(get("RUNDR_SCRATCH_TEST_HOME"));
    opts.tmp = bin.tmp();
    std::thread::spawn(move || {
        let _ = generate(opts, &|_| {});
    });
    let started = wait_for(Duration::from_secs(30), || recorded_pid(&bin, who));
    assert!(started, "the model never started");
    // The run is in its call, with its scratch directory on disk. Leave the way a process ends: `exit`, which runs the `atexit` hooks.
    std::process::exit(0);
}

#[test]
fn a_process_that_exits_while_a_run_is_going_on_removes_its_scratch_directories_and_kills_the_model() {
    if std::env::var(CHILD).is_ok() {
        return;
    }
    for who in [Who::Claude, Who::Omp] {
        let w = world(who);
        w.says(vec![hang()]);
        let out = w.out(false);
        let status = Command::new(std::env::current_exe().expect("this test binary"))
            .args(["--exact", "gen_scratch::scratch_exit_child", "--nocapture", "--test-threads=1"])
            .env(CHILD, &w.bin.dir)
            .env("RUNDR_SCRATCH_TEST_CHANGE", w.repo.change_file())
            .env("RUNDR_SCRATCH_TEST_WHO", if who == Who::Omp { "omp" } else { "claude" })
            .env("RUNDR_SCRATCH_TEST_OUT", &out)
            .env("RUNDR_SCRATCH_TEST_HOME", w.repo.work.path.join("home"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .expect("start the child");
        assert!(status.success(), "{who:?}: {status}");
        assert!(w.started(), "{who:?}: the child never ran the model");
        assert!(wait_for(Duration::from_secs(5), || !is_alive(w.model_pid())), "{who:?}: the model of a process that left is still running");
        w.nothing_left("the process exiting");
        assert!(!out.exists());
    }
}

/// A second or more each (a model that hangs until its timeout, thousands of files, processes started over and over): the fast tier skips what is in `slow` (`scripts/test.sh`).
mod slow {
    use super::*;

    #[test]
    fn a_timeout_leaves_nothing_in_the_temp_root_and_kills_the_model() {
        for who in [Who::Claude, Who::Omp] {
            let w = world(who);
            w.says(vec![hang()]);
            let mut opts = w.opts(&w.out(false));
            opts.timeout = Duration::from_millis(1500);
            assert_eq!(model_error(generate(opts, &|_| {})), Reason::Timeout, "{who:?}");
            assert!(!is_alive(w.model_pid()), "{who:?}");
            w.nothing_left("a timeout");
        }
    }
}
