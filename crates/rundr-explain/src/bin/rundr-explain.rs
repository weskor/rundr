//! `rundr-explain`: the `rundr explain` commands as a program of their own (what `rundr explain <args>` runs
//! inside the app binary), so the process-level behaviour (exit codes, signals) can be tested without a window.

fn main() {
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    let mut io = rundr_explain::cli::Io::from_process();
    std::process::exit(rundr_explain::cli::run(&args, &mut io));
}
