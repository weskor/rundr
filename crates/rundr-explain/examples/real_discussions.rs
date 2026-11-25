//! The review threads of a real pull request, read-only: `cargo run -p rundr-explain --example real_discussions -- <checkout> <number> <base> <head>`.
//! The checkout's `origin` is the repository (found by `forge`), `<base>` and `<head>` are full commit ids of the range the threads are placed
//! against (the pull request's head, fetched with `git fetch origin pull/<number>/head`, and its merge base). Prints how many threads there are,
//! how many have a position, where each was placed and how many are unresolved; logins are reduced to their first letter.

use std::path::PathBuf;
use std::process::ExitCode;

use rundr_explain::diff;
use rundr_explain::discussion::{Placement, place_in_repo};
use rundr_explain::forge::{Resolution, discussions};

fn initial(login: &str) -> String {
    login.chars().next().map_or(String::new(), |c| format!("{c}\u{2026}"))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [checkout, number, base, head] = args.as_slice() else {
        eprintln!("usage: real_discussions <checkout> <number> <base sha> <head sha>");
        return ExitCode::from(2);
    };
    let (root, Ok(number)) = (PathBuf::from(checkout), number.parse::<u64>()) else {
        eprintln!("the number is not a number");
        return ExitCode::from(2);
    };
    let found = match discussions(&root, number) {
        Ok(found) => found,
        Err(error) => {
            eprintln!("discussions: {error}");
            return ExitCode::FAILURE;
        }
    };
    let index = match diff::load(&root, base, head) {
        Ok((_, index)) => index,
        Err(error) => {
            eprintln!("diff: {}", error.message);
            return ExitCode::FAILURE;
        }
    };
    let placed = place_in_repo(&root, &found.threads, &index);

    println!("#{number} on {:?}: {} threads{}", found.forge, found.threads.len(), if found.truncated { " (more than were read)" } else { "" });
    println!("range {}..{}: {} files", &base[..7], &head[..7], index.files.len());
    let count = |f: &dyn Fn(&Placement) -> bool| placed.iter().filter(|p| f(p)).count();
    println!("with a position: {}", found.threads.iter().filter(|t| t.position.is_some()).count());
    println!("placed on a row: {}", count(&|p| matches!(p, Placement::Inline(_))));
    println!("on a file:       {}", count(&|p| matches!(p, Placement::File(_))));
    println!("general:         {}", count(&|p| matches!(p, Placement::General)));
    println!("outdated:        {}", count(&|p| matches!(p, Placement::Outdated(_))));
    println!("unresolved:      {}", found.unresolved());
    for (thread, placement) in found.threads.iter().zip(&placed) {
        let at = thread.position.as_ref().map_or(String::from("-"), |p| {
            let line = p.line.map_or(String::from("-"), |l| l.to_string());
            let start = p.start.map_or(String::new(), |s| format!("(from {s})"));
            format!("{}:{line}{start}@{}", p.path, p.head_sha.as_deref().map_or("-", |s| &s[..s.len().min(7)]))
        });
        let who: Vec<String> = thread.notes.iter().map(|n| initial(&n.author)).collect();
        let resolution = match thread.resolution {
            Resolution::Resolved => "resolved",
            Resolution::Unresolved => "unresolved",
            Resolution::NotResolvable => "not resolvable",
        };
        println!("  {resolution:10} {at}  {placement:?}  {}", who.join(" "));
    }
    ExitCode::SUCCESS
}
