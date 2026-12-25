//! Fixtures for the generator tests: hand-built diffs, a small real git repository and an answer that passes every
//! check.
#![allow(dead_code)]

use std::path::PathBuf;

use rundr_explain::model::*;
use rundr_git::model::*;
use serde_json::{Value, json};

use super::{Temp, commit_all, git, temp_dir, write};

pub const NARRATION: &str = "The queue now hands every job to the retry helper, which runs it up to three times before giving up.";

/// A hunk from rows of marker + text, such as ` unchanged`, `+added`, `-removed`.
pub fn hunk_of(reference: &str, rows: &[&str]) -> Hunk {
    let (mut old_no, mut new_no) = (0u32, 0u32);
    let lines: Vec<DiffLine> = rows
        .iter()
        .map(|row| {
            let marker = match row.chars().next() {
                Some('+') => Marker::Add,
                Some('-') => Marker::Del,
                _ => Marker::Context,
            };
            if marker != Marker::Add {
                old_no += 1;
            }
            if marker != Marker::Del {
                new_no += 1;
            }
            DiffLine {
                marker,
                text: row.chars().skip(1).collect(),
                old_no: (marker != Marker::Add).then_some(old_no),
                new_no: (marker != Marker::Del).then_some(new_no),
                no_eol: false,
            }
        })
        .collect();
    Hunk {
        id: format!("id-{}", reference.to_lowercase()),
        ref_: reference.to_string(),
        header: format!("@@ -1,{old_no} +1,{new_no} @@ fn"),
        old_start: 1,
        old_lines: old_no,
        new_start: 1,
        new_lines: new_no,
        section: "fn".to_string(),
        lines,
    }
}

pub fn rows_of(rows: &[String]) -> Vec<&str> {
    rows.iter().map(String::as_str).collect()
}

pub fn file_of(path: &str, hunks: Vec<Hunk>) -> DiffFile {
    let count = |m: Marker| hunks.iter().flat_map(|h| &h.lines).filter(|l| l.marker == m).count() as u32;
    DiffFile {
        path: path.to_string(),
        old_path: None,
        status: FileStatus::Modified,
        binary: false,
        is_lock: false,
        typechange: false,
        additions: count(Marker::Add),
        deletions: count(Marker::Del),
        hunks,
    }
}

pub fn with(mut file: DiffFile, change: impl FnOnce(&mut DiffFile)) -> DiffFile {
    change(&mut file);
    file
}

pub fn diff_of(files: Vec<DiffFile>) -> DiffIndex {
    DiffIndex { base: "a".repeat(40), head: "b".repeat(40), files }
}

pub fn change_of() -> ResolvedChange {
    ResolvedChange {
        repo_root: "/nowhere/fixture".to_string(),
        repo_key: "fixture-0a1b2c3d".to_string(),
        base: "a".repeat(40),
        head: "b".repeat(40),
        title: "Retry failed jobs".to_string(),
        description: "Jobs that fail are now retried before the queue gives up.".to_string(),
        commits: vec![Commit {
            sha: "b".repeat(40),
            subject: "Retry failed jobs".to_string(),
            body: "Three tries, then the error is thrown.".to_string(),
        }],
        pr: None,
        forge: None,
        label: "fixture bbbbbbb".to_string(),
        against: None,
        branch: None,
        worktree: false,
    }
}

/// The lines `from..=to` of a hunk as an excerpt string.
pub fn excerpt_of(hunk: &Hunk, from: usize, to: usize) -> String {
    hunk.lines[from..=to].iter().map(|l| format!("{}{}", l.marker.as_char(), l.text)).collect::<Vec<_>>().join("\n")
}

/// An answer that passes every check for `diff`: three steps over the hunks that may be quoted (not lockfile,
/// binary or deleted), each excerpt two lines from its first added line.
pub fn good_answer(diff: &DiffIndex) -> Value {
    let usable: Vec<&Hunk> = diff
        .files
        .iter()
        .filter(|f| !f.is_lock && !f.binary && f.status != FileStatus::Deleted)
        .flat_map(|f| &f.hunks)
        .collect();
    assert!(!usable.is_empty(), "good_answer needs a diff with a hunk that may be quoted");
    let steps: Vec<Value> = (0..3)
        .map(|i| {
            let hunk = usable[i % usable.len()];
            let at = hunk.lines.iter().position(|l| l.marker == Marker::Add && !l.text.trim().is_empty()).unwrap_or(0);
            json!({
                "title": format!("Step {}", i + 1),
                "narration": NARRATION,
                "hunk": hunk.ref_,
                "excerpt": excerpt_of(hunk, at, (at + 1).min(hunk.lines.len() - 1)),
                "focus": ["queue"],
                "edges": [["queue", "retry"]],
            })
        })
        .collect();
    json!({
        "title": "Retry failed jobs",
        "summary": "The queue retries a failing job up to three times.",
        "nodes": [
            { "id": "queue", "label": "Queue", "kind": "module" },
            { "id": "retry", "label": "Retry helper", "kind": "function", "detail": "Runs the work again after a failure." },
        ],
        "edges": [{ "from": "queue", "to": "retry", "label": "calls" }],
        "steps": steps,
    })
}

const QUEUE_BASE: &str = "export interface Job {
  id: string;
  run: () => Promise<void>;
}

export class Queue {
  private jobs: Job[] = [];

  add(job: Job): void {
    this.jobs.push(job);
  }

  size(): number {
    return this.jobs.length;
  }

  async drain(): Promise<void> {
    for (const job of this.jobs) {
      await job.run();
    }
    this.jobs = [];
  }

  clear(): void {
    this.jobs = [];
  }
}
";

const RETRY: &str = "export async function retry<T>(work: () => Promise<T>, times: number): Promise<T> {
  let lastError: unknown;
  for (let attempt = 0; attempt < times; attempt += 1) {
    try {
      return await work();
    } catch (error) {
      lastError = error;
    }
  }
  throw lastError;
}
";

pub struct GenRepo {
    pub repo: Temp,
    /// A scratch folder of its own for session files, targets and homes.
    pub work: Temp,
    pub base: String,
    pub head: String,
    /// The id of a blob, which is an object but not a commit.
    pub blob: String,
    pub change: ResolvedChange,
}

impl GenRepo {
    /// A `session.json` holding the change, for `--change=`.
    pub fn change_file(&self) -> PathBuf {
        let path = self.work.path.join("session.json");
        std::fs::write(&path, serde_json::to_string(&self.change).expect("change json")).expect("write change file");
        path
    }
}

/// What the two-commit repository of [`gen_repo`] is, made once per test binary by real git and copied for each test: a copy of a folder of a dozen files is a millisecond, the git calls that make
/// one are most of a test's cost, and the tests that use it ask git about it (diff, rev-parse) as they would of any repository.
struct Template {
    dir: Temp,
    base: String,
    head: String,
    blob: String,
}

static TEMPLATE: std::sync::OnceLock<Template> = std::sync::OnceLock::new();

fn template() -> &'static Template {
    TEMPLATE.get_or_init(|| {
        let dir = super::temp_dir_until_exit();
        git(&dir.path, &["init", "-q"]);
        write(&dir.path, "src/queue.ts", QUEUE_BASE);
        write(&dir.path, "src/old.ts", "export const legacy = true;\n");
        write(&dir.path, "package-lock.json", "{\n  \"name\": \"fixture\",\n  \"lockfileVersion\": 3\n}\n");
        let base = commit_all(&dir.path, "Add the queue");
        let head_queue = format!(
            "import {{ retry }} from './retry';\n\n{}",
            QUEUE_BASE.replace("await job.run();", "await retry(() => job.run(), 3);")
        );
        write(&dir.path, "src/queue.ts", head_queue);
        write(&dir.path, "src/retry.ts", RETRY);
        std::fs::remove_file(dir.path.join("src/old.ts")).expect("remove old.ts");
        write(&dir.path, "package-lock.json", "{\n  \"name\": \"fixture\",\n  \"lockfileVersion\": 3,\n  \"packages\": {}\n}\n");
        git(&dir.path, &["add", "-A"]);
        git(&dir.path, &["commit", "-q", "-m", "Retry failed jobs", "-m", "Three tries, then the error is thrown."]);
        let head = git(&dir.path, &["rev-parse", "HEAD"]);
        let blob = git(&dir.path, &["rev-parse", "HEAD:src/queue.ts"]);
        Template { dir, base, head, blob }
    })
}

/// Copies the folder `from` into the existing folder `to`: files, folders and links, with their permissions.
fn copy_tree(from: &std::path::Path, to: &std::path::Path) {
    for entry in std::fs::read_dir(from).expect("read the template").flatten() {
        let (src, dst) = (entry.path(), to.join(entry.file_name()));
        let kind = entry.file_type().expect("file type");
        if kind.is_dir() {
            std::fs::create_dir(&dst).expect("make a folder");
            copy_tree(&src, &dst);
        } else if kind.is_symlink() {
            std::os::unix::fs::symlink(std::fs::read_link(&src).expect("read a link"), &dst).expect("make a link");
        } else {
            std::fs::copy(&src, &dst).expect("copy a file");
        }
    }
}

/// A repository with two commits. The second modifies `src/queue.ts` in two places, adds `src/retry.ts`, deletes
/// `src/old.ts` and touches `package-lock.json`.
pub fn gen_repo() -> GenRepo {
    let t = template();
    let repo = temp_dir();
    copy_tree(&t.dir.path, &repo.path);
    let (base, head, blob) = (t.base.clone(), t.head.clone(), t.blob.clone());
    let mut change = change_of();
    change.repo_root = repo.path.display().to_string();
    change.base = base.clone();
    change.head = head.clone();
    change.commits = vec![Commit { sha: head.clone(), subject: "Retry failed jobs".to_string(), body: "Three tries, then the error is thrown.".to_string() }];
    GenRepo { repo, work: temp_dir(), base, head, blob, change }
}

// ---- running the CLI in-process ----

#[derive(Clone, Default)]
struct Capture(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for Capture {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().expect("capture").extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// What `rundr explain <args>` did.
pub struct Ran {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

impl Ran {
    /// Every non-empty line of `text` parsed as JSON.
    pub fn json_lines(text: &str) -> Vec<Value> {
        text.lines().filter(|l| !l.is_empty()).map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("{l:?}: {e}"))).collect()
    }

    pub fn last_error(&self) -> Value {
        Ran::json_lines(&self.stderr).pop().unwrap_or(Value::Null)
    }

    pub fn phases(&self) -> Vec<String> {
        Ran::json_lines(&self.stderr).iter().filter_map(|l| l["phase"].as_str().map(str::to_string)).collect()
    }
}

/// Runs the CLI in this process with `env` as its environment and `cwd` as its working directory.
pub fn run_cli(args: &[&str], env: Vec<(String, String)>, cwd: &std::path::Path, cancel: rundr_explain::generator::llm::Cancel) -> Ran {
    let (out, err) = (Capture::default(), Capture::default());
    let mut io = rundr_explain::cli::Io {
        stdout: Box::new(out.clone()),
        stderr: Box::new(err.clone()),
        env,
        cwd: cwd.to_path_buf(),
        cancel,
    };
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    let code = rundr_explain::cli::run(&args, &mut io);
    let text = |c: &Capture| String::from_utf8_lossy(&c.0.lock().expect("capture")).into_owned();
    Ran { code, stdout: text(&out), stderr: text(&err) }
}
