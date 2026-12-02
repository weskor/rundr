//! What to do about an agent that never reports its status: the one sentence a row and `rundr automation why` say.
//!
//! rundr learns where an agent is from the agent itself: its own `OSC 7501` report to the core ([`crate::report`]). rundr has **no installer** for that, and the one it might be mistaken for
//! is not one: `herdr integration install <agent>` writes hooks that tell the *herdr* window about an agent's session (the hook scripts it installs report over herdr's own socket, with
//! `pane.report_agent_session`, and nothing in them writes an `OSC 7501`), so it does not make a herdr-core terminal report.
//!
//! What was found, by reading the programs and not by running a model: Claude Code, Codex and omp contain the `OSC 7501` report themselves; Claude Code and omp ask the terminal first
//! (`OSC 7501 ; ?`, which herdr-core answers) and report only if it answers; omp has a setting for it, `terminal.programStatus` (Settings, Appearance, "Program Status (OSC 7501)"), on by
//! default, set with `omp config set terminal.programStatus true`. For the other agents rundr knows, nothing was found that makes them report to a herdr-core terminal.
//!
//! No I/O.

/// The one sentence for the agent whose program key (`claude`, `omp`, `opencode`) and name ("Claude Code") are given.
pub fn hint(key: &str, name: &str) -> String {
    match key {
        "omp" => "Turn on omp's own status report: run `omp config set terminal.programStatus true` (it is on by default), then start omp again.".to_owned(),
        "claude" | "codex" => format!("There is no installer in rundr for this: {name} reports its own status when its terminal answers its probe, which herdr-core's does, so update {name} and do not run it inside tmux, screen or an ssh that hides escape codes."),
        _ => format!("There is no installer in rundr for {name}, and no setting is known that makes it report its status to a herdr-core terminal."),
    }
}
