//! A stand-in for `hc` that serves the fake core of the tests (`rundr_core::fake`): put it on its own folder in `HERDR_CORE_DIRS` as `hc`, and a rundr in a sandbox opens a window with no core of anyone's
//! (docs/development.md, "Trying an update"). It answers `--version` and `connect`, and nothing else.

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("--version") => println!("hc 0.1.22"),
        Some("connect") => rundr_core::fake::serve_stdio(Default::default()),
        _ => std::process::exit(2),
    }
}
