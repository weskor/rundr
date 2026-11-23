//! The CLI as a real process (the `rundr-explain` binary, which runs the same `cli::run` as `rundr explain`): the
//! signal handling and the real exit codes, under a PATH that holds only the fake `claude` and basic tools.
mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use common::fake::*;
use common::fixtures::*;
use serde_json::{Value, json};

const EXISTING: &str = "{\"version\":1,\"kind\":\"walkthrough\",\"title\":\"The walkthrough Wes already has\"}\n";

struct Exit {
    code: Option<i32>,
    signal: Option<i32>,
    stdout: String,
    stderr: String,
}

struct Running {
    pid: i32,
    done: std::thread::JoinHandle<Exit>,
}

impl Running {
    fn kill(&self, signal: i32) {
        // SAFETY: sends a signal to the child this test started and still owns (it has not been waited for).
        unsafe { libc::kill(self.pid, signal) };
    }

    fn wait(self) -> Exit {
        self.done.join().expect("waiter")
    }
}

/// Starts the CLI with `bin` as its whole PATH and the named API keys in its environment.
fn start(bin: &Bin, home: &Path, args: &[String]) -> Running {
    use std::os::unix::process::ExitStatusExt;
    fs::create_dir_all(home).expect("home");
    let child = Command::new(env!("CARGO_BIN_EXE_rundr-explain"))
        .args(args)
        .env_clear()
        .env("PATH", &bin.dir)
        .env("HOME", &bin.dir)
        .env("RUNDR_HOME", home)
        .env("TMPDIR", bin.tmp())
        .env("ANTHROPIC_API_KEY", "sk-ant-secret-1")
        .env("OPENAI_API_KEY", "sk-secret-2")
        .current_dir(home)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start the CLI");
    let pid = i32::try_from(child.id()).expect("pid");
    let done = std::thread::spawn(move || {
        let out = child.wait_with_output().expect("wait");
        Exit {
            code: out.status.code(),
            signal: out.status.signal(),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        }
    });
    Running { pid, done }
}

struct World {
    repo: GenRepo,
    good: String,
}

fn world() -> World {
    let repo = gen_repo();
    let (_, diff) = rundr_explain::diff::load(&repo.repo.path, &repo.base, &repo.head).expect("diff");
    let good = good_answer(&diff).to_string();
    World { repo, good }
}

impl World {
    fn home(&self) -> PathBuf {
        self.repo.work.path.join("home")
    }

    fn target(&self, existing: bool, name: &str) -> PathBuf {
        let path = self.repo.work.path.join(name).join("walkthrough.json");
        if existing {
            fs::create_dir_all(path.parent().expect("parent")).expect("dir");
            fs::write(&path, EXISTING).expect("existing");
        }
        path
    }

    fn generate_args(&self, out: &Path, extra: &[&str]) -> Vec<String> {
        let mut args = vec!["generate".to_string(), format!("--change={}", self.repo.change_file().display()), format!("--out={}", out.display()), "--json".to_string()];
        args.extend(extra.iter().map(|s| s.to_string()));
        args
    }
}

fn last_json(text: &str) -> Value {
    Ran::json_lines(text).pop().unwrap_or(Value::Null)
}

fn hang_with_grandchild(w: &World, bin: &Bin, name: &str, ignore_sigterm: bool) -> PathBuf {
    let pid_file = w.repo.work.path.join(name);
    bin.set(&Scenario { calls: vec![Call::Hang { grandchild: Some((pid_file.clone(), ignore_sigterm)), on_sigterm: None }], ..Scenario::default() });
    pid_file
}

#[test]
fn sigterm_and_sigint_to_the_cli_kill_the_grandchild_remove_the_scratch_directory_and_exit_2() {
    for (name, signal) in [("SIGTERM", libc::SIGTERM), ("SIGINT", libc::SIGINT)] {
        let w = world();
        let bin = make_bin(&w.repo.work, Claude::Fake);
        let pid_file = hang_with_grandchild(&w, &bin, "term.pid", false);
        let out = w.target(true, "sig-out");
        let running = start(&bin, &w.home(), &w.generate_args(&out, &["--force"]));

        assert!(wait_for(Duration::from_secs(20), || read_pid(&pid_file).is_some()), "{name}: no grandchild");
        let grandchild = read_pid(&pid_file).expect("pid");
        let call = bin.prints().remove(0);
        assert!(is_alive(grandchild) && is_alive(call.pid) && call.cwd.exists());

        running.kill(signal);
        let exit = running.wait();
        assert_eq!((exit.code, exit.signal, exit.stdout.as_str()), (Some(2), None, ""), "{name}: {}", exit.stderr);
        let error = last_json(&exit.stderr);
        assert_eq!((error["phase"].as_str(), error["code"].as_i64(), error["reason"].as_str()), (Some("error"), Some(2), Some("cancelled")), "{name}");
        assert!(wait_for(Duration::from_secs(3), || !is_alive(grandchild)), "{name}: grandchild survived");
        assert!(!is_alive(call.pid), "{name}: the CLI child survived");
        assert!(!call.cwd.exists() && bin.left_in_tmp().is_empty(), "{name}: scratch directory left behind: {:?}", bin.left_in_tmp());
        assert_eq!(fs::read_to_string(&out).expect("file"), EXISTING);
    }
}

#[test]
fn sigterm_with_a_grandchild_that_ignores_it_sigkill_follows_and_the_cli_still_exits_2() {
    let w = world();
    let bin = make_bin(&w.repo.work, Claude::Fake);
    let pid_file = hang_with_grandchild(&w, &bin, "stubborn.pid", true);
    let out = w.target(true, "stubborn-out");
    let running = start(&bin, &w.home(), &w.generate_args(&out, &["--force"]));
    assert!(wait_for(Duration::from_secs(20), || read_pid(&pid_file).is_some()));
    let grandchild = read_pid(&pid_file).expect("pid");

    let started = Instant::now();
    running.kill(libc::SIGTERM);
    let exit = running.wait();
    assert_eq!(exit.code, Some(2), "{}", exit.stderr);
    assert!(started.elapsed() < Duration::from_secs(6), "{:?}", started.elapsed());
    assert!(wait_for(Duration::from_secs(3), || !is_alive(grandchild)));
    assert!(!bin.prints()[0].cwd.exists());
    assert!(bin.left_in_tmp().is_empty(), "left behind: {:?}", bin.left_in_tmp());
    assert_eq!(fs::read_to_string(&out).expect("file"), EXISTING);
}

#[test]
fn sigterm_to_the_cli_running_omp_removes_every_scratch_directory_and_leaves_the_login_it_linked_to_alone() {
    let w = world();
    let bin = make_bin_with(&w.repo.work, Claude::None, OmpBin::Fake);
    let pid_file = w.repo.work.path.join("omp-term.pid");
    bin.set_omp(&OmpScenario { calls: vec![Call::Hang { grandchild: Some((pid_file.clone(), false)), on_sigterm: None }], ..OmpScenario::default() });
    let out = w.target(true, "omp-sig-out");
    let running = start(&bin, &w.home(), &w.generate_args(&out, &["--force", "--cli=omp", "--model=anthropic/claude-fake-1"]));
    assert!(wait_for(Duration::from_secs(20), || read_pid(&pid_file).is_some()), "no grandchild");
    let grandchild = read_pid(&pid_file).expect("pid");
    let call = bin.omp_prints().remove(0);
    let scratch = call.cwd.parent().expect("the scratch directory").to_path_buf();
    assert!(scratch.join("agent").join("agent.db").exists(), "the link to the login is there while it runs");

    running.kill(libc::SIGTERM);
    let exit = running.wait();
    assert_eq!(exit.code, Some(2), "{}", exit.stderr);
    assert_eq!(last_json(&exit.stderr)["reason"], "cancelled");
    assert!(wait_for(Duration::from_secs(3), || !is_alive(grandchild)));
    assert!(!scratch.exists() && bin.left_in_tmp().is_empty(), "left behind: {:?}", bin.left_in_tmp());
    assert_eq!(fs::read_to_string(bin.login_dir().join("agent.db")).expect("the login"), LOGIN_SECRET, "removing the links did not touch what they pointed at");
    assert_eq!(fs::read_to_string(&out).expect("file"), EXISTING);
}

#[test]
fn exit_0_writes_the_walkthrough_one_json_result_on_stdout_and_no_api_key_in_the_child_env() {
    let w = world();
    let bin = make_bin(&w.repo.work, Claude::Fake);
    bin.set(&Scenario { calls: answers(&[&w.good]), ..Scenario::default() });
    let out = w.target(false, "ok-out");
    let exit = start(&bin, &w.home(), &w.generate_args(&out, &[])).wait();
    assert_eq!(exit.code, Some(0), "{}", exit.stderr);
    assert_eq!(
        Ran::json_lines(&exit.stdout),
        [json!({ "status": "walkthrough", "path": out.display().to_string(), "attempts": 1, "reasons": [], "cli": "claude", "model": "claude-fake-1" })]
    );
    let written: Value = serde_json::from_slice(&fs::read(&out).expect("file")).expect("json");
    assert_eq!((written["version"].as_u64(), written["kind"].as_str()), (Some(1), Some("walkthrough")));
    for record in bin.records() {
        assert!(!record.env.contains_key("ANTHROPIC_API_KEY") && !record.env.contains_key("OPENAI_API_KEY"));
    }
}

#[test]
fn exit_1_for_a_revision_that_starts_with_a_dash() {
    let w = world();
    let bin = make_bin(&w.repo.work, Claude::Fake);
    let args = vec!["generate".to_string(), format!("--repo={}", w.repo.repo.path.display()), "--ref=--upload-pack=id".to_string(), "--json".to_string()];
    let exit = start(&bin, &w.home(), &args).wait();
    assert_eq!(exit.code, Some(1));
    assert_eq!(last_json(&exit.stderr)["code"], 1);
    assert!(bin.records().is_empty());
}

#[test]
fn exit_2_with_no_cli_on_path_and_the_existing_walkthrough_intact() {
    let w = world();
    let bin = make_bin(&w.repo.work, Claude::None);
    let out = w.target(true, "none-out");
    let exit = start(&bin, &w.home(), &w.generate_args(&out, &["--force"])).wait();
    assert_eq!(exit.code, Some(2));
    assert_eq!(last_json(&exit.stderr)["reason"], "not-found");
    assert_eq!(fs::read_to_string(&out).expect("file"), EXISTING);
}

#[test]
fn exit_3_for_an_existing_walkthrough_without_force_and_the_fake_is_never_started() {
    let w = world();
    let bin = make_bin(&w.repo.work, Claude::Fake);
    bin.set(&Scenario { calls: answers(&[&w.good]), ..Scenario::default() });
    let out = w.target(true, "exists-out");
    let exit = start(&bin, &w.home(), &w.generate_args(&out, &[])).wait();
    assert_eq!(exit.code, Some(3));
    assert_eq!(last_json(&exit.stderr)["reason"], "exists");
    assert!(bin.records().is_empty());
    assert_eq!(fs::read_to_string(&out).expect("file"), EXISTING);
}

#[test]
fn help_prints_the_usage() {
    let w = world();
    let bin = make_bin(&w.repo.work, Claude::Fake);
    let exit = start(&bin, &w.home(), &["--help".to_string()]).wait();
    assert_eq!(exit.code, Some(0));
    assert!(exit.stdout.contains("rundr explain generate --repo=<path>") && exit.stdout.contains("rundr explain import <dir>"));
}
