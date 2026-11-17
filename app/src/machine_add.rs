//! Adding a machine, as herdr-app's `machine-add` mod does it: the hosts of `~/.ssh/config` to pick from (or type how
//! ssh reaches it), each added with one command (`hc machine add <target> --json`). When the machine needs something
//! first (herdr-core installed there, a password, a new host key) the same command runs in a terminal of the core, shown
//! over the window, where the person answers it; the machines list (polled by the core connection) sees the machine
//! once it is added. A Mac that was added gets the one note herdr gives: macOS asks on its own screen before anything
//! reads Desktop, Documents or Downloads.

use crate::git;
use crate::state::{Overlay, Rundr};
use base64::Engine;
use rundr_core::spawn;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

/// A host entry of `~/.ssh/config` people can pick: a named one, not a pattern.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Host {
    pub alias: String,
    pub aliases: Vec<String>,
    pub hostname: Option<String>,
    pub user: Option<String>,
}

impl Host {
    /// `user@hostname`, else the other names it answers to.
    pub fn sub(&self) -> String {
        let reach: Vec<&str> = [self.user.as_deref(), self.hostname.as_deref()].into_iter().flatten().collect();
        if !reach.is_empty() {
            return reach.join("@");
        }
        if self.aliases.is_empty() { String::new() } else { format!("also {}", self.aliases.join(", ")) }
    }
}

/// The named hosts of an ssh config (`Host` lines without patterns; a `Match` block names none).
pub fn parse_config(text: &str) -> Vec<Host> {
    let mut hosts: Vec<Host> = Vec::new();
    let mut open = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = match line.split_once(|c: char| c.is_whitespace() || c == '=') {
            Some((k, v)) => (k.to_ascii_lowercase(), v.trim_start_matches(|c: char| c.is_whitespace() || c == '=').trim().to_owned()),
            None => (line.to_ascii_lowercase(), String::new()),
        };
        match key.as_str() {
            "host" | "match" => {
                let names: Vec<&str> = if key == "host" { value.split_whitespace().filter(|h| !h.contains(['*', '?', '!'])).collect() } else { Vec::new() };
                open = !names.is_empty();
                if let Some((first, rest)) = names.split_first() {
                    hosts.push(Host { alias: (*first).to_owned(), aliases: rest.iter().map(|s| (*s).to_owned()).collect(), hostname: None, user: None });
                }
            }
            "hostname" if open => hosts.last_mut().unwrap().hostname = Some(value),
            "user" if open => hosts.last_mut().unwrap().user = Some(value),
            _ => {}
        }
    }
    hosts
}

/// What `hc machine add` came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Added,
    /// It needs the person: the same command is opened in a terminal.
    Terminal,
    Failed(String),
}

/// The answer from the command's exit code and what it printed (JSON on stdout, or on stderr).
pub fn classify(code: Option<i32>, stdout: &str, stderr: &str) -> Answer {
    if code == Some(0) {
        return Answer::Added;
    }
    let text = if stdout.trim().is_empty() { stderr } else { stdout };
    let error = serde_json::from_str::<Value>(text.trim()).ok().and_then(|v| v.get("error").cloned());
    let kind = error.as_ref().and_then(|e| e["kind"].as_str()).unwrap_or_default();
    let message = error.as_ref().and_then(|e| e["message"].as_str()).map(str::to_owned).unwrap_or_else(|| text.trim().to_owned());
    let lower = message.to_lowercase();
    let needs_person = ["hc_missing", "incompatible", "login_needed", "auth_failed", "host_key"].contains(&kind) || ["password", "passphrase", "host key", "permission denied", "login"].iter().any(|w| lower.contains(w));
    if needs_person {
        Answer::Terminal
    } else if message.is_empty() {
        Answer::Failed("it did not work".into())
    } else {
        Answer::Failed(message)
    }
}

/// Where one target stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Progress {
    Adding,
    /// Waiting for the person in the terminal of this address.
    Terminal(String),
    Failed(String),
}

/// A Mac that was added: its name here and where its core lives (what to give Full Disk Access).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mac {
    pub name: String,
    pub core: String,
}

#[derive(Default)]
pub struct MachineAdd {
    /// The hosts of `~/.ssh/config`, once read.
    pub hosts: Option<Vec<Host>>,
    /// What is typed in the field: how ssh reaches the machine.
    pub input: rune::TextEdit,
    pub progress: BTreeMap<String, Progress>,
    pub macs: BTreeMap<String, Mac>,
    /// Macs whose setting was opened on their screen.
    pub opened: BTreeSet<String>,
    /// Targets added, whose operating system is looked at once the machines list has them.
    checking: BTreeSet<String>,
}

/// Whether the core lists a machine reached by `target` (its target, name or host).
pub fn is_added(machines: &[Value], target: &str) -> bool {
    machines.iter().any(|m| m["target"] == target || m["name"] == target || m["host"] == target)
}

/// The terminal's name for an add: letters, digits, `-` and `_`, at most 32.
fn terminal_name(target: &str) -> String {
    let clean: String = target.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c.to_ascii_lowercase() } else { '-' }).collect();
    format!("add-{clean}").chars().take(32).collect()
}

/// How long `hc machine add` may take (the handshake, and copying hc there when it is asked to) before it is stopped.
const ADD_TIMEOUT: Duration = Duration::from_secs(90);

/// Why a typed or picked target is not handed to `hc`: empty, starting with `-` (it would be read as an option), or
/// with a space or control character in it (a target is one word of how ssh reaches a machine).
pub fn check_target(target: &str) -> Result<(), &'static str> {
    if target.is_empty() {
        Err("Type how ssh reaches the machine.")
    } else if target.starts_with('-') {
        Err("A target can\u{2019}t start with \u{2018}-\u{2019}.")
    } else if target.chars().any(|c| c.is_whitespace() || c.is_control()) {
        Err("A target is one word, with no spaces: user@host, host:port or a name from the ssh config.")
    } else {
        Ok(())
    }
}

/// `hc machine add` for `target` (already checked), stopped at `ADD_TIMEOUT`.
fn run_add(target: &str) -> Answer {
    let mut cmd = spawn::command(rundr_core::core_bin::path());
    // `--` ends the options: whatever the target is, it is the target.
    cmd.args(["machine", "add", "--json", "--", target]);
    match git::capture(cmd, ADD_TIMEOUT) {
        Ok((code, out, err)) => classify(code, &out, &err),
        Err(git::Stopped::NotRun) => Answer::Failed("hc did not run".into()),
        Err(git::Stopped::TimedOut) => Answer::Failed(format!("No answer in {} seconds. Check that the machine is reachable, then try again.", ADD_TIMEOUT.as_secs())),
    }
}

impl Rundr {
    /// Opens the dialog; the ssh config is read once, off the UI thread.
    pub fn open_machine_add(&mut self) {
        self.machine_add.input = rune::TextEdit::new("");
        self.machine_add.input.focused = true;
        self.open_overlay(Overlay::AddMachine);
        if self.machine_add.hosts.is_none() {
            self.host.spawn("rundr-ssh-config", |host| {
                let text = std::fs::read_to_string(rundr_core::core_bin::home().join(".ssh").join("config")).unwrap_or_default();
                host.post(move |s, _| s.machine_add.hosts = Some(parse_config(&text)));
            });
        }
    }

    /// Adds `target`: the command runs off the UI thread; what needs the person opens in a terminal over the window.
    pub fn add_machine(&mut self, target: &str) {
        let target = target.trim().to_owned();
        if target.is_empty() || matches!(self.machine_add.progress.get(&target), Some(Progress::Adding)) {
            return;
        }
        if let Err(why) = check_target(&target) {
            self.machine_add.progress.insert(target, Progress::Failed(why.into()));
            return;
        }
        self.machine_add.progress.insert(target.clone(), Progress::Adding);
        let core = self.core.clone();
        self.host.spawn("rundr-machine-add", move |host| {
            let answer = run_add(&target);
            let terminal = match (&answer, &core) {
                (Answer::Terminal, Some(core)) => {
                    let bin = rundr_core::core_bin::path().to_string_lossy().into_owned();
                    let argv = ["machine", "add", "--", &target].map(str::to_owned);
                    let argv = std::iter::once(bin).chain(argv).collect::<Vec<_>>();
                    core.run(argv, None, json!({ "rundr.name": terminal_name(&target) }), None).ok()
                }
                _ => None,
            };
            host.post(move |s, _| s.machine_add_answered(target, answer, terminal));
        });
    }

    fn machine_add_answered(&mut self, target: String, answer: Answer, terminal: Option<String>) {
        match answer {
            Answer::Added => {
                self.machine_add.progress.remove(&target);
                self.machine_add.input = rune::TextEdit::new("");
                self.machine_add.checking.insert(target);
                self.machine_add_seen();
            }
            Answer::Terminal => match terminal {
                Some(address) => {
                    self.machine_add.progress.insert(target, Progress::Terminal(address.clone()));
                    self.open_overlay(Overlay::Peek { address });
                }
                None => {
                    let hc = rundr_core::core_bin::path().to_string_lossy().into_owned();
                    self.machine_add.progress.insert(target.clone(), Progress::Failed(format!("Couldn\u{2019}t open a terminal for it. Run `{hc} machine add {target}` in one.")));
                }
            },
            Answer::Failed(why) => {
                self.machine_add.progress.insert(target, Progress::Failed(why));
            }
        }
    }

    /// The machines list changed: a target that waited in a terminal and is listed now is added.
    pub fn machine_add_seen(&mut self) {
        let waiting: Vec<String> = self.machine_add.progress.iter().filter(|(t, p)| matches!(p, Progress::Terminal(_)) && is_added(&self.machines, t)).map(|(t, _)| t.clone()).collect();
        for target in waiting {
            self.machine_add.progress.remove(&target);
            self.machine_add.checking.insert(target);
        }
        let listed: Vec<String> = self.machine_add.checking.iter().filter(|t| is_added(&self.machines, t)).cloned().collect();
        for target in listed {
            self.machine_add.checking.remove(&target);
            self.check_mac(&target);
        }
    }

    /// macOS asks on its own screen before anything reads Desktop, Documents or Downloads, and the asking program waits:
    /// a Mac that was added says so once, with where to allow it for good.
    fn check_mac(&mut self, target: &str) {
        let Some(core) = self.core.clone() else {
            return;
        };
        let Some(name) = self.machines.iter().find(|m| m["target"] == target || m["name"] == target || m["host"] == target).and_then(|m| m["name"].as_str()).map(str::to_owned) else {
            return;
        };
        let target = target.to_owned();
        self.host.spawn("rundr-machine-os", move |host| {
            let line = r#"uname; command -v herdr-core || echo "$HOME/.local/bin/herdr-core""#;
            let reply = core.call_timeout("machine.exec", json!({ "argv": ["sh", "-c", line], "on": name, "timeout": 20 }), Duration::from_secs(30)).ok();
            let stdout = reply.as_ref().and_then(|r| r["stdout"].as_str()).and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok()).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
            let mut lines = stdout.trim().lines();
            if lines.next() == Some("Darwin") {
                let core = lines.next().unwrap_or("~/.local/bin/herdr-core").to_owned();
                host.post(move |s, _| {
                    s.machine_add.macs.insert(target, Mac { name, core });
                });
            }
        });
    }

    /// Opens the Full Disk Access setting on the Mac's own screen.
    pub fn open_mac_setting(&mut self, target: &str) {
        let (Some(core), Some(mac)) = (self.core.clone(), self.machine_add.macs.get(target).cloned()) else {
            return;
        };
        self.machine_add.opened.insert(target.to_owned());
        self.host.spawn("rundr-machine-setting", move |_| {
            let _ = core.call_timeout("machine.exec", json!({ "argv": ["open", "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles"], "on": mac.name, "timeout": 20 }), Duration::from_secs(30));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_config_lists_named_hosts_without_patterns() {
        let config = "# mine\nHost vps\n  HostName 10.0.0.7\n  User can\n\nHost nas files\n  Hostname nas.local\n\nHost *\n  ServerAliveInterval 30\n\nHost *.corp !bad\n  User x\n\nMatch host foo\n  User nobody\n\nHost = lone\n  User=al\n";
        let hosts = parse_config(config);
        let names: Vec<&str> = hosts.iter().map(|h| h.alias.as_str()).collect();
        assert_eq!(names, ["vps", "nas", "lone"]);
        assert_eq!(hosts[0].sub(), "can@10.0.0.7");
        assert_eq!(hosts[1].sub(), "nas.local");
        assert_eq!(hosts[1].aliases, ["files"]);
        // A pattern or a Match block's settings belong to no host listed.
        assert_eq!(hosts[1].user, None);
        assert_eq!(hosts[2].user.as_deref(), Some("al"));
        assert_eq!(Host { alias: "a".into(), aliases: vec!["b".into(), "c".into()], hostname: None, user: None }.sub(), "also b, c");
    }

    #[test]
    fn what_needs_the_person_goes_to_a_terminal_and_anything_else_says_why() {
        assert_eq!(classify(Some(0), "{}", ""), Answer::Added);
        let json = |kind: &str, message: &str| format!(r#"{{"error":{{"kind":"{kind}","message":"{message}"}}}}"#);
        assert_eq!(classify(Some(1), &json("host_key", "unknown host key"), ""), Answer::Terminal);
        assert_eq!(classify(Some(1), "", &json("hc_missing", "no hc there")), Answer::Terminal);
        assert_eq!(classify(Some(1), &json("unreachable", "Permission denied (publickey)"), ""), Answer::Terminal, "the words count too");
        assert_eq!(classify(Some(1), &json("unreachable", "cannot reach nosuchhost"), ""), Answer::Failed("cannot reach nosuchhost".into()));
        assert_eq!(classify(Some(2), "", "boom"), Answer::Failed("boom".into()));
        assert_eq!(classify(None, "", ""), Answer::Failed("it did not work".into()));
    }

    #[test]
    fn a_machine_is_added_when_the_core_lists_its_target_name_or_host() {
        let machines = vec![serde_json::json!({ "name": "box", "target": "can@10.0.0.7", "host": "10.0.0.7" })];
        assert!(is_added(&machines, "box") && is_added(&machines, "can@10.0.0.7") && is_added(&machines, "10.0.0.7"));
        assert!(!is_added(&machines, "other"));
    }

    #[test]
    fn only_one_word_that_is_no_option_is_handed_to_hc() {
        for ok in ["vps", "can@10.0.0.7:2222", "my-host.example.com", "[::1]"] {
            assert_eq!(check_target(ok), Ok(()), "{ok}");
        }
        for bad in ["", "-oProxyCommand=sh", "--help", "a b", "host\tname", "host\nname", "host\u{7}"] {
            assert!(check_target(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_terminal_is_named_after_the_target_in_32_characters() {
        assert_eq!(terminal_name("Can@10.0.0.7:2222"), "add-can-10-0-0-7-2222");
        assert_eq!(terminal_name(&"x".repeat(60)).len(), 32);
    }
}
