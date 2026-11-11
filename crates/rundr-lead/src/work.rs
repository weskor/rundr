//! Starting and closing work items: a worktree, a worker agent in an hc terminal, a registry entry.

use crate::agent::Agent;
use crate::exec::{self, hc_bin};
use crate::registry::{self, WorkItem};
use crate::remote;
use crate::project::{self, Project};
use crate::worktree::{self, Created, Repo};
use std::path::{Path, PathBuf};

pub struct StartArgs {
    pub repo: PathBuf,
    pub branch: String,
    pub base: Option<String>,
    pub agent: Agent,
    pub task: String,
    /// The lead's hc terminal of the repo's project: the worker's parent and where it reports.
    pub parent: Option<String>,
}

/// An id for a space or tab label, in the shape the app makes its own (`sp` + 32 hex digits).
pub fn fresh_id(prefix: &str) -> String {
    use std::hash::{BuildHasher, Hasher};
    let random = || std::collections::hash_map::RandomState::new().build_hasher().finish();
    format!("{prefix}{:016x}{:016x}", random(), random())
}

/// The hc terminal name of an item: `w3-feature-fix-login`, within hc's 32 characters of `a-z 0-9 - _`.
pub fn terminal_name(id: &str, branch: &str) -> String {
    let slug = worktree::slug(branch).unwrap_or_default();
    let name: String = format!("{id}-{slug}").chars().take(32).collect();
    name.trim_end_matches('-').to_owned()
}

/// The branch a request should merge into, from what the worktree was cut from: `origin/release-2.1` →
/// `release-2.1`. `None` when that says nothing (an existing branch, `HEAD`, a commit): the repo's default branch then.
pub fn target_branch(base: Option<&str>) -> Option<String> {
    let b = base?;
    let b = b.strip_prefix("refs/remotes/origin/").or_else(|| b.strip_prefix("origin/")).unwrap_or(b);
    let sha_like = b.len() >= 7 && b.chars().all(|c| c.is_ascii_hexdigit());
    (b != "HEAD" && !b.is_empty() && !sha_like).then(|| b.to_owned())
}

/// The first message of a worker: the task, and the standing rules of the lead's workers. `base` is what its
/// branch was cut from: the request is opened against that branch, not the repo's default.
pub fn worker_prompt(branch: &str, base: Option<&str>, task: &str, parent: Option<&str>) -> String {
    let report = match parent {
        Some(p) => format!("Report to the lead with `hc send {p} \"<what you did, or what blocks you>\"` when you are done or stuck, not only in your own output."),
        None => "Say what you did, or what blocks you, in your last message.".to_owned(),
    };
    let (gh, glab) = match target_branch(base) {
        Some(t) => (format!("`gh pr create --fill --base {t}`"), format!("`glab mr create --fill --yes --target-branch {t}`")),
        None => ("`gh pr create --fill`".to_owned(), "`glab mr create --fill --yes`".to_owned()),
    };
    format!(
        "You are a worker agent started by a lead agent. Your terminal is already in your own git worktree, on branch `{branch}`. Work only here.\n\nTask: {}\n\nRules: commit in small commits. When the change is complete, push the branch (`git push -u origin {branch}`) and open a merge request or pull request ({glab} on GitLab, {gh} on GitHub). Do not merge it. Do not start other agents, and do not run `rundr work start`, `rundr work done` or `rundr review merge` (they are refused in a worker's terminal). Review comments will reach you from the lead; fix them and push. {report}",
        task.trim()
    )
}

/// What `hc run --json` prints: the address of the new terminal.
fn address_of(json: &str) -> Result<String, String> {
    let v: serde_json::Value = serde_json::from_str(json.trim()).map_err(|e| format!("unexpected `hc run` output ({e}): {json}"))?;
    v["address"].as_str().filter(|a| !a.is_empty()).map(str::to_owned).ok_or_else(|| format!("`hc run` printed no address: {json}"))
}

/// Creates the worktree and branch, starts the worker agent in it interactively through `hc run --bg`, and
/// records the item. `log` hears each step as it happens. If a step after the worktree fails, the worktree
/// (and a branch this call made) is removed again.
///
/// The terminal is started with:
/// - labels `herdr.space=<sp…>`, `herdr.tab=<tb…>` (fresh ids: the app adopts it as a space of its own) and
///   `rundr.work=<id>`;
/// - `--outlive-parent`: by default hc ends a terminal when its parent's program ends, and the lead is
///   restarted now and then; the worker must not die with it. The parent link itself stays (checked: `parent`
///   in `hc get`), so the worker still shows under the lead;
/// - `--keep`: a lost program is replaced by a shell, never re-run (what the app asks for, too).
pub fn start(home: &Path, args: StartArgs, log: &mut dyn FnMut(&str)) -> Result<WorkItem, String> {
    let task = args.task.trim().to_owned();
    if task.is_empty() {
        return Err("no task: say what the worker should do, after the options".into());
    }
    let repo: Repo = worktree::repo_of(&args.repo)?;
    let project: Project = repo.project.clone();
    let created: Created = worktree::create(&repo, &args.branch, args.base.as_deref())?;
    // The id only now: a refused branch or base must not use one up.
    let id = registry::allocate_id(home).inspect_err(|_| worktree::rollback(&repo, &args.branch, &created))?;
    log(&format!("created worktree {} on branch {}{}", created.path.display(), args.branch, created.base.as_ref().map(|b| format!(" from {b}")).unwrap_or_default()));
    let placed = (|| {
        let origin = remote::origin_url(&repo.root);
        let forge = origin.as_deref().and_then(remote::parse_remote).map(|r| remote::detect(&r));
        let (space, tab) = (fresh_id("sp"), fresh_id("tb"));
        let name = terminal_name(&id, &args.branch);
        let prompt = worker_prompt(&args.branch, created.base.as_deref(), &task, args.parent.as_deref());
        let hc = hc_bin();
        let cwd = created.path.to_string_lossy().into_owned();
        let run_args: Vec<String> = [
            "run",
            "--bg",
            "--json",
            "--name",
            &name,
            "--cwd",
            &cwd,
            "--label",
            &format!("herdr.space={space}"),
            "--label",
            &format!("herdr.tab={tab}"),
            "--label",
            &format!("rundr.work={id}"),
            "--label",
            &format!("{}={}", project::LABEL, project.id),
            "--outlive-parent",
            "--keep",
            "--",
            args.agent.program(),
            &prompt,
        ]
        .map(String::from)
        .into();
        let out = exec::run_ok(&hc, &run_args, None, exec::TIMEOUT).map_err(|e| format!("cannot start {}: {e}", args.agent.program()))?;
        let terminal = address_of(&out)?;
        log(&format!("started {} as terminal {terminal} ({name})", args.agent.program()));
        let item = WorkItem {
            id: id.clone(),
            repo: repo.root.clone(),
            repo_name: repo.name.clone(),
            branch: args.branch.clone(),
            base: created.base.clone(),
            worktree: created.path.clone(),
            task: task.clone(),
            agent: args.agent,
            project: project.id.clone(),
            terminal: terminal.clone(),
            space,
            tab,
            parent: args.parent.clone(),
            origin,
            forge,
            created: now(),
            done: None,
        };
        if let Err(e) = registry::insert(home, item.clone()) {
            // A worker nobody tracks is worse than none.
            let _ = exec::run(&hc, &["kill", &terminal], None, exec::TIMEOUT);
            return Err(e);
        }
        Ok(item)
    })();
    placed.inspect_err(|_| {
        worktree::rollback(&repo, &args.branch, &created);
        log("rolled back the worktree");
    })
}

/// What `done` did, line by line.
pub struct Done {
    pub item: WorkItem,
    pub notes: Vec<String>,
}

/// [`done_with`], never discarding ignored files.
pub fn done(home: &Path, id: &str, remove_worktree: bool) -> Result<Done, String> {
    done_with(home, id, remove_worktree, false)
}

/// Closes an active item: ends its worker terminal (if it still runs) and removes it, optionally removes the
/// worktree, and marks the item done. The branch is never deleted. With `remove_worktree`, a worktree whose
/// removal would lose work is refused up front, before anything is stopped, and the item stays active: uncommitted
/// or untracked files always, and ignored files that are not build output (`.env`, local config) unless
/// `discard_ignored` says to lose them.
pub fn done_with(home: &Path, id: &str, remove_worktree: bool, discard_ignored: bool) -> Result<Done, String> {
    let item = registry::find_active(&registry::load(home)?, id)?;
    let mut notes = Vec::new();
    if remove_worktree {
        worktree::ensure_clean(&item.worktree, &item.project_dir(), discard_ignored)?;
    }
    let hc = hc_bin();
    let gone = |said: &str| said.contains("not_found") || said.contains("not found");
    match exec::run(&hc, &["kill", &item.terminal], None, exec::TIMEOUT) {
        Ok(o) if o.ok => notes.push(format!("stopped terminal {}", item.terminal)),
        Ok(o) if gone(&o.said()) || o.said().contains("finished") => notes.push(format!("terminal {} had ended already", item.terminal)),
        Ok(o) => notes.push(format!("could not stop terminal {}: {}", item.terminal, o.said())),
        Err(e) => notes.push(e),
    }
    if let Ok(o) = exec::run(&hc, &["rm", &item.terminal], None, exec::TIMEOUT)
        && o.ok
    {
        notes.push(format!("removed terminal {}", item.terminal));
    }
    if remove_worktree {
        worktree::remove(&item.repo, &item.worktree)?;
        notes.push(format!("removed worktree {}", item.worktree.display()));
    } else {
        notes.push(format!("kept worktree {} and branch {}", item.worktree.display(), item.branch));
    }
    registry::update(home, |reg| {
        if let Some(i) = reg.items.iter_mut().find(|i| i.id == item.id) {
            i.done = Some(now());
        }
        Ok(())
    })?;
    Ok(Done { item, notes })
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_names_fit_hc() {
        let ok = |n: &str| n.len() <= 32 && !n.is_empty() && n.chars().all(|c| matches!(c, 'a'..='z' | '0'..='9' | '-' | '_'));
        for (id, branch) in [("w3", "feature/Fix_Login"), ("w12", "a-very-long-branch-name/that-goes-on-and-on-forever"), ("w1", "x")] {
            let n = terminal_name(id, branch);
            assert!(ok(&n), "{n}");
        }
        // Cutting at 32 must not leave a dangling dash.
        assert_eq!(terminal_name("w3", "abcdefghijklmnopqrstuvwxyz-0123"), "w3-abcdefghijklmnopqrstuvwxyz-01");
        assert!(!terminal_name("w3", "abcdefghijklmnopqrstuvwxyz01-b").ends_with('-'));
    }

    #[test]
    fn hc_run_output_gives_the_address_or_says_what_it_got() {
        assert_eq!(address_of("{\"address\":\"t7\",\"agent\":\"claude\"}\n").unwrap(), "t7");
        assert_eq!(address_of("{\"address\":\"vps/t7\"}").unwrap(), "vps/t7");
        assert!(address_of("[hc] still running as t3").unwrap_err().contains("unexpected"));
        assert!(address_of("{\"error\":1}").unwrap_err().contains("no address"));
    }

    #[test]
    fn a_worker_opens_its_request_against_the_branch_it_was_cut_from() {
        assert_eq!(target_branch(Some("origin/release-2.1")).as_deref(), Some("release-2.1"));
        assert_eq!(target_branch(Some("origin/feature/x")).as_deref(), Some("feature/x"));
        assert_eq!(target_branch(Some("main")).as_deref(), Some("main"));
        // Nothing to name: the existing branch, HEAD, a commit.
        assert_eq!(target_branch(None), None);
        assert_eq!(target_branch(Some("HEAD")), None);
        assert_eq!(target_branch(Some("3b043f6350940a0c")), None);
        let p = worker_prompt("fix", Some("origin/release-2.1"), "do it", Some("t1"));
        assert!(p.contains("gh pr create --fill --base release-2.1") && p.contains("glab mr create --fill --yes --target-branch release-2.1"), "{p}");
        let d = worker_prompt("fix", None, "do it", None);
        assert!(d.contains("`gh pr create --fill`") && !d.contains("--base"), "{d}");
    }
}
