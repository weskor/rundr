//! Where the added lines of a range came from, read-only: `cargo run -p rundr-explain --example origins -- <repo> <range>`, for
//! example `-- . 2d55c71^..60fc345`. Lists the commits of the range, blames every added line of its countable files and prints how
//! many lines each commit owns, then the lines from before the range and the lines blame could not place. The three add up to the
//! range diff's added lines of countable files; the last line is `OK` when they do.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::ExitCode;

use rundr_explain::blame::origin_table;
use rundr_explain::change::resolve;
use rundr_explain::commits::list;
use rundr_explain::coverage::is_countable;
use rundr_explain::diff;
use rundr_explain::model::{ChangeSpec, Marker, Target};

fn short(sha: &str) -> &str {
    &sha[..sha.len().min(7)]
}

fn run(repo: PathBuf, range: String) -> Result<bool, String> {
    let spec = ChangeSpec { repo: repo.clone(), title: None, description: None, target: Target::Range(range.clone()) };
    let change = resolve(&spec).map_err(|e| e.to_string())?;
    let root = PathBuf::from(&change.repo_root);
    let (_, index) = diff::load(&root, &change.base, &change.head).map_err(|e| e.to_string())?;
    let commits = list(&root, &change.base, &change.head).map_err(|e| e.to_string())?;

    println!("range {range}: {}..{}", short(&change.base), short(&change.head));
    println!("{} commits in the range, {} listed (newest first):", change.commits.len(), commits.len());
    for c in &commits {
        println!("  {} {}{}  +{} -{}", short(&c.sha), if c.merge { "(merge) " } else { "" }, c.subject, c.additions, c.deletions);
    }

    let counts = origin_table(&root, &index).counts(&index);
    println!("added lines owned, per commit:");
    let subjects: BTreeMap<&str, &str> = change.commits.iter().map(|c| (c.sha.as_str(), c.subject.as_str())).collect();
    for c in &commits {
        println!("  {} {:>6}  {}", short(&c.sha), counts.by_commit.get(&c.sha).copied().unwrap_or(0), c.subject);
    }
    for (sha, owned) in counts.by_commit.iter().filter(|(sha, _)| !commits.iter().any(|c| &c.sha == *sha)) {
        println!("  {} {:>6}  {} (not in the list)", short(sha), owned, subjects.get(sha.as_str()).copied().unwrap_or("?"));
    }
    println!("boundary (before the range): {}", counts.boundary);
    println!("unmapped (no blame data):    {}", counts.unmapped);
    let sum = counts.by_commit.values().sum::<u32>() + counts.boundary + counts.unmapped;
    println!("sum: {sum}");
    let added = index
        .files
        .iter()
        .filter(|f| is_countable(f))
        .flat_map(|f| &f.hunks)
        .flat_map(|h| &h.lines)
        .filter(|l| l.marker == Marker::Add)
        .count();
    println!("added lines of countable files in the range diff: {added}");
    Ok(sum as usize == added)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [repo, range] = args.as_slice() else {
        eprintln!("usage: origins <repo> <range>   for example: origins . 2d55c71^..60fc345");
        return ExitCode::from(2);
    };
    match run(PathBuf::from(repo), range.clone()) {
        Ok(true) => {
            println!("OK");
            ExitCode::SUCCESS
        }
        Ok(false) => {
            println!("MISMATCH");
            ExitCode::FAILURE
        }
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}
