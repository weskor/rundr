//! The words an agent runs in a rundr terminal: `rundr board …` and `rundr show …`. One door for the app's `main`, so that a new word does not cost it a line.

use rundr_automations::cli::Io;

/// `rundr <word> <args>`: the word's command, its output on `io`, its exit code. `word` is `board` or `show`.
pub fn run(word: &str, args: &[String], io: &mut Io) -> i32 {
    match word {
        "show" => crate::show_cli::run(args, io),
        _ => crate::board_cli::run(args, io),
    }
}
