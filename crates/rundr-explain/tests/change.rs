//! Port of `tests/unit/core/change.test.ts`. Every process the code under test starts is found through PATH: a shim
//! directory at the front of it holds `git` (logs its arguments, then runs the real git), `gh` and `glab` (log, then
//! print the JSON file named by EMR_FORGE_JSON, or fail). The log is the proof of what was spawned. The tests share
//! that log and the environment, so each one holds `begin()`'s guard.
#[path = "all/common/mod.rs"]
mod common;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

use common::{Temp, commit_all, git, make_repo, temp_dir, temp_dir_until_exit, write};
use rundr_explain::change::{EMPTY_TREE, Origin, parse_origin, resolve, validate_pr, validate_rev};
use rundr_explain::model::{ChangeSpec, Forge, ResolvedChange, Target};

struct Fixture {
    shim: Temp,
    log: PathBuf,
    pwned: PathBuf,
    repo: Temp,
    c1: String,
    c2: String,
    c3: String,
    blob: String,
    lock: Mutex<()>,
}

fn fixture() -> &'static Fixture {
    static F: OnceLock<Fixture> = OnceLock::new();
    F.get_or_init(|| {
        // A static is never dropped: both folders go when the process exits.
        let repo = temp_dir_until_exit();
        git(&repo.path, &["init", "-q"]);
        let r = &repo.path;
        write(r, "a.txt", "one\n");
        let c1 = commit_all(r, "first");
        write(r, "a.txt", "one\ntwo\n");
        let c2 = commit_all(r, "second\n\nBody text.");
        git(r, &["checkout", "-q", "-b", "side", &c1]);
        write(r, "b.txt", "side\n");
        let c3 = commit_all(r, "side work");
        git(r, &["checkout", "-q", "main"]);
        let blob = git(r, &["rev-parse", &format!("{c2}:a.txt")]);
        // Untracked, so it does not move HEAD: the "; rm -rf x" payload must leave it alone.
        write(r, "x", "still here\n");

        let shim = temp_dir_until_exit();
        let log = shim.path.join("spawn.log");
        let pwned = shim.path.join("pwned");
        let record = |name: &str| format!("#!/bin/sh\nprintf '%s\\n' \"{name} $*\" >> \"$EMR_SPAWN_LOG\"\n");
        let forge = "if [ -n \"$EMR_FORGE_JSON\" ]; then cat \"$EMR_FORGE_JSON\"; else echo \"no forge in tests\" >&2; exit 1; fi\n";
        let script = |name: &str, body: String| {
            let path = shim.path.join(name);
            std::fs::write(&path, body).expect("write shim");
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("chmod shim");
        };
        script("git", format!("{}exec '{}' \"$@\"\n", record("git"), common::real_git().display()));
        script("gh", record("gh") + forge);
        script("glab", record("glab") + forge);
        let old = std::env::var_os("PATH").unwrap_or_default();
        let mut dirs = vec![shim.path.clone()];
        dirs.extend(std::env::split_paths(&old));
        // SAFETY: the other tests of this binary wait on this OnceLock before they touch the environment.
        unsafe {
            std::env::set_var("PATH", std::env::join_paths(dirs).expect("join PATH"));
            std::env::set_var("EMR_SPAWN_LOG", &log);
        }
        Fixture { shim, log, pwned, repo, c1, c2, c3, blob, lock: Mutex::new(()) }
    })
}

/// The fixture, the lock that serialises the tests, and a clean log.
fn begin() -> (&'static Fixture, MutexGuard<'static, ()>) {
    let f = fixture();
    let guard = f.lock.lock().unwrap_or_else(|e| e.into_inner());
    let _ = std::fs::remove_file(&f.log);
    // SAFETY: only tests holding the guard touch this variable.
    unsafe { std::env::remove_var("EMR_FORGE_JSON") };
    (f, guard)
}

fn set_forge_json(path: &Path) {
    // SAFETY: the caller holds `begin()`'s guard.
    unsafe { std::env::set_var("EMR_FORGE_JSON", path) };
}

fn log_lines(f: &Fixture) -> Vec<String> {
    std::fs::read_to_string(&f.log).map(|t| t.lines().filter(|l| !l.is_empty()).map(str::to_string).collect()).unwrap_or_default()
}

/// One entry per spawned process: the command and its first non-option argument, e.g. "git rev-parse".
fn spawned(f: &Fixture) -> Vec<String> {
    log_lines(f)
        .iter()
        .map(|line| {
            let tokens: Vec<&str> = line.split(' ').collect();
            let mut i = 1;
            while i < tokens.len() && tokens[i].starts_with('-') {
                i += if tokens[i] == "-c" { 2 } else { 1 };
            }
            format!("{} {}", tokens[0], tokens.get(i).copied().unwrap_or(""))
        })
        .collect()
}

fn spec(repo: &Path, target: Target) -> ChangeSpec {
    ChangeSpec { repo: repo.to_path_buf(), title: None, description: None, target }
}

fn commit_spec(f: &Fixture, rev: &str) -> ChangeSpec {
    spec(&f.repo.path, Target::Commit(rev.to_string()))
}

fn untouched(f: &Fixture) {
    assert!(!f.pwned.exists(), "the payload ran");
    assert_eq!(std::fs::read_to_string(f.repo.path.join("x")).expect("x"), "still here\n");
}

// ---- validate_rev ----

#[test]
fn validate_rev_refuses_what_could_become_an_option_or_a_second_command() {
    for rev in [
        "-x", "--upload-pack=touch /tmp/pwned", "a..b..c", "a...b..c", "a....b", "; rm -rf x", "a b", "a\tb", "a\u{1}b", "a\u{7f}b",
        "..b", "a..", "a...", "a..-b", "",
    ] {
        assert!(validate_rev(rev).is_err(), "{rev:?}");
    }
}

#[test]
fn validate_rev_has_no_complaint_about_the_text_of_ordinary_revisions() {
    for rev in ["HEAD", "main", "479b583", "a..b", "a...b", "HEAD~2", "v1.2.3", "feature/x..main", "$(id)"] {
        assert_eq!(validate_rev(rev), Ok(()), "{rev:?}");
    }
}

// ---- must-pass rule 6: --ref is validated ----

#[test]
fn must_pass_6_ref_validation_rejects_bad_text_before_any_spawn() {
    let (f, _g) = begin();
    let payloads = ["-x".to_string(), format!("--upload-pack=touch {}", f.pwned.display()), "a..b..c".to_string(), "; rm -rf x".to_string()];
    for rev in payloads {
        let target = if rev.contains("..") { Target::Range(rev.clone()) } else { Target::Commit(rev.clone()) };
        resolve(&spec(&f.repo.path, target)).expect_err(&rev);
        assert_eq!(spawned(f), Vec::<String>::new(), "{rev}");
        untouched(f);
    }
}

#[test]
fn must_pass_6_ref_validation_rejects_names_that_are_not_commits_having_spawned_nothing_but_git_rev_parse() {
    let (f, _g) = begin();
    for rev in ["$(id)".to_string(), f.blob.clone(), "no-such-ref".to_string()] {
        resolve(&commit_spec(f, &rev)).expect_err(&rev);
        let calls = spawned(f);
        assert!(!calls.is_empty());
        assert!(calls.iter().all(|c| c == "git rev-parse"), "{rev}: {calls:?}");
        untouched(f);
    }
}

#[test]
fn must_pass_6_ref_validation_rejects_every_payload_as_either_side_of_a_range() {
    let (f, _g) = begin();
    let payloads = ["-x".to_string(), format!("--upload-pack=touch {}", f.pwned.display()), "; rm -rf x".to_string(), "$(id)".to_string(), f.blob.clone(), "no-such-ref".to_string()];
    for payload in payloads {
        for range in [format!("{}..{payload}", f.c1), format!("{payload}...{}", f.c2)] {
            resolve(&spec(&f.repo.path, Target::Range(range.clone()))).expect_err(&range);
        }
    }
    let calls = spawned(f);
    assert!(calls.iter().all(|c| c == "git rev-parse"), "{calls:?}");
    untouched(f);
}

#[test]
fn must_pass_6_ref_validation_rejects_a_range_given_as_a_commit_and_a_commit_given_as_a_range() {
    let (f, _g) = begin();
    resolve(&commit_spec(f, &format!("{}..{}", f.c1, f.c2))).expect_err("range as commit");
    resolve(&spec(&f.repo.path, Target::Range(f.c2.clone()))).expect_err("commit as range");
    assert!(spawned(f).is_empty());
}

#[test]
fn must_pass_6_ref_validation_rejects_a_directory_that_is_not_a_repository() {
    let (f, _g) = begin();
    let elsewhere = temp_dir();
    resolve(&spec(&elsewhere.path, Target::Commit("HEAD".into()))).expect_err("not a repository");
    resolve(&spec(&f.shim.path.join("missing"), Target::Commit("HEAD".into()))).expect_err("missing");
}

// ---- accepted revisions ----

#[test]
fn resolves_one_commit_against_its_parent() {
    let (f, _g) = begin();
    let c = resolve(&commit_spec(f, &f.c2)).expect("resolve");
    assert_eq!((c.repo_root.as_str(), c.base.as_str(), c.head.as_str()), (f.repo.path.to_str().expect("utf8"), f.c1.as_str(), f.c2.as_str()));
    assert_eq!((c.title.as_str(), c.description.as_str(), c.pr, c.forge), ("second", "Body text.", None, None));
    assert_eq!(c.commits.len(), 1);
    assert_eq!((c.commits[0].sha.as_str(), c.commits[0].subject.as_str(), c.commits[0].body.as_str()), (f.c2.as_str(), "second", "Body text."));
    let key = &c.repo_key;
    assert!(key.len() > 9 && key.as_bytes()[key.len() - 9] == b'-' && key[key.len() - 8..].bytes().all(|b| b.is_ascii_hexdigit()), "{key}");
    assert!(c.label.ends_with(&format!(" {}", &f.c2[..7])));
    assert!(spawned(f).contains(&"git rev-parse".to_string()));
}

#[test]
fn accepts_a_short_id_and_a_relative_name_and_returns_full_ids() {
    let (f, _g) = begin();
    assert_eq!(resolve(&commit_spec(f, &f.c2[..8])).expect("short").head, f.c2);
    let root = resolve(&commit_spec(f, "main~1")).expect("relative");
    assert_eq!((root.head.as_str(), root.base.as_str()), (f.c1.as_str(), EMPTY_TREE));
    assert_eq!(root.commits.iter().map(|c| c.sha.as_str()).collect::<Vec<_>>(), [f.c1.as_str()]);
}

#[test]
fn a_dot_dot_b_diffs_a_to_b() {
    let (f, _g) = begin();
    let c = resolve(&spec(&f.repo.path, Target::Range(format!("{}..{}", f.c1, f.c2)))).expect("range");
    assert_eq!((c.base.as_str(), c.head.as_str()), (f.c1.as_str(), f.c2.as_str()));
    assert_eq!(c.commits.iter().map(|x| x.subject.as_str()).collect::<Vec<_>>(), ["second"]);
    assert!(c.label.ends_with(&format!(" {}..{}", &f.c1[..7], &f.c2[..7])));
    let named = resolve(&spec(&f.repo.path, Target::Range("main..side".into()))).expect("names");
    assert_eq!((named.base.as_str(), named.head.as_str()), (f.c2.as_str(), f.c3.as_str()));
}

#[test]
fn a_three_dot_b_diffs_the_merge_base_to_b() {
    let (f, _g) = begin();
    let c = resolve(&spec(&f.repo.path, Target::Range("main...side".into()))).expect("range");
    assert_eq!((c.base.as_str(), c.head.as_str(), c.title.as_str()), (f.c1.as_str(), f.c3.as_str(), "side work"));
    assert_eq!(c.commits.iter().map(|x| x.sha.as_str()).collect::<Vec<_>>(), [f.c3.as_str()]);
}

#[test]
fn the_given_title_and_description_win() {
    let (f, _g) = begin();
    let mut s = commit_spec(f, &f.c2);
    s.title = Some("My title".into());
    s.description = Some("My words".into());
    let c = resolve(&s).expect("resolve");
    assert_eq!((c.title.as_str(), c.description.as_str()), ("My title", "My words"));
    s.title = Some("   ".into());
    assert_eq!(resolve(&s).expect("blank title").title, "second", "a blank title does not override");
}

#[test]
fn gives_the_same_repository_key_from_a_subdirectory() {
    let (f, _g) = begin();
    write(&f.repo.path, "sub/dir/keep.txt", "untracked\n");
    let from_sub = resolve(&spec(&f.repo.path.join("sub/dir"), Target::Commit(f.c2.clone()))).expect("sub");
    let from_root = resolve(&commit_spec(f, &f.c2)).expect("root");
    assert_eq!(from_sub.repo_root, f.repo.path.to_str().expect("utf8"));
    assert_eq!(from_sub.repo_key, from_root.repo_key);
}

// ---- PR numbers ----

#[test]
fn pr_numbers_that_are_not_1_to_9_digits_are_refused_before_any_spawn() {
    let (f, _g) = begin();
    for pr in ["12a", "-1", "12;id", "", "1 2", "1234567890", "$(id)", "+7", "٣"] {
        assert!(validate_pr(pr).is_err(), "{pr:?}");
        resolve(&spec(&f.repo.path, Target::Pr(pr.to_string()))).expect_err(pr);
        assert!(spawned(f).is_empty(), "{pr:?}");
    }
    assert_eq!(validate_pr("12"), Ok(12));
    assert_eq!(validate_pr("123456789"), Ok(123_456_789));
}

#[test]
fn a_pr_needs_an_origin_remote_on_a_known_forge() {
    let (f, _g) = begin();
    let bare = make_repo();
    write(&bare.path, "f.txt", "f\n");
    commit_all(&bare.path, "only");
    resolve(&spec(&bare.path, Target::Pr("3".into()))).expect_err("no origin");
    git(&bare.path, &["remote", "add", "origin", "https://example.invalid/acme/widget.git"]);
    resolve(&spec(&bare.path, Target::Pr("3".into()))).expect_err("unknown forge");
    assert!(!spawned(f).iter().any(|c| c.starts_with("gh") || c.starts_with("glab") || c == "git fetch"));
}

fn local_with_objects(f: &Fixture, origin: &str) -> Temp {
    let local = make_repo();
    git(&local.path, &["fetch", "-q", f.repo.path.to_str().expect("utf8"), "main:refs/keep/main", "side:refs/keep/side"]);
    git(&local.path, &["remote", "add", "origin", origin]);
    local
}

#[test]
fn reads_a_github_pr_through_gh_with_owner_name_and_uses_the_merge_base_with_no_fetch_when_the_commits_are_here() {
    let (f, _g) = begin();
    let local = local_with_objects(f, "git@github.com:acme/widget.git");
    let json = f.shim.path.join("pr.json");
    std::fs::write(&json, serde_json::json!({ "title": "Add side", "body": "PR body", "baseRefOid": f.c2, "headRefOid": f.c3 }).to_string()).expect("json");
    set_forge_json(&json);

    let c = resolve(&spec(&local.path, Target::Pr("7".into()))).expect("pr");
    assert_eq!((c.base.as_str(), c.head.as_str(), c.pr, c.forge), (f.c1.as_str(), f.c3.as_str(), Some(7), Some(Forge::Github)));
    assert_eq!((c.title.as_str(), c.description.as_str()), ("Add side", "PR body"));
    assert!(c.label.ends_with(" #7"));
    assert_eq!(c.commits.iter().map(|x| x.sha.as_str()).collect::<Vec<_>>(), [f.c3.as_str()]);
    assert!(log_lines(f).contains(&"gh pr view 7 -R acme/widget --json title,body,baseRefOid,headRefOid".to_string()), "{:?}", log_lines(f));
    assert!(!spawned(f).contains(&"git fetch".to_string()));

    let mut titled = spec(&local.path, Target::Pr("7".into()));
    titled.title = Some("Mine".into());
    let t = resolve(&titled).expect("titled");
    assert_eq!((t.title.as_str(), t.description.as_str()), ("Mine", "PR body"));
}

#[test]
fn reads_a_gitlab_mr_through_glab() {
    let (f, _g) = begin();
    let local = local_with_objects(f, "https://gitlab.com/group/sub/widget.git");
    let json = f.shim.path.join("mr.json");
    let body = serde_json::json!({ "title": "MR title", "description": "MR body", "sha": f.c3, "diff_refs": { "base_sha": f.c1, "head_sha": f.c3, "start_sha": f.c2 } });
    std::fs::write(&json, body.to_string()).expect("json");
    set_forge_json(&json);

    let c = resolve(&spec(&local.path, Target::Pr("4".into()))).expect("mr");
    assert_eq!((c.base.as_str(), c.head.as_str(), c.pr, c.forge), (f.c1.as_str(), f.c3.as_str(), Some(4), Some(Forge::Gitlab)));
    assert_eq!((c.title.as_str(), c.description.as_str()), ("MR title", "MR body"));
    assert!(log_lines(f).contains(&"glab mr view 4 -R group/sub/widget -F json".to_string()), "{:?}", log_lines(f));
}

#[test]
fn fetches_missing_commits_as_objects_only_no_new_refs_no_fetch_head() {
    let (f, _g) = begin();
    let parent = temp_dir();
    let clone = parent.path.join("clone");
    // The origin serves any object by id, the way a forge does for the commits of a PR.
    git(&f.repo.path, &["config", "uploadpack.allowAnySHA1InWant", "true"]);
    git(&parent.path, &["clone", "-q", "--no-local", "--single-branch", "--branch", "main", f.repo.path.to_str().expect("utf8"), clone.to_str().expect("utf8")]);
    // The forge URL is what the code sees; git itself is sent to the local repository.
    git(&clone, &["config", "remote.origin.url", "https://github.com/acme/widget.git"]);
    git(&clone, &["config", &format!("url.{}.insteadOf", f.repo.path.display()), "https://github.com/acme/widget.git"]);
    let refs_before = git(&clone, &["for-each-ref"]);
    assert!(common::try_git(&clone, &["cat-file", "-e", &format!("{}^{{commit}}", f.c3)]).is_err(), "the clone starts without the side commit");

    let json = f.shim.path.join("pr-fetch.json");
    std::fs::write(&json, serde_json::json!({ "title": "Add side", "body": "", "baseRefOid": f.c2, "headRefOid": f.c3 }).to_string()).expect("json");
    set_forge_json(&json);
    let c = resolve(&spec(&clone, Target::Pr("7".into()))).expect("pr with fetch");

    assert_eq!((c.base.as_str(), c.head.as_str(), c.pr), (f.c1.as_str(), f.c3.as_str(), Some(7)));
    assert!(spawned(f).contains(&"git fetch".to_string()));
    assert_eq!(git(&clone, &["for-each-ref"]), refs_before);
    assert!(!clone.join(".git/FETCH_HEAD").exists());
    assert_eq!(git(&clone, &["status", "--porcelain"]), "");
}

#[test]
fn reports_a_failing_forge_cli_as_a_change_error() {
    let (f, _g) = begin();
    let local = local_with_objects(f, "https://github.com/acme/widget.git");
    let err = resolve(&spec(&local.path, Target::Pr("7".into()))).expect_err("forge fails");
    assert!(err.message().contains("no forge in tests"), "{err}");
}

// ---- parse_origin ----

fn origin(forge: Forge, repo_arg: &str) -> Option<Origin> {
    Some(Origin { forge, repo_arg: repo_arg.to_string() })
}

#[test]
fn parse_origin_reads_github_and_gitlab_urls_in_every_form() {
    let cases = [
        ("https://github.com/acme/widget.git", origin(Forge::Github, "acme/widget")),
        ("https://github.com/acme/widget", origin(Forge::Github, "acme/widget")),
        ("git@github.com:acme/widget.git", origin(Forge::Github, "acme/widget")),
        ("ssh://git@github.com/acme/widget.git", origin(Forge::Github, "acme/widget")),
        ("ssh://git@github.com:22/acme/widget.git", origin(Forge::Github, "acme/widget")),
        ("https://user:secret@github.com/acme/widget.git", origin(Forge::Github, "acme/widget")),
        ("https://github.example.com/acme/widget.git", origin(Forge::Github, "github.example.com/acme/widget")),
        ("git@gitlab.com:group/sub/widget.git", origin(Forge::Gitlab, "group/sub/widget")),
        ("https://gitlab.example.com/group/widget.git", origin(Forge::Gitlab, "https://gitlab.example.com/group/widget")),
        ("https://GitHub.com/acme/widget/", origin(Forge::Github, "acme/widget")),
    ];
    for (url, expected) in cases {
        assert_eq!(parse_origin(url), expected, "{url}");
    }
}

#[test]
fn parse_origin_refuses_everything_else() {
    for url in [
        "/srv/git/widget.git", "file:///srv/git/widget.git", "https://example.com/acme/widget.git", "https://github.com/acme",
        "https://github.com/acme/widget/extra", "git@github.com:-R/widget.git", "git@github.com:acme/wid get.git",
        "https://github.com/acme/$(id).git", "",
    ] {
        assert_eq!(parse_origin(url), None, "{url:?}");
    }
}

#[test]
fn resolved_changes_serialize_for_the_session_file() {
    let (f, _g) = begin();
    let c: ResolvedChange = resolve(&commit_spec(f, &f.c2)).expect("resolve");
    let value = serde_json::to_value(&c).expect("value");
    assert_eq!(value["repoRoot"], f.repo.path.to_str().expect("utf8"));
    assert_eq!(value["pr"], serde_json::Value::Null);
}
