//! How terminals and agents are started: the person's shell, and an agent with its first
//! message in a shell that stays when the agent exits. Ported from herdr-app's `window.rs`.

/// PowerShell's single quotes, which include the curly ones.
const PS_QUOTES: [char; 5] = ['\'', '\u{2018}', '\u{2019}', '\u{201A}', '\u{201B}'];

/// `& 'prog' 'arg 1'`: a command for PowerShell's `-Command`, each word quoted.
pub fn powershell_line(cmd: &[String]) -> String {
    let quote = |w: &String| {
        let mut s = String::from("'");
        for ch in w.chars() {
            if PS_QUOTES.contains(&ch) {
                s.push(ch);
            }
            s.push(ch);
        }
        s + "'"
    };
    format!("& {}", cmd.iter().map(quote).collect::<Vec<_>>().join(" "))
}

pub fn shell() -> String {
    if cfg!(windows) {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let pwsh = std::env::split_paths(&path).any(|d| d.join("pwsh.exe").is_file());
        return if pwsh { "pwsh.exe" } else { "powershell.exe" }.into();
    }
    std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into())
}

pub fn unix_agent_argv(sh: String, cmd: Vec<String>) -> Vec<String> {
    let script = if std::path::Path::new(&sh).file_name().and_then(|s| s.to_str()) == Some("fish") {
        "command $argv[2..]; exec $argv[1] -i"
    } else {
        "\"$@\"; exec \"$0\" -i"
    };
    let mut run = vec![sh.clone(), "-ic".into(), script.into(), sh];
    run.extend(cmd);
    run
}

/// The PowerShell form of a remote agent start (`agent_argv`): the program, then a shell that stays.
pub fn powershell_argv(sh: &[String]) -> Vec<String> {
    let cmd = sh.get(4..).unwrap_or_default();
    vec!["powershell.exe".into(), "-NoLogo".into(), "-NoExit".into(), "-Command".into(), powershell_line(cmd)]
}

/// An agent with its first message, in a shell that stays when the agent exits
/// (on another machine: that machine's shell).
pub fn agent_argv(argv: Option<Vec<String>>, task: Option<&str>, on: Option<&str>) -> Option<Vec<String>> {
    let task = task.map(str::trim).filter(|t| !t.is_empty());
    argv.filter(|a| !a.is_empty()).map(|mut cmd| {
        cmd.extend(task.map(str::to_owned));
        if on.is_some() {
            let mut run = vec!["sh".into(), "-c".into(), "\"$@\"; exec \"${SHELL:-sh}\" -i".into(), "sh".into()];
            run.extend(cmd);
            return run;
        }
        let sh = shell();
        if cfg!(windows) {
            // PowerShell has no `-ic`: run it, then stay. `&` finds npm's `.cmd` shims too.
            return vec![sh, "-NoExit".into(), "-Command".into(), powershell_line(&cmd)];
        }
        unix_agent_argv(sh, cmd)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_commands_keep_arguments_out_of_shell_source() {
        let cmd = vec!["agent".to_owned(), "a 'quoted' task; $(not-a-command)\nnext line".to_owned(), "".to_owned()];
        for sh in ["/bin/bash", "/bin/zsh", "/bin/sh", "/bin/dash", "/bin/fish"] {
            let run = unix_agent_argv(sh.into(), cmd.clone());
            assert_eq!(run[0], sh);
            assert_eq!(run[1], "-ic");
            assert_eq!(run[3], sh);
            assert_eq!(run[4..], cmd);
            assert_eq!(run[2], if sh.ends_with("/fish") { "command $argv[2..]; exec $argv[1] -i" } else { "\"$@\"; exec \"$0\" -i" });
        }
    }

    #[test]
    fn an_agent_gets_its_task_appended_and_a_shell_that_stays() {
        assert_eq!(agent_argv(None, Some("x"), None), None);
        assert_eq!(agent_argv(Some(vec![]), None, None), None);
        let remote = agent_argv(Some(vec!["claude".into()]), Some("  fix it "), Some("vps")).unwrap();
        assert_eq!(remote[..4], ["sh", "-c", "\"$@\"; exec \"${SHELL:-sh}\" -i", "sh"]);
        assert_eq!(remote[4..], ["claude", "fix it"]);
    }

    #[test]
    fn powershell_lines_quote_every_word() {
        let words: Vec<String> = ["pi", "it's \u{2019}fine\u{2019}", "", "a  b"].map(String::from).to_vec();
        assert_eq!(powershell_line(&words), "& 'pi' 'it''s \u{2019}\u{2019}fine\u{2019}\u{2019}' '' 'a  b'");
    }
}
