//! Adding a machine: what `hc machine add` came to ([`Answer`]) and where one machine being added stands ([`target`], an explicit state machine).

pub mod target;

use rundr_core::{git, spawn};
use serde_json::Value;
use std::time::Duration;

/// What `hc machine add` came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Added,
    /// It needs the person: the same command is opened in a terminal.
    Terminal,
    Failed(String),
}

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

/// A Mac that was added: its name here and where its core lives (what to give Full Disk Access), and what its setting is (read off the machine's state, not kept apart from it).
pub struct Mac<'a> {
    pub name: &'a str,
    pub core: &'a str,
    pub setting_open: bool,
}

/// Whether the core lists a machine reached by `target` (its target, name or host).
pub fn is_added(machines: &[Value], target: &str) -> bool {
    machines.iter().any(|m| m["target"] == target || m["name"] == target || m["host"] == target)
}

/// The terminal's name for an add: letters, digits, `-` and `_`, at most 32.
pub fn terminal_name(target: &str) -> String {
    let clean: String = target.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c.to_ascii_lowercase() } else { '-' }).collect();
    format!("add-{clean}").chars().take(32).collect()
}

/// How long `hc machine add` may take (the handshake, and copying hc there when it is asked to) before it is stopped.
const ADD_TIMEOUT: Duration = Duration::from_secs(90);
/// How long one `machine.exec` the core runs on a machine for the add flow may take.
pub const EXEC_TIMEOUT: Duration = Duration::from_secs(30);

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
pub fn run_add(target: &str) -> Answer {
    let mut cmd = spawn::command(rundr_core::core_bin::path());
    // `--` ends the options: whatever the target is, it is the target.
    cmd.args(["machine", "add", "--json", "--", target]);
    match git::capture(cmd, ADD_TIMEOUT) {
        Ok((code, out, err)) => classify(code, &out, &err),
        Err(git::Stopped::NotRun) => Answer::Failed("hc did not run".into()),
        Err(git::Stopped::TimedOut) => Answer::Failed(format!("No answer in {} seconds. Check that the machine is reachable, then try again.", ADD_TIMEOUT.as_secs())),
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
}
