use super::*;
use rundr_core::launch::unix_agent_argv;
use rundr_skills::agents::launch_text;

fn words(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| (*s).to_owned()).collect()
}

/// The final command line of `claude` in each of the three settings, as rundr starts it from a shell that stays; and on another machine.
#[test]
fn the_final_command_line_of_claude_in_each_setting() {
    let text = launch_text("rundr");
    let sh = |cmd: Vec<String>| unix_agent_argv("/bin/zsh".into(), cmd)[4..].to_vec();
    let with_message = |mut cmd: Vec<String>| {
        cmd.push("fix the build".into());
        cmd
    };
    let as_asked = |mode, local| with_message(launch::argv(words(&["claude"]), &Facts { mode, local, exe: Some("rundr") }));
    assert_eq!(sh(as_asked(Mode::Off, true)), ["claude", "fix the build"]);
    let told = ["claude", "--append-system-prompt", text.as_str(), "fix the build"];
    assert_eq!(sh(as_asked(Mode::Started, true)), told);
    assert_eq!(sh(as_asked(Mode::Installed, true)), told, "installed tells at launch exactly as started does");
    // On another machine the argv is left as asked and the remote shell wrapper is the one core starts.
    let remote = rundr_core::launch::agent_argv(Some(launch::argv(words(&["claude"]), &Facts { mode: Mode::Started, local: false, exe: Some("rundr") })), Some("fix the build"), Some("vps")).unwrap();
    assert_eq!(remote, ["sh", "-c", "\"$@\"; exec \"${SHELL:-sh}\" -i", "sh", "claude", "fix the build"]);
}

/// The engine's `settings.json` that cannot be read or parsed adds nothing (a typo, a value from a newer rundr, a file that is not a file); one that says `off` adds nothing; no file is the default.
#[test]
fn the_engine_adds_nothing_when_settings_cannot_be_read() {
    let dir = rundr_testkit::tmp::Tmp::new("teach-engine");
    let asked = words(&["claude"]);
    let told = |file: &str| {
        let _ = std::fs::remove_dir_all(dir.join("settings.json"));
        let _ = std::fs::remove_file(dir.join("settings.json"));
        match file {
            "" => {}
            "<a folder>" => std::fs::create_dir(dir.join("settings.json")).unwrap(),
            text => std::fs::write(dir.join("settings.json"), text).unwrap(),
        }
        engine_argv_at(&dir.join("settings.json"), || Some("rundr".to_owned()), asked.clone())
    };
    assert_eq!(told(r#"{"agent_skills": "off", "font_size": "typo"#), asked, "a typo anywhere");
    assert_eq!(told(r#"{"agent_skills": "always"}"#), asked, "a value from a newer rundr");
    assert_eq!(told("<a folder>"), asked, "a file that cannot be read");
    assert_eq!(told(r#"{"agent_skills": "off"}"#), asked);
    assert_eq!(told(r#"{"agent_skills": "started"}"#).len(), 3);
    assert_eq!(told("").len(), 3, "no file at all is the default");
}

/// The setting reads and writes as its words, is on `started` when the file says nothing, and a wrong word is refused (the file is kept, with the reason).
#[test]
fn agent_skills_default_to_started_and_round_trip() {
    assert_eq!(Settings::default().agent_skills, Mode::Started);
    assert_eq!(Settings::parse(r#"{"font_size": 15}"#).unwrap().agent_skills, Mode::Started, "a file from before the setting existed");
    for (word, mode) in [("off", Mode::Off), ("started", Mode::Started), ("installed", Mode::Installed)] {
        let s = Settings::parse(&format!(r#"{{"agent_skills": "{word}"}}"#)).unwrap();
        assert_eq!(s.agent_skills, mode);
        assert!(s.text().contains(&format!(r#""agent_skills": "{word}""#)), "written where a person looks for it");
        assert_eq!(Settings::parse(&s.text()).unwrap(), s);
    }
    assert!(Settings::parse(r#"{"agent_skills": "always"}"#).is_err());
}
