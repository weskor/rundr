//! The one parser for the flags that name a change (`--repo --ref --pr --title --description`, or `--change`).
//! Port of `tools/explain-mr/src/core/args.ts`.

use std::path::{Path, PathBuf};

use crate::change::{validate_pr, validate_rev};
use crate::model::{ChangeSpec, Target};
use crate::paths::resolve_path;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParsedArgs {
    Spec(ChangeSpec),
    /// The path of a `session.json` holding a serialised `ResolvedChange`.
    ChangeFile(PathBuf),
}

const FLAGS: [&str; 6] = ["repo", "ref", "pr", "title", "description", "change"];
/// Flags that may also be written as `--flag value`, when the value does not start with `-`.
const SPACE_FORM: [&str; 3] = ["repo", "ref", "pr"];

/// `(flag, Some(value))` for `--flag=value`, `(flag, None)` for `--flag`; `None` when it is not a change flag.
fn flag_of(arg: &str) -> Option<(&str, Option<&str>)> {
    let rest = arg.strip_prefix("--")?;
    let (name, value) = match rest.split_once('=') {
        Some((name, value)) => (name, Some(value)),
        None => (rest, None),
    };
    FLAGS.contains(&name).then_some((name, value))
}

/// Everything after the first bare `--` (a launcher started as `app -- --repo=…`), or all of it.
fn own_args(argv: &[String]) -> &[String] {
    match argv.iter().position(|a| a == "--") {
        Some(at) => &argv[at + 1..],
        None => argv,
    }
}

fn quoted(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| format!("\"{text}\""))
}

/// Reads `--repo= --ref= --pr= --title= --description=` or `--change=` out of `argv`. Strict: any other argument is
/// an error, so the caller removes its own flags first. The checks here need no process: revision text and PR digits
/// are refused before git is involved.
pub fn parse_change_args(argv: &[String], cwd: &Path) -> Result<ParsedArgs, String> {
    let args = own_args(argv);
    let mut seen: Vec<(&str, String)> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let Some((flag, inline)) = flag_of(&args[i]) else {
            return Err(format!("Unknown argument {}.", quoted(&args[i])));
        };
        let value = match inline {
            Some(v) => v.to_string(),
            None => match args.get(i + 1) {
                Some(next) if SPACE_FORM.contains(&flag) && !next.starts_with('-') => {
                    i += 1;
                    next.clone()
                }
                _ => return Err(format!("--{flag} needs a value, written as --{flag}=<value>.")),
            },
        };
        if seen.iter().any(|(f, _)| *f == flag) {
            return Err(format!("--{flag} was given more than once."));
        }
        seen.push((flag, value));
        i += 1;
    }
    let get = |flag: &str| seen.iter().find(|(f, _)| *f == flag).map(|(_, v)| v.as_str());

    if let Some(change_file) = get("change") {
        if seen.len() > 1 {
            return Err("--change cannot be combined with --repo, --ref, --pr, --title or --description.".to_string());
        }
        if change_file.is_empty() {
            return Err("--change needs the path of a session.json file.".to_string());
        }
        return Ok(ParsedArgs::ChangeFile(resolve_path(cwd, Path::new(change_file))));
    }

    let repo_arg = get("repo");
    if repo_arg == Some("") {
        return Err("--repo needs a path.".to_string());
    }
    let (rev, pr) = (get("ref"), get("pr"));
    if rev.is_some() && pr.is_some() {
        return Err("Give either --ref or --pr, not both.".to_string());
    }
    let target = match (rev, pr) {
        (None, None) => return Err("Give the change as --ref=<commit | a..b | a...b> or --pr=<digits>.".to_string()),
        (_, Some(pr)) => {
            validate_pr(pr)?;
            Target::Pr(pr.to_string())
        }
        (Some(rev), None) => {
            validate_rev(rev)?;
            if rev.contains("..") { Target::Range(rev.to_string()) } else { Target::Commit(rev.to_string()) }
        }
    };
    Ok(ParsedArgs::Spec(ChangeSpec {
        repo: resolve_path(cwd, Path::new(repo_arg.unwrap_or("."))),
        title: get("title").map(str::to_string),
        description: get("description").map(str::to_string),
        target,
    }))
}
