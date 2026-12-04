//! A run of the window that measures instead of staying open: `rundr --scene NAME --measure` (what a frame costs) or `rundr --measure-startup` (how long the window takes to be there). The app builds its
//! window as usual and hands it to [`Run::attach`] and then [`Run::run`]; nothing here knows the app's state.

use crate::{frames, measure, startup};
use rune::App;

/// What the run was asked for.
pub struct Run {
    frames: Option<measure::Plan>,
    report: Option<measure::Report>,
    /// A startup run's `--measure-out` file; `None` for the other runs.
    startup: Option<std::path::PathBuf>,
}

/// `--scene NAME --print-workload` prints the script of a stress scene's workload (what `--measure` feeds it) and says it did; a name with none leaves the process.
pub fn print_workload(argv: &[String], workload: fn(&str) -> Option<measure::Workload>) -> bool {
    let Some(name) = argv.iter().position(|a| a == "--print-workload").and_then(|_| argv.iter().position(|a| a == "--scene")).and_then(|i| argv.get(i + 1)) else { return false };
    match workload(name) {
        Some(w) => {
            use std::io::Write as _;
            let _ = std::io::stdout().write_all((w.script)(w.frames).as_bytes());
        }
        None => {
            eprintln!("{name} has no workload: the stress scenes are perf-… (rundr --list-area --all)");
            std::process::exit(2);
        }
    }
    true
}

/// Reads the measuring arguments; a bad one leaves the process. `--scene NAME --measure` is rune's own headless run with a hook, so it takes rune's arguments.
pub fn plan(argv: &[String], workload: fn(&str) -> Option<measure::Workload>) -> Run {
    let frames = match measure::plan(argv, workload) {
        Some(Ok(plan)) => Some(plan),
        Some(Err(why)) => {
            eprintln!("{why}");
            std::process::exit(2);
        }
        None => None,
    };
    let startup = if startup::measuring() {
        match crate::out_file(argv) {
            Ok(out) => Some(out),
            Err(why) => {
                eprintln!("{why}");
                std::process::exit(2);
            }
        }
    } else {
        None
    };
    Run { frames, report: None, startup }
}

impl Run {
    /// What rune says of each frame: the overlay's graph (a hook that is not asked for costs a check of an option per frame; this one writes one record into a ring), then the measuring runs' own.
    pub fn attach<S: 'static>(&mut self, mut app: App<S>, argv: &[String]) -> App<S> {
        app = app.on_frame_encoded(frames::record);
        if self.startup.is_some() {
            match startup::plan(argv) {
                Ok(rune_args) => app = app.args(rune_args).on_frame_encoded(|_| startup::drawn()),
                Err(why) => {
                    eprintln!("{why}");
                    std::process::exit(2);
                }
            }
        }
        if let Some(plan) = self.frames.as_mut() {
            let (hook, filled) = plan.hook();
            app = app.args(plan.rune_args()).on_frame_encoded(hook);
            self.report = Some(filled);
        }
        app
    }

    /// Runs the window to its end and prints what was measured, if anything was.
    pub fn run<S: 'static>(self, app: App<S>) {
        if let Some(out) = &self.startup {
            let before = measure::calibrate();
            match app.try_run() {
                Ok(()) => finish(startup::print(out, before.min(measure::calibrate()), startup::saved_window())),
                Err(why) => {
                    eprintln!("{why}");
                    std::process::exit(2);
                }
            }
            return;
        }
        match self.report {
            Some(report) => match app.try_run() {
                Ok(()) => finish(report.print()),
                Err(why) => {
                    eprintln!("{why}");
                    std::process::exit(2);
                }
            },
            None => app.run(),
        }
    }
}

/// A result that could not be written leaves the process with the reason: the run produced nothing.
fn finish(written: Result<(), String>) {
    if let Err(why) = written {
        eprintln!("{why}");
        std::process::exit(2);
    }
}
