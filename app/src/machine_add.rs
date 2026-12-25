//! Adding a machine, as herdr-app's `machine-add` mod does it: the hosts of `~/.ssh/config` to pick from (or type how
//! ssh reaches it), each added with one command (`hc machine add <target> --json`). When the machine needs something
//! first (herdr-core installed there, a password, a new host key) the same command runs in a terminal of the core, shown
//! over the window, where the person answers it; the machines list (polled by the core connection) sees the machine
//! once it is added. A Mac that was added gets the one note herdr gives: macOS asks on its own screen before anything
//! reads Desktop, Documents or Downloads.

pub use rundr_shell::machine_add::{Answer, Host, Mac, check_target, is_added, parse_config, target};

use crate::state::{Overlay, Rundr};
use base64::Engine;
use rundr_shell::machine_add::{EXEC_TIMEOUT, run_add, terminal_name};
use serde_json::json;
use std::collections::BTreeMap;

#[derive(Default)]
pub struct MachineAdd {
    /// The hosts of `~/.ssh/config`, once read.
    pub hosts: Option<Vec<Host>>,
    /// What is typed in the field: how ssh reaches the machine.
    pub input: rune::TextEdit,
    /// Where each target stands (`target`); one with nothing going on has no entry.
    pub targets: BTreeMap<String, target::State>,
}

impl MachineAdd {
    /// The Mac a target turned out to be, once the machines list showed it.
    pub fn mac(&self, target: &str) -> Option<Mac<'_>> {
        match self.targets.get(target)? {
            target::State::Mac { name, core } => Some(Mac { name, core, setting_open: false }),
            target::State::MacOpened { name, core } => Some(Mac { name, core, setting_open: true }),
            _ => None,
        }
    }

    /// The targets that are Macs, in order.
    pub fn macs(&self) -> impl Iterator<Item = &str> {
        self.targets.keys().map(String::as_str).filter(|t| self.mac(t).is_some())
    }
}

impl Rundr {
    /// Opens the dialog; the ssh config is read once, off the UI thread.
    pub fn open_machine_add(&mut self) {
        self.over.machine_add.input = rune::TextEdit::new("");
        self.over.machine_add.input.focused = true;
        self.open_overlay(Overlay::AddMachine);
        if self.over.machine_add.hosts.is_none() {
            self.host.spawn("rundr-ssh-config", |host| {
                let text = std::fs::read_to_string(rundr_core::core_bin::home().join(".ssh").join("config")).unwrap_or_default();
                host.post(move |s, _| s.over.machine_add.hosts = Some(parse_config(&text)));
            });
        }
    }

    /// Adds `target`: the command runs off the UI thread; what needs the person opens in a terminal over the window.
    pub fn add_machine(&mut self, target: &str) {
        let target = target.trim().to_owned();
        if target.is_empty() {
            return;
        }
        let valid = check_target(&target).map_err(str::to_owned);
        self.machine_add_event(&target, target::Event::Add { valid });
    }

    /// Takes `event` into the machine of `target` and does what it asks for; a target with nothing going on is forgotten.
    fn machine_add_event(&mut self, target: &str, event: target::Event) {
        let state = self.over.machine_add.targets.entry(target.to_owned()).or_default();
        let effects = target::step(state, event);
        if *state == target::State::Idle {
            self.over.machine_add.targets.remove(target);
        }
        for effect in effects {
            match effect {
                target::Effect::Run => self.machine_add_run(target),
                target::Effect::Peek(address) => self.open_overlay(Overlay::Peek { address }),
                // The answer came some time after the press: the field is cleared only where it still holds what was added, not what was typed since.
                target::Effect::ClearInput => {
                    if self.over.machine_add.input.text.trim() == target {
                        self.over.machine_add.input = rune::TextEdit::new("");
                    }
                }
                target::Effect::Ask => self.check_mac(target),
                target::Effect::OpenSetting { name } => self.machine_open_setting(&name),
            }
        }
    }

    /// Starts `hc machine add` off the UI thread; what it came to is an event of the target's machine.
    fn machine_add_run(&mut self, target: &str) {
        let target = target.to_owned();
        let core = self.link.core.clone();
        self.host.spawn("rundr-machine-add", move |host| {
            let answer = run_add(&target);
            let bin = rundr_core::core_bin::path().to_string_lossy().into_owned();
            let terminal = match (&answer, &core) {
                (Answer::Terminal, Some(core)) => {
                    let argv = ["machine", "add", "--", &target].map(str::to_owned);
                    let argv = std::iter::once(bin.clone()).chain(argv).collect::<Vec<_>>();
                    core.run(argv, None, json!({ "rundr.name": terminal_name(&target) }), None).ok()
                }
                _ => None,
            };
            let command = format!("{bin} machine add {target}");
            host.post(move |s, _| {
                s.machine_add_event(&target, target::Event::Answered { answer, terminal, command });
                // An added machine the core already lists is looked at now, not at the next change of its list.
                s.machine_add_seen();
            });
        });
    }

    /// The machines list changed: a target that was added, or waited in a terminal, and is listed now is looked at.
    pub fn machine_add_seen(&mut self) {
        let waiting: Vec<String> = self.over.machine_add.targets.iter().filter(|(_, s)| matches!(s, target::State::Listing | target::State::Terminal { .. })).map(|(t, _)| t.clone()).collect();
        for target in waiting {
            let listed = is_added(&self.link.machines, &target);
            self.machine_add_event(&target, target::Event::Listed(listed));
        }
    }

    /// macOS asks on its own screen before anything reads Desktop, Documents or Downloads, and the asking program waits:
    /// a Mac that was added says so once, with where to allow it for good.
    fn check_mac(&mut self, target: &str) {
        let name = self.link.machines.iter().find(|m| m["target"] == target || m["name"] == target || m["host"] == target).and_then(|m| m["name"].as_str()).map(str::to_owned);
        let (Some(core), Some(name)) = (self.link.core.clone(), name) else {
            // Nothing can be asked: the target is as it was before the question.
            self.machine_add_event(target, target::Event::Asked(None));
            return;
        };
        let target = target.to_owned();
        self.host.spawn("rundr-machine-os", move |host| {
            let line = r#"uname; command -v herdr-core || echo "$HOME/.local/bin/herdr-core""#;
            let reply = core.call_timeout("machine.exec", json!({ "argv": ["sh", "-c", line], "on": name, "timeout": 20 }), EXEC_TIMEOUT).ok();
            let stdout = reply.as_ref().and_then(|r| r["stdout"].as_str()).and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok()).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
            let mut lines = stdout.trim().lines();
            let mac = (lines.next() == Some("Darwin")).then(|| (name, lines.next().unwrap_or("~/.local/bin/herdr-core").to_owned()));
            host.post(move |s, _| s.machine_add_event(&target, target::Event::Asked(mac)));
        });
    }

    /// "Open the setting on <Mac>": Full Disk Access on the Mac's own screen.
    pub fn open_mac_setting(&mut self, target: &str) {
        if self.link.core.is_some() {
            self.machine_add_event(target, target::Event::OpenSetting);
        }
    }

    fn machine_open_setting(&mut self, name: &str) {
        let Some(core) = self.link.core.clone() else { return };
        let name = name.to_owned();
        self.host.spawn("rundr-machine-setting", move |_| {
            let _ = core.call_timeout("machine.exec", json!({ "argv": ["open", "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles"], "on": name, "timeout": 20 }), EXEC_TIMEOUT);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window() -> (Rundr, rundr_testkit::tmp::Tmp) {
        let home = rundr_testkit::tmp::Tmp::new("machine-add");
        rundr_settings::set_test_home(home.to_path_buf());
        let app = rune::App::new(rune::AppSpec::new("test", (1.0, 1.0), || unreachable!("the window under test is given its state"), crate::views::view));
        (Rundr::new(crate::state::Host { handle: app.handle() }), home)
    }

    fn added() -> target::Event {
        target::Event::Answered { answer: Answer::Added, terminal: None, command: String::new() }
    }

    #[test]
    fn an_answer_that_comes_late_clears_the_field_only_where_it_still_holds_the_target() {
        // The old answer cleared the field whatever it held: a second machine typed while the first was connecting was lost.
        let (mut s, _home) = window();
        s.over.machine_add.input = rune::TextEdit::new("second@host");
        s.over.machine_add.targets.insert("first@host".into(), target::State::Adding);
        s.machine_add_event("first@host", added());
        assert_eq!(s.over.machine_add.input.text, "second@host", "what is typed now is not what was added");
        assert_eq!(s.over.machine_add.targets.get("first@host"), Some(&target::State::Listing));
        s.over.machine_add.targets.insert("second@host".into(), target::State::Adding);
        s.machine_add_event("second@host", added());
        assert_eq!(s.over.machine_add.input.text, "", "the field that still holds the target is cleared");
    }

    #[test]
    fn a_target_that_nothing_asks_about_is_not_left_asking() {
        // The OS question needs a core and a listed machine; without them the target goes back to nothing, not to a state that waits for an answer that is never sent.
        let (mut s, _home) = window();
        s.over.machine_add.targets.insert("box".into(), target::State::Listing);
        s.link.machines = vec![json!({ "name": "box", "target": "box" })];
        s.machine_add_seen();
        assert!(!s.over.machine_add.targets.contains_key("box"), "{:?}", s.over.machine_add.targets);
    }

}
