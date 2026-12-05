//! What an agent the engine starts is told (`agent_skills`): the engine has no window and no state, so it reads `settings.json` and how this binary is called each time it starts an agent, in the
//! thread that starts it and only when no template does (`rundr_service::Programs::finish`). The window hands its own facts to `rundr_skills::launch::argv` directly. The first message is added after
//! this, in `rundr_core::launch::agent_argv`, so it stays last and the shell that stays wraps the final words.

use rundr_skills::exe;
use rundr_skills::launch::{self, Facts, Mode};

use crate::{Settings, home_dir};

/// `argv` as the engine starts it: the settings file under rundr's folder, and this binary's way to be called (read once, when the process started: a binary replaced since does not turn the note off).
pub fn engine_argv(argv: Vec<String>) -> Vec<String> {
    engine_argv_at(&home_dir().join("settings.json"), || exe::this().map(|t| t.call.clone()), argv)
}

/// `rundr skill …`: the command line of the skills crate, given rundr's own folder and the setting as `settings.json` has it now (the crate is below the settings, so it is read here).
pub fn skill_cli(args: &[String]) -> i32 {
    let home = home_dir();
    let setting = Settings::load(&home.join("settings.json")).ok().map(|s| s.agent_skills);
    rundr_skills::cli::main(args, &home, setting)
}

/// `argv` as the engine starts it, with `settings` the file it reads and `exe` how this binary is called (asked only when something is to be added). A file that cannot be read or parsed adds nothing: a
/// person's `off` must not turn into the default because of a typo.
fn engine_argv_at(settings: &std::path::Path, exe: impl FnOnce() -> Option<String>, argv: Vec<String>) -> Vec<String> {
    let Ok(settings) = Settings::load(settings) else { return argv };
    if settings.agent_skills == Mode::Off {
        return argv;
    }
    launch::argv(argv, &Facts { mode: settings.agent_skills, local: true, exe: exe().as_deref() })
}

#[cfg(test)]
mod tests;
