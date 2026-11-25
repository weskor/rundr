//! The kind classifier over a real range, read-only: `cargo run -p rundr-explain --example classify_range -- <repo> <base> <head>`.
//! Reads the diff of `base..head` from the object database (`git diff`, between two commits, so no index is involved) and `git check-attr` for the
//! `linguist-generated` attribute, classifies every changed file with the built-in rules, and prints each file with its kind and lines, then the files
//! and lines per kind. Nothing is created or changed in the repository.

use rundr_explain::git::{RunOptions, run_git};
use rundr_explain::kinds::{self, Kind};
use std::path::Path;

fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(repo), Some(base), Some(head)) = (args.next(), args.next(), args.next()) else {
        eprintln!("usage: classify_range <repo> <base> <head>");
        std::process::exit(2);
    };
    let repo = Path::new(&repo);
    let full = |rev: &str| -> String {
        let out = run_git(&["rev-parse", "--verify", &format!("{rev}^{{commit}}")], RunOptions::new(repo)).unwrap_or_else(|e| {
            eprintln!("{rev}: {}", e.message);
            std::process::exit(1);
        });
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    };
    let (base, head) = (full(&base), full(&head));
    let (_, index) = rundr_explain::diff::load(repo, &base, &head).unwrap_or_else(|e| {
        eprintln!("diff: {}", e.message);
        std::process::exit(1);
    });
    let paths: Vec<&str> = index.files.iter().map(|f| f.path.as_str()).collect();
    let generated = kinds::generated_by_attrs(repo, &paths);
    let kind_of = kinds::kinds_of(&index, &[], &generated);
    println!("range {}..{} ({} files)\n", &base[..12], &head[..12], index.files.len());
    for kind in Kind::ALL {
        println!("{}:", kind.word());
        for (file, _) in index.files.iter().zip(&kind_of).filter(|(_, k)| **k == kind) {
            println!("  +{:<5} -{:<5} {}", file.additions, file.deletions, file.path);
        }
    }
    println!("\n{:<10} {:>6} {:>8} {:>8}", "kind", "files", "added", "removed");
    let (mut files, mut adds, mut dels) = (0, 0, 0);
    for kind in Kind::ALL {
        let of: Vec<_> = index.files.iter().zip(&kind_of).filter(|(_, k)| **k == kind).map(|(f, _)| f).collect();
        let (a, d) = of.iter().fold((0, 0), |(a, d), f| (a + f.additions, d + f.deletions));
        println!("{:<10} {:>6} {:>8} {:>8}", kind.word(), of.len(), a, d);
        files += of.len();
        adds += a;
        dels += d;
    }
    println!("{:<10} {:>6} {:>8} {:>8}", "total", files, adds, dels);
}
