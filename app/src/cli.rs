//! `rundr work …` and `rundr review …`: the lead agent's commands. They run before any window or core
//! connection (see `main`), print what they did, and exit; errors go to stderr and name the missing tool or the
//! bad argument. Everything real is in `rundr-lead`; this is argument parsing and printing.

use crate::settings::{self, Settings};
use rundr_lead::{grants, project_settings};
use rundr_lead::{Agent, WorkItem, forge, project, registry, work, workspace};
use std::path::PathBuf;

pub const USAGE: &str = "\
usage:
  rundr work start --repo <path> --branch <name> [--base <ref>] [--agent claude|omp] <task...>
  rundr work ls [--json] [--all]
  rundr work done <id> [--remove-worktree [--discard-ignored]]
  rundr review status [<id>] [--json] [--all]
  rundr review comments <id>
  rundr review merge <id>
  rundr help
Run from a project lead's terminal, `work start` refuses a repo of another project and `work ls` / `review status` show
only that project (`--all`: every project); `work done`, `review comments` and `review merge` refuse another project's items.
A worker's terminal is refused `work start`, `work done` and `review merge`; the read-only commands stay allowed.
(rundr with no command, or with rune's own options such as --scene, opens the app)";

#[derive(Debug, PartialEq)]
pub enum Cmd {
    WorkStart { repo: PathBuf, branch: String, base: Option<String>, agent: Option<Agent>, task: String },
    WorkLs { json: bool, all: bool },
    WorkDone { id: String, remove_worktree: bool, discard_ignored: bool },
    ReviewStatus { id: Option<String>, json: bool, all: bool },
    ReviewComments { id: String },
    ReviewMerge { id: String },
    Help,
}

/// Runs the command if `args` (without the program name) is one: `Some(exit code)`. No arguments, or a first
/// one starting with `-` (rune's own: `--scene`, `--snap`, …), is not a command: `None`, open the app. Any other
/// first word that is not a command prints the usage and fails.
pub fn run(args: &[String]) -> Option<i32> {
    let first = args.first()?;
    if first.starts_with('-') {
        return None;
    }
    let cmd = match parse(args) {
        Ok(Cmd::Help) => {
            println!("{USAGE}");
            return Some(0);
        }
        Ok(cmd) => cmd,
        Err(e) => {
            eprintln!("rundr: {e}\n{USAGE}");
            return Some(2);
        }
    };
    Some(match execute(cmd) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("rundr: {e}");
            1
        }
    })
}

/// Splits `--name value` and `--name=value`.
struct Words<'a> {
    rest: std::slice::Iter<'a, String>,
}

impl<'a> Words<'a> {
    fn value(&mut self, name: &str, inline: Option<&str>) -> Result<String, String> {
        match inline {
            Some(v) => Ok(v.to_owned()),
            None => self.rest.next().cloned().ok_or_else(|| format!("{name} needs a value")),
        }
    }
}

pub fn parse(args: &[String]) -> Result<Cmd, String> {
    let (group, sub) = (args.first().map(String::as_str), args.get(1).map(String::as_str));
    if group == Some("help") {
        return Ok(Cmd::Help);
    }
    let known = |g: &str, subs: &str| format!("rundr {g} needs one of: {subs}");
    let sub = match (group, sub) {
        (Some("work"), Some(s @ ("start" | "ls" | "done"))) | (Some("review"), Some(s @ ("status" | "comments" | "merge"))) => s,
        (Some("work"), Some(s)) => return Err(format!("unknown command `work {s}`: {}", known("work", "start, ls, done"))),
        (Some("review"), Some(s)) => return Err(format!("unknown command `review {s}`: {}", known("review", "status, comments, merge"))),
        (Some("work"), None) => return Err(known("work", "start, ls, done")),
        (Some("review"), None) => return Err(known("review", "status, comments, merge")),
        (Some(other), _) => return Err(format!("unknown command {other:?}")),
        (None, _) => return Ok(Cmd::Help),
    };
    let mut w = Words { rest: args[2..].iter() };
    let (mut repo, mut branch, mut base, mut agent) = (None, None, None, None);
    let (mut json, mut all, mut remove_worktree, mut discard_ignored) = (false, false, false, false);
    let mut positional: Vec<String> = Vec::new();
    while let Some(arg) = w.rest.next() {
        if arg == "--" {
            positional.extend(w.rest.by_ref().cloned());
            break;
        }
        let Some(flag) = arg.strip_prefix("--") else {
            positional.push(arg.clone());
            continue;
        };
        let (name, inline) = flag.split_once('=').map_or((flag, None), |(n, v)| (n, Some(v)));
        match (sub, name) {
            ("start", "repo") => repo = Some(PathBuf::from(w.value("--repo", inline)?)),
            ("start", "branch") => branch = Some(w.value("--branch", inline)?),
            ("start", "base") => base = Some(w.value("--base", inline)?),
            ("start", "agent") => {
                let v = w.value("--agent", inline)?;
                agent = Some(Agent::parse(&v).ok_or_else(|| format!("--agent {v:?}: expected claude or omp"))?);
            }
            ("ls" | "status", "json") if inline.is_none() => json = true,
            ("ls" | "status", "all") if inline.is_none() => all = true,
            ("done", "remove-worktree") if inline.is_none() => remove_worktree = true,
            ("done", "discard-ignored") if inline.is_none() => discard_ignored = true,
            _ => return Err(format!("unknown option --{name} for `{} {sub}`", group.unwrap_or_default())),
        }
    }
    let one_id = |mut p: Vec<String>, what: &str| match p.len() {
        1 => Ok(p.remove(0)),
        0 => Err(format!("`{what}` needs a work item id (see `rundr work ls`)")),
        _ => Err(format!("`{what}` takes one work item id, got {}", p.len())),
    };
    Ok(match (group.unwrap_or_default(), sub) {
        ("work", "start") => {
            let task = positional.join(" ");
            if task.trim().is_empty() {
                return Err("`work start` needs the task as text after the options".into());
            }
            Cmd::WorkStart { repo: repo.ok_or("`work start` needs --repo <path>")?, branch: branch.ok_or("`work start` needs --branch <name>")?, base, agent, task }
        }
        ("work", "ls") if positional.is_empty() => Cmd::WorkLs { json, all },
        ("work", "ls") => return Err("`work ls` takes no arguments".into()),
        ("work", "done") if discard_ignored && !remove_worktree => return Err("--discard-ignored only means something with --remove-worktree".into()),
        ("work", "done") => Cmd::WorkDone { id: one_id(positional, "work done")?, remove_worktree, discard_ignored },
        ("review", "status") if positional.len() <= 1 => Cmd::ReviewStatus { id: positional.pop(), json, all },
        ("review", "status") => return Err("`review status` takes at most one work item id".into()),
        ("review", "comments") => Cmd::ReviewComments { id: one_id(positional, "review comments")? },
        ("review", _) => Cmd::ReviewMerge { id: one_id(positional, "review merge")? },
        _ => unreachable!("sub was matched against the known commands above"),
    })
}

fn settings() -> Result<Settings, String> {
    let path = settings::file("settings.json");
    Settings::load(&path).map_err(|e| format!("{}: {e}", path.display()))
}

/// The settings in force for a project: its own (`$RUNDR_HOME/projects.json`) over the global ones, with merging in
/// force only where rundr's own dialogs confirmed it (`rundr_lead::grants`). A file that does not read is an error
/// naming it: it must not silently stop guarding a merge.
fn effective(home: &std::path::Path, project: &str, global: &Settings) -> Result<project_settings::Effective, String> {
    Ok(project_settings::load_id(home, project)?.effective(project, global.lead.agent, global.lead.merge_when_ready, &grants::load(home)))
}

/// Why a lead may not merge. Whatever decided it, the lead is told the same and nothing about where it is decided: a
/// refusal that names a file or a switch is a hint at what to write.
fn merging_is_off(id: &str, project: &str) -> String {
    let path = short(project);
    let name = path.rsplit('/').next().unwrap_or(&path).to_owned();
    format!("not merging {id}: merging by a lead is not turned on for project {name}. Tell the user the request is ready and let them merge it")
}

fn pretty<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string_pretty(v).unwrap_or_default()
}

/// An active item; from a project lead's terminal only one of its own project.
fn load_item(id: &str, scope: Option<&str>) -> Result<WorkItem, String> {
    let item = registry::find_active(&registry::load(&settings::home_dir())?, id)?;
    outside(&item.project, scope).map_or(Ok(item), |why| Err(format!("{id}: {why}")))
}

/// Why a terminal scoped to project `scope` may not touch something of project `project` (`None`: it may).
fn outside(project: &str, scope: Option<&str>) -> Option<String> {
    scope.filter(|s| *s != project).map(|s| format!("this terminal belongs to project {}, and that belongs to project {}: only that project's lead works on it", short(s), short(project)))
}

/// A project id (a git directory) as its repository's path, for messages: two projects may share a folder name.
fn short(id: &str) -> String {
    id.strip_suffix("/.git").unwrap_or(id).to_owned()
}

/// The commands that change things are for a lead's terminal or a person's shell, never a worker's.
fn refuse_worker(caller: &project::Caller, what: &str) -> Result<(), String> {
    if caller.worker { Err(format!("`{what}` is refused in a worker's terminal: only the project's lead (or a person) starts, closes and merges work")) } else { Ok(()) }
}

/// Looks like `w3  shop  claude  t12  feat/x  /src/app-wt-feat-x  first words of the task`.
fn work_line(i: &WorkItem) -> String {
    let task: String = i.task.split_whitespace().collect::<Vec<_>>().join(" ");
    let task = if task.chars().count() > 60 { format!("{}…", task.chars().take(59).collect::<String>()) } else { task };
    format!("{:<4} {:<10} {:<6} {:<8} {}  {}  {task}", i.id, i.repo_name, i.agent.program(), i.terminal, i.branch, i.worktree.display())
}

fn execute(cmd: Cmd) -> Result<(), String> {
    let home = settings::home_dir();
    // Which project's lead is calling (its terminal's `rundr.project` label), if one is.
    let caller = if matches!(cmd, Cmd::Help) { project::Caller::default() } else { project::caller()? };
    let scope = caller.project.as_deref();
    match cmd {
        Cmd::Help => println!("{USAGE}"),
        Cmd::WorkStart { repo, branch, base, agent, task } => {
            refuse_worker(&caller, "rundr work start")?;
            let project = project::of_folder(&repo)?;
            if let Some(why) = outside(&project.id, scope) {
                return Err(format!("not starting work in {}: {why}", repo.display()));
            }
            // The agent and the base default to the project's own settings, then to the global agent and the repository's default branch.
            let in_force = effective(&home, &project.id, &settings()?)?;
            let agent = agent.unwrap_or(in_force.agent.0);
            let base = base.or(in_force.base.0);
            // The project's folder exists (and its memory files) from the first work item on, even before the app made it.
            let exe = std::env::current_exe().map_err(|e| format!("cannot tell where rundr is: {e}"))?;
            workspace::scaffold(&home, &exe, &project)?;
            // The worker reports to its project's lead, whoever asked for it, and only to one whose agent runs: a
            // report is typed into the parent's terminal, and must not land in a shell prompt. With none running the
            // worker has no parent and is told to say what it did in its own output.
            let parent = project::lead_terminal(&project.id);
            if parent.is_none() {
                eprintln!("rundr: no lead is running for project {}: the worker will have no one to report to (start the lead from the app)", project.name);
            }
            let item = work::start(&home, work::StartArgs { repo, branch, base, agent, task, parent }, &mut |m| eprintln!("rundr: {m}"))?;
            println!("{}", pretty(&item));
        }
        Cmd::WorkLs { json, all } => {
            let reg = registry::load(&home)?;
            let active: Vec<&WorkItem> = reg.active().filter(|i| all || outside(&i.project, scope).is_none()).collect();
            if json {
                println!("{}", pretty(&active));
            } else if active.is_empty() {
                println!("no active work items");
            } else {
                for i in active {
                    println!("{}", work_line(i));
                }
            }
        }
        Cmd::WorkDone { id, remove_worktree, discard_ignored } => {
            refuse_worker(&caller, "rundr work done")?;
            load_item(&id, scope)?;
            let done = work::done_with(&home, &id, remove_worktree, discard_ignored)?;
            println!("work item {} ({}) is done", done.item.id, done.item.branch);
            for n in done.notes {
                println!("  {n}");
            }
        }
        Cmd::ReviewStatus { id, json, all } => {
            let items: Vec<WorkItem> = match &id {
                Some(id) => vec![load_item(id, if all { None } else { scope })?],
                None => registry::load(&home)?.active().filter(|i| all || outside(&i.project, scope).is_none()).cloned().collect(),
            };
            // One forge call at a time is slow with several items; they are independent.
            let results: Vec<Result<rundr_lead::Review, String>> = std::thread::scope(|s| {
                let handles: Vec<_> = items.iter().map(|i| s.spawn(|| forge::review(i))).collect();
                handles.into_iter().map(|h| h.join().unwrap_or_else(|_| Err("the query panicked".into()))).collect()
            });
            if json {
                let rows: Vec<_> = items
                    .iter()
                    .zip(&results)
                    .map(|(i, r)| serde_json::json!({ "id": i.id, "branch": i.branch, "worktree": i.worktree, "review": r.as_ref().ok(), "error": r.as_ref().err() }))
                    .collect();
                println!("{}", pretty(&rows));
            } else if items.is_empty() {
                println!("no active work items");
            } else {
                for (i, r) in items.iter().zip(&results) {
                    match r {
                        Ok(r) => println!("{:<4} {}  {}", i.id, i.branch, r.line()),
                        Err(e) => println!("{:<4} {}  ERROR: {e}", i.id, i.branch),
                    }
                }
            }
            if results.iter().any(Result::is_err) {
                return Err("some reviews could not be read (see ERROR above)".into());
            }
        }
        Cmd::ReviewComments { id } => {
            let item = load_item(&id, scope)?;
            let forge::Feedback::Threads { threads, changes, .. } = forge::feedback(&item)? else {
                return Err(format!("{} ({}) has no request yet, so there are no review threads", item.id, item.branch));
            };
            // A reviewer's own summary of the changes they asked for comes first, then the threads on lines.
            let all: Vec<rundr_lead::Thread> = changes.into_iter().chain(threads).collect();
            println!("{} ({}): {} unresolved thread(s)\n", item.id, item.branch, all.len());
            print!("{}", rundr_lead::format_threads(&all));
        }
        Cmd::ReviewMerge { id } => {
            refuse_worker(&caller, "rundr review merge")?;
            // The lead merges only when the user allowed it: a person at a shell is trusted.
            let in_terminal = std::env::var("HC_TERMINAL_ID").is_ok_and(|t| !t.is_empty());
            let item = load_item(&id, scope)?;
            let in_force = effective(&home, &item.project, &settings()?)?;
            if in_terminal && !in_force.merge_when_ready.0 {
                return Err(merging_is_off(&id, &item.project));
            }
            match forge::merge_outcome(&item)? {
                forge::MergeOutcome::Merged(m) => println!("{m}\nrun `rundr work done {id}` to close the item"),
                // Queued, armed or still being merged: nothing is merged yet, so nothing is closed.
                forge::MergeOutcome::Pending(m) => println!("{m}\nnot merged yet: the `merged` event comes when it is; `rundr review status {id}` tells the state"),
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<String> {
        s.split(' ').map(str::to_owned).collect()
    }

    #[test]
    fn work_start_takes_options_in_any_place_and_the_rest_is_the_task() {
        let a = parse(&args("work start --repo /src/app --branch feat/x fix the login --base=origin/main bug --agent omp")).unwrap();
        assert_eq!(a, Cmd::WorkStart { repo: "/src/app".into(), branch: "feat/x".into(), base: Some("origin/main".into()), agent: Some(Agent::Omp), task: "fix the login bug".into() });
        // After `--` nothing is an option: a task may start with dashes or mention --flags.
        let b = parse(&args("work start --repo . --branch b -- --branch is a word here")).unwrap();
        assert_eq!(b, Cmd::WorkStart { repo: ".".into(), branch: "b".into(), base: None, agent: None, task: "--branch is a word here".into() });
    }

    #[test]
    fn bad_arguments_name_what_is_wrong() {
        let err = |s: &str| parse(&args(s)).unwrap_err();
        assert!(err("work start --branch b task").contains("--repo"));
        assert!(err("work start --repo r task").contains("--branch"));
        assert!(err("work start --repo r --branch b").contains("task"));
        assert!(err("work start --repo r --branch b --agent gpt task").contains("claude or omp"));
        assert!(err("work start --repo r --branch b --bogus task").contains("--bogus"));
        assert!(err("work start --repo").contains("--repo needs a value"));
        assert!(err("work done").contains("id"));
        assert!(err("work done w1 w2").contains("one work item id"));
        assert!(err("work done w1 --json").contains("--json"));
        assert!(err("work nope").contains("work nope"));
        assert!(err("review").contains("status, comments, merge"));
        assert!(err("frobnicate").contains("frobnicate"));
        assert!(err("review comments").contains("id"));
    }

    #[test]
    fn the_other_commands_parse() {
        assert_eq!(parse(&args("work ls --json")).unwrap(), Cmd::WorkLs { json: true, all: false });
        assert_eq!(parse(&args("work ls --all")).unwrap(), Cmd::WorkLs { json: false, all: true });
        assert_eq!(parse(&args("work done w3 --remove-worktree")).unwrap(), Cmd::WorkDone { id: "w3".into(), remove_worktree: true, discard_ignored: false });
        assert_eq!(parse(&args("work done w3 --remove-worktree --discard-ignored")).unwrap(), Cmd::WorkDone { id: "w3".into(), remove_worktree: true, discard_ignored: true });
        assert_eq!(parse(&args("review status")).unwrap(), Cmd::ReviewStatus { id: None, json: false, all: false });
        assert_eq!(parse(&args("review status w2 --json")).unwrap(), Cmd::ReviewStatus { id: Some("w2".into()), json: true, all: false });
        assert_eq!(parse(&args("review merge w2")).unwrap(), Cmd::ReviewMerge { id: "w2".into() });
        assert_eq!(parse(&args("help")).unwrap(), Cmd::Help);
    }

    #[test]
    fn a_project_lead_may_touch_only_its_own_projects_work() {
        assert_eq!(outside("/a/shop/.git", None), None, "a person's shell is not scoped");
        assert_eq!(outside("/a/shop/.git", Some("/a/shop/.git")), None);
        let why = outside("/b/api/.git", Some("/a/shop/.git")).unwrap();
        assert!(why.contains("project /a/shop") && why.contains("project /b/api"), "{why}");
        // Two repositories with one folder name are two projects: the id, not the name, decides.
        let twins = outside("/b/api/.git", Some("/a/api/.git")).unwrap();
        assert!(twins.contains("project /a/api") && twins.contains("project /b/api"), "the message tells twins apart: {twins}");
    }

    #[test]
    fn a_worker_is_refused_the_commands_that_change_things_and_nobody_else_is() {
        let worker = project::Caller { project: Some("/a/shop/.git".into()), worker: true };
        let lead = project::Caller { project: Some("/a/shop/.git".into()), worker: false };
        for what in ["rundr work start", "rundr work done", "rundr review merge"] {
            assert!(refuse_worker(&worker, what).unwrap_err().contains("refused in a worker's terminal"));
            assert!(refuse_worker(&lead, what).is_ok() && refuse_worker(&project::Caller::default(), what).is_ok());
        }
    }

    #[test]
    fn rune_options_and_an_empty_command_line_open_the_app() {
        assert_eq!(run(&[]), None);
        assert_eq!(run(&args("--scene split --snap /tmp/x.png")), None);
        assert_eq!(run(&args("frobnicate")), Some(2));
    }

    #[test]
    fn a_projects_own_settings_override_the_global_ones_and_an_unset_project_falls_back_to_them() {
        let home = std::env::temp_dir().join(format!("rundr-cli-pset-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        let global = Settings::parse(r#"{"lead": {"agent": "claude", "merge_when_ready": true}}"#).unwrap();
        grants::set_global(&home, true).unwrap();
        let api = rundr_lead::Project { id: "/a/api/.git".into(), name: "api".into(), repo: "/a/api".into() };
        project_settings::save(&home, &api, &project_settings::ProjectSettings { agent: Some(Agent::Omp), merge_when_ready: Some(false), base: Some("origin/develop".into()) }).unwrap();
        let own = effective(&home, &api.id, &global).unwrap();
        assert_eq!((own.agent.0, own.merge_when_ready.0, own.base.0.as_deref()), (Agent::Omp, false, Some("origin/develop")), "the project's settings win over a global allow");
        // Another project has none: the global settings are in force (and no base: the repository's default branch).
        let other = effective(&home, "/b/shop/.git", &global).unwrap();
        assert_eq!((other.agent, other.merge_when_ready, other.base), ((Agent::Claude, project_settings::Source::Global), (true, project_settings::Source::Global), (None, project_settings::Source::Repository)));
        // A refusal says the same whoever decided, and names no file and no setting.
        let said = merging_is_off("w1", &api.id);
        assert!(said.contains("project api") && !said.contains("json") && !said.contains("merge_when_ready") && !said.contains("settings") && !said.contains(&*home.to_string_lossy()), "{said}");
        // A project file that does not read stops the merge instead of letting it through.
        std::fs::write(project_settings::path(&home), "{ nope").unwrap();
        assert!(effective(&home, &api.id, &global).unwrap_err().contains("projects.json"));
    }

    /// The review's P1 end to end: the lead's own folder and the settings files it could write do not turn merging on.
    #[test]
    fn what_a_lead_writes_in_its_own_folder_or_in_a_settings_file_does_not_let_it_merge() {
        let home = std::env::temp_dir().join(format!("rundr-cli-selfgrant-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join("lead/api")).unwrap();
        let id = "/a/api/.git";
        let off = Settings::parse("{}").unwrap();
        // The lead's folder (where the old setting lived), the project file and the global file.
        std::fs::write(home.join("lead/api/settings.json"), r#"{"merge_when_ready": true}"#).unwrap();
        std::fs::write(project_settings::path(&home), format!(r#"{{"{id}": {{"merge_when_ready": true}}}}"#)).unwrap();
        let hand_edited = Settings::parse(r#"{"lead": {"merge_when_ready": true}}"#).unwrap();
        assert!(!effective(&home, id, &off).unwrap().merge_when_ready.0, "the project file asks, nothing confirmed it");
        assert!(!effective(&home, "/b/shop/.git", &hand_edited).unwrap().merge_when_ready.0, "settings.json asks for every project, nothing confirmed it");
        // The person confirms it in the app: now it is in force, for that project only.
        grants::set_project(&home, id, true).unwrap();
        assert!(effective(&home, id, &off).unwrap().merge_when_ready.0);
        assert!(!effective(&home, "/b/shop/.git", &off).unwrap().merge_when_ready.0);
    }
}
