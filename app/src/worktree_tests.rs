//! New worktrees: the name rules, the folder, the lists, what a form comes to and the argv it would run (pure, on the scene fixture's facts); and the real thing
//! against throwaway repositories under the test's own scratch folder (real `git`, never a repository of the person's, and never a path outside the scratch folder).

use super::*;
use crate::tmp::Tmp;
use crate::worktree_scene::{HOME, ROOT};
use std::path::{Path, PathBuf};
use std::process::Command;

// ---- pure ----------------------------------------------------------------------------------------------------------------------------

fn fixture() -> Facts {
    crate::worktree_scene::inspect("/work/rundr", ROOT, HOME).unwrap()
}

fn new_branch<'a>(name: &'a str, base: &'a str) -> Form<'a> {
    Form { mode: Mode::NewBranch, name, base, existing: None }
}

fn existing(branch: Option<&str>) -> Form<'_> {
    Form { mode: Mode::Existing, name: "", base: HEAD, existing: branch }
}

#[test]
fn names_that_break_one_of_gits_rules_say_which() {
    use NameProblem::*;
    let table: &[(&str, Result<(), NameProblem>)] = &[
        ("feature/login", Ok(())),
        ("fix_it-2.0", Ok(())),
        ("release/0.9", Ok(())),
        ("\u{e9}t\u{e9}", Ok(())),
        ("@", Ok(())),
        ("", Err(Empty)),
        ("my feature", Err(Space)),
        ("tab\there", Err(Control)),
        ("a~b", Err(Char('~'))),
        ("a^b", Err(Char('^'))),
        ("a:b", Err(Char(':'))),
        ("a?b", Err(Char('?'))),
        ("a*b", Err(Char('*'))),
        ("a[b", Err(Char('['))),
        ("a\\b", Err(Char('\\'))),
        ("a..b", Err(DoubleDot)),
        ("a@{b", Err(AtBrace)),
        ("-x", Err(LeadingDash)),
        ("/a", Err(SlashEdge)),
        ("a/", Err(SlashEdge)),
        ("a//b", Err(DoubleSlash)),
        ("a.", Err(TrailingDot)),
        ("a.lock", Err(Lock)),
        ("a/b.lock/c", Err(Lock)),
        (".a", Err(ComponentDot)),
        ("a/.b", Err(ComponentDot)),
        ("HEAD", Err(Head)),
    ];
    for (name, want) in table {
        assert_eq!(&check_name(name), want, "{name:?}");
    }
    // Each rule is said in words that name it.
    assert_eq!(NameProblem::Space.words(), "A branch name can\u{2019}t contain spaces");
    assert!(NameProblem::Char('~').words().contains('~'));
    assert!(NameProblem::DoubleDot.words().contains(".."));
    assert!(NameProblem::LeadingDash.words().contains("start with"));
    assert!(NameProblem::Lock.words().contains(".lock"));
}

/// The port's answers are git's: for every name of a table, `git branch` takes it exactly when `check_name` does.
#[test]
fn the_rules_agree_with_git() {
    let tmp = Tmp::new("worktree-names");
    let repo = tmp.join("r");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "one"]);
    let names = [
        "a/b", "-x", "@", "HEAD", "a b", "a..b", "a.lock", "a/.b", "a/b.lock/c", "@{x", "a@{x", "a/", "/a", "a//b", "a.", "\u{e9}", "a~b", "a^b", "a:b", "a?b", "a*b", "a[b", "a\\b",
        "feature/ok-1_2.3", ".a", "a.b", "tab\there", "x/y/z", "trailing.", "dot.lock/x", "a/b/",
    ];
    for name in names {
        let taken = Command::new("git").arg("-C").arg(&repo).args(["branch", "--no-track", "--", name, "HEAD"]).output().unwrap().status.success();
        assert_eq!(check_name(name).is_ok(), taken, "{name:?}: git {}, check_name says {:?}", if taken { "takes it" } else { "refuses it" }, check_name(name));
    }
}

#[test]
fn a_branch_is_a_folder_name_herdr_apps_way() {
    for (branch, want) in [
        ("feature/login", "feature-login"),
        ("fix/a b", "fix-a-b"),
        ("release/0.9", "release-0.9"),
        ("UPPER_case.1", "UPPER_case.1"),
        ("a//b", "a-b"),
        ("--x--", "x"),
        ("\u{e9}", ""),
        ("feat/\u{e9}t\u{e9}/x", "feat-t-x"),
    ] {
        assert_eq!(slug(branch), want, "{branch:?}");
    }
}

#[test]
fn paths_are_compared_by_whole_parts() {
    assert!(inside("/a/b/c", "/a/b"));
    assert!(inside("/a/b", "/a/b"));
    assert!(inside("/a/b/c", "/a/b/"));
    assert!(!inside("/a/bc", "/a/b"), "a folder that only starts with the same letters is not inside");
    assert!(!inside("/a", "/a/b"));
    assert!(!inside("/a/b", ""), "no folder is inside nothing");
    assert_eq!(tilde("/home/dev/x/y", "/home/dev"), "~/x/y");
    assert_eq!(tilde("/home/devil/x", "/home/dev"), "/home/devil/x");
    assert_eq!(tilde("/home/dev", "/home/dev/"), "~");
    assert_eq!(leaf("/a/b/"), "b");
    assert_eq!(remote_local("origin/feature/x"), "feature/x");
}

#[test]
fn the_folder_follows_herdr_apps_convention() {
    let mut facts = fixture();
    assert_eq!(facts.folder_of("feature/login"), "/home/dev/.herdr/worktrees/rundr/feature-login");
    facts.root = "/srv/wt/".into();
    facts.name = "my repo".into();
    assert_eq!(facts.folder_of("fix/a b"), "/srv/wt/my repo/fix-a-b");
}

#[test]
fn checkouts_and_branches_are_read_from_gits_listings() {
    let list = "worktree /work/rundr\nHEAD 9fceb02aaa\nbranch refs/heads/main\n\nworktree /work/rundr-wt\nHEAD 4c1a7d9bbb\nbranch refs/heads/fix/x\n\nworktree /work/loose\nHEAD abc\ndetached\n\nworktree /srv/r.git\nbare\n";
    assert_eq!(
        parse_checkouts(list),
        [
            Checkout { path: "/work/rundr".into(), branch: Some("main".into()), bare: false },
            Checkout { path: "/work/rundr-wt".into(), branch: Some("fix/x".into()), bare: false },
            Checkout { path: "/work/loose".into(), branch: None, bare: false },
            Checkout { path: "/srv/r.git".into(), branch: None, bare: true },
        ]
    );
    let refs = "refs/heads/main\te71d0c4\nrefs/heads/feature/a\t2ab9f60\nrefs/remotes/origin/HEAD\te71d0c4\nrefs/remotes/origin/main\te71d0c4\nrefs/remotes/up/stream/x\tc5f2d83\nrefs/tags/v1\t111\n";
    let (locals, remotes) = parse_refs(refs);
    assert_eq!(locals.iter().map(|b| b.name.as_str()).collect::<Vec<_>>(), ["main", "feature/a"]);
    assert_eq!(remotes.iter().map(|b| b.name.as_str()).collect::<Vec<_>>(), ["origin/main", "up/stream/x"], "a remote's HEAD is not a branch, and a tag is not either");
}

#[test]
fn the_default_branch_is_what_origin_says_else_main_or_master() {
    let b = |names: &[&str]| names.iter().map(|n| Branch { name: (*n).into(), short: "abc".into() }).collect::<Vec<_>>();
    // origin/HEAD names a branch that exists here too: the local one.
    assert_eq!(default_branch(Some("origin/trunk"), &b(&["trunk", "x"]), &b(&["origin/trunk"])).as_deref(), Some("trunk"));
    // Only on the remote: the remote's.
    assert_eq!(default_branch(Some("origin/trunk"), &b(&["x"]), &b(&["origin/trunk"])).as_deref(), Some("origin/trunk"));
    // No origin/HEAD: main, else master, else none.
    assert_eq!(default_branch(None, &b(&["x", "master", "main"]), &[]).as_deref(), Some("main"));
    assert_eq!(default_branch(None, &b(&["x", "master"]), &[]).as_deref(), Some("master"));
    assert_eq!(default_branch(None, &b(&["x"]), &[]), None);
    // origin/HEAD pointing at a branch that is gone says nothing.
    assert_eq!(default_branch(Some("origin/gone"), &b(&["x"]), &b(&["origin/x"])), None);
}

#[test]
fn a_new_branch_can_start_from_the_current_commit_the_default_branch_the_locals_then_the_remotes() {
    let facts = fixture();
    let rows = facts.base_choices();
    let ids: Vec<&str> = rows.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(
        ids,
        ["HEAD", "main", "explain-mr", "fix/term-reflow", "feature/palette-recents", "release/0.9", "origin/main", "origin/feature/sidebar-groups", "origin/release/0.9", "origin/fix/osc-title"],
        "the checkout's own branch is the first row, not listed twice"
    );
    assert_eq!(rows[0].label, "Current branch (design-system-kit)");
    assert_eq!(rows[1].detail, "Default branch");
    // A detached head is offered as the commit it is at.
    let mut detached = fixture();
    detached.branch = None;
    assert_eq!(detached.base_choices()[0].label, "Current commit (9fceb02)");
    assert!(detached.base_choices().iter().any(|c| c.id == "design-system-kit"), "the branch it left is an ordinary one now");
    // A default branch that is only on the remote is listed once, up front.
    let mut remote_default = fixture();
    remote_default.default_branch = Some("origin/main".into());
    remote_default.locals.retain(|b| b.name != "main");
    let ids: Vec<String> = remote_default.base_choices().into_iter().map(|c| c.id).collect();
    assert_eq!(ids[1], "origin/main");
    assert_eq!(ids.iter().filter(|i| *i == "origin/main").count(), 1);
}

#[test]
fn an_existing_branch_is_one_no_other_checkout_has_and_those_that_are_taken_say_where() {
    let facts = fixture();
    let rows = facts.existing_choices();
    let free: Vec<&str> = rows.iter().filter(|c| c.disabled.is_none()).map(|c| c.id.as_str()).collect();
    assert_eq!(free, ["main", "feature/palette-recents", "release/0.9", "origin/feature/sidebar-groups", "origin/fix/osc-title"], "a remote branch that has a local one is not offered twice");
    let busy: Vec<(&str, &str)> = rows.iter().filter_map(|c| Some((c.id.as_str(), c.disabled.as_deref()?))).collect();
    assert_eq!(busy, [("design-system-kit", "Checked out in rundr"), ("explain-mr", "Checked out in explain-mr"), ("fix/term-reflow", "Checked out in fix-term-reflow")]);
    assert!(rows.iter().position(|c| c.disabled.is_some()).unwrap() > rows.iter().rposition(|c| c.disabled.is_none()).unwrap(), "the ones that are off are last");
    // The checkout that is dirty says so where it is the one in the way.
    let mut dirty = fixture();
    dirty.dirty = true;
    let own = dirty.existing_choices().into_iter().find(|c| c.id == "design-system-kit").unwrap();
    assert_eq!(own.disabled.as_deref(), Some("Checked out in rundr, which has uncommitted changes"));
    let other = dirty.existing_choices().into_iter().find(|c| c.id == "explain-mr").unwrap();
    assert_eq!(other.disabled.as_deref(), Some("Checked out in explain-mr"), "only this checkout's changes are known");
}

#[test]
fn a_new_branch_form_comes_to_a_plan_or_says_why_not() {
    let facts = fixture();
    let v = evaluate(&facts, &new_branch("feature/login", HEAD));
    assert_eq!(v.plan, Some(Plan { top: "/work/rundr".into(), path: "/home/dev/.herdr/worktrees/rundr/feature-login".into(), kind: Kind::New { branch: "feature/login".into(), base: "HEAD".into() } }));
    assert_eq!((v.reason, v.branch, v.place, v.note), (None, None, None, None));
    assert_eq!(v.folder.as_deref(), Some("/home/dev/.herdr/worktrees/rundr/feature-login"));
    // The name is trimmed, as a name pasted with a space at its end would otherwise never be valid.
    assert_eq!(evaluate(&facts, &new_branch("  feature/login \n", "main")).plan.unwrap().kind, Kind::New { branch: "feature/login".into(), base: "main".into() });
    // Nothing typed: no complaint about the name, but the button says what it waits for.
    for empty in ["", "   "] {
        let v = evaluate(&facts, &new_branch(empty, HEAD));
        assert_eq!((v.plan, v.branch, v.folder, v.reason.as_deref()), (None, None, None, Some("Enter a branch name")), "{empty:?}");
    }
    // A name git refuses: the rule, under the field and as the button's reason.
    let v = evaluate(&facts, &new_branch("my feature", HEAD));
    assert_eq!((v.plan.is_none(), v.branch.as_deref(), v.reason.as_deref()), (true, Some("A branch name can\u{2019}t contain spaces"), Some("A branch name can\u{2019}t contain spaces")));
    // A branch that exists already.
    let v = evaluate(&facts, &new_branch("main", HEAD));
    assert!(v.plan.is_none() && v.branch.as_deref().unwrap().contains("\u{201c}main\u{201d} already exists"), "{v:?}");
    // A base that is gone since the list was read.
    let v = evaluate(&facts, &new_branch("feature/login", "origin/gone"));
    assert!(v.plan.is_none() && v.branch.as_deref().unwrap().contains("no longer in this repository"), "{v:?}");
    // A name with nothing a folder can be called after.
    let v = evaluate(&facts, &new_branch("\u{e9}", HEAD));
    assert!(v.plan.is_none() && v.branch.as_deref().unwrap().contains("no name"), "{v:?}");
}

#[test]
fn an_existing_branch_form_comes_to_a_plan_or_says_why_not() {
    let facts = fixture();
    assert_eq!(evaluate(&facts, &existing(None)).reason.as_deref(), Some("Choose a branch"));
    let v = evaluate(&facts, &existing(Some("release/0.9")));
    assert_eq!(v.plan.unwrap(), Plan { top: "/work/rundr".into(), path: "/home/dev/.herdr/worktrees/rundr/release-0.9".into(), kind: Kind::Existing { branch: "release/0.9".into() } });
    // One that exists only on the remote gets a local branch that tracks it.
    let v = evaluate(&facts, &existing(Some("origin/fix/osc-title")));
    assert_eq!(v.plan.unwrap().kind, Kind::Track { branch: "fix/osc-title".into(), remote: "origin/fix/osc-title".into() });
    // Checked out in another worktree, or in this checkout: refused with where.
    for (branch, why) in [("explain-mr", "Checked out in explain-mr"), ("design-system-kit", "Checked out in rundr")] {
        let v = evaluate(&facts, &existing(Some(branch)));
        assert_eq!((v.plan.is_none(), v.branch.as_deref(), v.reason.as_deref()), (true, Some(why), Some(why)), "{branch}");
    }
    // A branch the list does not have.
    assert!(evaluate(&facts, &existing(Some("nope"))).branch.unwrap().contains("no longer in this repository"));
}

#[test]
fn a_folder_that_is_taken_or_inside_the_repository_is_refused_with_the_reason() {
    let facts = fixture();
    // Something is in it already.
    let v = evaluate(&facts, &new_branch("feature/palette", HEAD));
    assert_eq!((v.plan.is_none(), v.place.as_deref(), v.reason.as_deref()), (true, Some("This folder already exists and is not empty"), Some("This folder already exists and is not empty")));
    assert_eq!(v.folder.as_deref(), Some("/home/dev/.herdr/worktrees/rundr/feature-palette"), "the folder is still shown");
    // Another checkout is at it.
    let mut there = fixture();
    there.checkouts.push(Checkout { path: "/home/dev/.herdr/worktrees/rundr/feature-login".into(), branch: Some("other".into()), bare: false });
    assert_eq!(evaluate(&there, &new_branch("feature/login", HEAD)).place.as_deref(), Some("A worktree is already in this folder"));
    // The folder for new worktrees is inside the repository's own working tree: git allows it, the status of that checkout would not be clean.
    let mut inside = fixture();
    inside.root = "/work/rundr/.worktrees".into();
    let v = evaluate(&inside, &new_branch("feature/login", HEAD));
    assert_eq!(v.place.as_deref(), Some("This folder is inside the checkout at /work/rundr: its files would show up in that checkout\u{2019}s status"));
    assert!(v.plan.is_none());
    // Inside another checkout of the repository counts the same.
    let mut other = fixture();
    other.root = "/home/dev/.herdr/worktrees/rundr/explain-mr/sub".into();
    other.name = "x".into();
    assert!(evaluate(&other, &new_branch("a", HEAD)).place.unwrap().contains("inside the checkout at ~/.herdr/worktrees/rundr/explain-mr"));
    // A bare repository's own folder is not a checkout.
    let mut bare = fixture();
    bare.checkouts.push(Checkout { path: "/home/dev/.herdr/worktrees".into(), branch: None, bare: true });
    assert!(evaluate(&bare, &new_branch("feature/login", HEAD)).plan.is_some());
}

#[test]
fn a_dirty_checkout_is_said_to_stay_as_it_is_whatever_is_typed() {
    let mut facts = fixture();
    facts.dirty = true;
    let said = |form: Form| evaluate(&facts, &form).note;
    assert_eq!(said(new_branch("feature/login", HEAD)).as_deref(), Some("Uncommitted changes in this checkout stay here; the new worktree starts from design-system-kit"));
    assert_eq!(said(new_branch("feature/login", "origin/main")).as_deref(), Some("Uncommitted changes in this checkout stay here; the new worktree starts from origin/main"));
    assert_eq!(said(new_branch("", HEAD)).as_deref(), Some("Uncommitted changes in this checkout stay here; the new worktree starts from design-system-kit"), "from the first, not once the form is valid");
    assert_eq!(said(existing(None)).as_deref(), Some("Uncommitted changes in this checkout stay here"));
    assert!(said(existing(Some("release/0.9"))).unwrap().ends_with("starts from release/0.9"));
    // A detached head is told by its commit.
    facts.branch = None;
    assert!(evaluate(&facts, &new_branch("x", HEAD)).note.unwrap().ends_with("starts from 9fceb02"));
    // A clean checkout says nothing.
    assert_eq!(evaluate(&fixture(), &new_branch("feature/login", HEAD)).note, None);
    // It is a note, not a refusal: the button is on.
    assert!(evaluate(&facts, &new_branch("x", HEAD)).plan.is_some());
}

#[test]
fn the_argv_is_one_argument_each_never_a_shell_line_and_never_removes_or_forces() {
    let spaced = "/home/my user/.herdr/worktrees/my repo/feature-login";
    let plan = |kind| Plan { top: "/work/my repo".into(), path: spaced.into(), kind };
    let prefix = ["-c", "core.fsmonitor=false", "-c", "protocol.ext.allow=never", "-C", "/work/my repo", "worktree", "add"];
    let with = |rest: &[&str]| prefix.iter().chain(rest).map(|s| (*s).to_owned()).collect::<Vec<String>>();
    let new = plan(Kind::New { branch: "feature/login".into(), base: "origin/main".into() });
    assert_eq!(new.argv(), with(&["-b", "feature/login", "--", spaced, "origin/main"]), "a folder with spaces in it is one argument");
    let old = plan(Kind::Existing { branch: "release/0.9".into() });
    assert_eq!(old.argv(), with(&["--", spaced, "release/0.9"]));
    let track = plan(Kind::Track { branch: "fix/x".into(), remote: "origin/fix/x".into() });
    assert_eq!(track.argv(), with(&["--track", "-b", "fix/x", "--", spaced, "origin/fix/x"]));
    // Nothing that deletes, forces or moves the person's checkout is ever in one.
    for p in [&new, &old, &track] {
        for forbidden in ["-f", "--force", "remove", "prune", "-d", "-D", "--delete", "checkout", "reset", "clean", "stash", "restore", "switch"] {
            assert!(!p.argv().iter().any(|a| a == forbidden), "{forbidden} in {:?}", p.argv());
        }
    }
    // The options end before the folder, so a branch named like an option is still a name.
    let odd = plan(Kind::Existing { branch: "-odd".into() });
    let argv = odd.argv();
    assert!(argv.iter().position(|a| a == "--").unwrap() < argv.iter().position(|a| a == "-odd").unwrap());
}

#[test]
fn a_refusal_says_what_the_folder_is() {
    assert_eq!(Refusal::NotARepository.words("/home/dev/scratch", "/home/dev"), "~/scratch is not in a git repository, so there is nothing to make a worktree of.");
    assert!(Refusal::Bare.words("/srv/r.git", "/home/dev").contains("bare repository"));
    assert!(Refusal::NoCommits.words("/x", "/y").contains("no commits yet"));
    assert_eq!(Refusal::Git("fatal: unsafe repository".into()).words("/x", "/y"), "fatal: unsafe repository");
    assert_eq!(first_lines("a\n\n  b  \nc\nd", 3), "a\n  b\nc");
}

// ---- the real thing ------------------------------------------------------------------------------------------------------------------

/// Runs git in `dir` as the test's person (a name and no signing), and what it printed.
fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git").args(["-c", "user.name=Test", "-c", "user.email=test@example.com", "-c", "commit.gpgsign=false", "-c", "protocol.file.allow=always"]).arg("-C").arg(dir).args(args).output().unwrap();
    assert!(out.status.success(), "git {args:?} in {dir:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// A repository, `my repo` (a folder with a space in its name), cloned from a bare `origin.git`, with two commits on `main`, a local branch `old` at the first, a
/// branch `remote-only` that exists only on the remote, and a folder `worktrees` for the new worktrees to go to.
struct Repo {
    _tmp: Tmp,
    main: PathBuf,
    wt: PathBuf,
}

impl Repo {
    fn new(tag: &str) -> Repo {
        let tmp = Tmp::new(&format!("worktree-{tag}"));
        // The folder as git spells it (a link in the temp folder's path is resolved).
        let root = std::fs::canonicalize(tmp.path()).unwrap();
        let (origin, main, wt) = (root.join("origin.git"), root.join("my repo"), root.join("worktrees"));
        git(&root, &["init", "-q", "--bare", "-b", "main", origin.to_str().unwrap()]);
        git(&root, &["clone", "-q", origin.to_str().unwrap(), main.to_str().unwrap()]);
        std::fs::write(main.join("a.txt"), "one\n").unwrap();
        git(&main, &["add", "."]);
        git(&main, &["commit", "-q", "-m", "one"]);
        git(&main, &["branch", "old"]);
        std::fs::write(main.join("a.txt"), "two\n").unwrap();
        git(&main, &["commit", "-q", "-am", "two"]);
        git(&main, &["push", "-q", "origin", "main", "main:remote-only"]);
        git(&main, &["remote", "set-head", "origin", "main"]);
        std::fs::create_dir_all(&wt).unwrap();
        Repo { _tmp: tmp, main, wt }
    }

    fn facts(&self) -> Facts {
        inspect(self.main.to_str().unwrap(), self.wt.to_str().unwrap(), "/nowhere").expect("a repository")
    }

    /// Makes what the form says: its verdict must have a plan.
    fn make(&self, form: &Form) -> Plan {
        let verdict = evaluate(&self.facts(), form);
        let plan = verdict.plan.unwrap_or_else(|| panic!("no plan: {:?}", verdict.reason));
        add(&plan).unwrap_or_else(|e| panic!("{e:?}"));
        plan
    }

    /// What the checkout looks like: its status, its head and its branches, and the bytes of its files.
    fn state(&self) -> (String, String, String, String, String) {
        let read = |f: &str| std::fs::read_to_string(self.main.join(f)).unwrap_or_default();
        (git(&self.main, &["status", "--porcelain"]), git(&self.main, &["rev-parse", "HEAD"]), git(&self.main, &["branch", "--list", "--format=%(refname)"]), read("a.txt"), read("scratch.txt"))
    }
}

#[test]
fn the_form_lists_what_git_says_about_the_repository() {
    let r = Repo::new("facts");
    let f = r.facts();
    assert_eq!((f.top.as_str(), f.name.as_str(), f.branch.as_deref(), f.dirty, f.default_branch.as_deref()), (r.main.to_str().unwrap(), "my repo", Some("main"), false, Some("main")));
    assert_eq!(f.head.len(), 7);
    assert!(git(&r.main, &["rev-parse", "HEAD"]).starts_with(&f.head));
    let names = |bs: &[Branch]| bs.iter().map(|b| b.name.clone()).collect::<std::collections::BTreeSet<_>>();
    assert_eq!(names(&f.locals), ["main", "old"].map(str::to_owned).into());
    assert_eq!(names(&f.remotes), ["origin/main", "origin/remote-only"].map(str::to_owned).into(), "the remote's HEAD is not listed");
    assert_eq!(f.checkouts, [Checkout { path: r.main.to_string_lossy().into_owned(), branch: Some("main".into()), bare: false }]);
    assert!(f.taken.is_empty());
    // From a folder inside the checkout it is the same repository.
    std::fs::create_dir_all(r.main.join("src/deep")).unwrap();
    let from_inside = inspect(r.main.join("src/deep").to_str().unwrap(), r.wt.to_str().unwrap(), "/nowhere").unwrap();
    assert_eq!((from_inside.top, from_inside.name), (f.top, f.name));
}

#[test]
fn a_new_branch_is_made_from_the_current_commit_and_the_checkout_is_not_touched() {
    let r = Repo::new("new");
    // Work that is not committed: a changed file and a new one.
    std::fs::write(r.main.join("a.txt"), "two\nunsaved work\n").unwrap();
    std::fs::write(r.main.join("scratch.txt"), "notes\n").unwrap();
    let before = r.state();
    assert!(r.facts().dirty);
    let v = evaluate(&r.facts(), &new_branch("feature/login", HEAD));
    assert!(v.note.unwrap().contains("stay here"));
    let plan = r.make(&new_branch("feature/login", HEAD));
    let wt = r.wt.join("my repo/feature-login");
    assert_eq!(plan.path, wt.to_string_lossy());
    assert!(wt.join(".git").exists(), "the worktree exists");
    assert_eq!(git(&wt, &["branch", "--show-current"]), "feature/login");
    assert_eq!(git(&wt, &["rev-parse", "HEAD"]), git(&r.main, &["rev-parse", "HEAD"]), "it starts at the checkout's commit");
    assert_eq!(std::fs::read_to_string(wt.join("a.txt")).unwrap(), "two\n", "it has the commit's files, not the unsaved work");
    assert!(!wt.join("scratch.txt").exists());
    let after = r.state();
    // The branch list gained the one branch; nothing else of the checkout moved: the unsaved work is byte for byte what it was.
    assert!(after.2.contains("refs/heads/feature/login"));
    assert_eq!((&after.0, &after.1, &after.3, &after.4), (&before.0, &before.1, &before.3, &before.4));
    assert_eq!(after.2.lines().count(), before.2.lines().count() + 1);
    assert_eq!(git(&r.main, &["branch", "--show-current"]), "main");
    assert_eq!(git(&r.main, &["worktree", "list", "--porcelain"]).matches("worktree ").count(), 2);
    // From inside the new worktree, the next one goes next to it: the same repository, the same folder.
    let nested = inspect(wt.to_str().unwrap(), r.wt.to_str().unwrap(), "/nowhere").unwrap();
    assert_eq!((nested.top.as_str(), nested.name.as_str(), nested.branch.as_deref()), (wt.to_str().unwrap(), "my repo", Some("feature/login")));
    assert_eq!(evaluate(&nested, &new_branch("next/one", HEAD)).folder, Some(r.wt.join("my repo/next-one").to_string_lossy().into_owned()));
}

#[test]
fn a_new_branch_can_start_from_another_branch_or_a_remote_one_that_it_then_tracks() {
    let r = Repo::new("bases");
    let wt = r.wt.join("my repo");
    r.make(&new_branch("from-old", "old"));
    assert_eq!(std::fs::read_to_string(wt.join("from-old/a.txt")).unwrap(), "one\n", "the first commit's file");
    assert_eq!(git(&wt.join("from-old"), &["rev-parse", "HEAD"]), git(&r.main, &["rev-parse", "old"]));
    r.make(&new_branch("from-remote", "origin/remote-only"));
    let from = wt.join("from-remote");
    assert_eq!(git(&from, &["rev-parse", "--abbrev-ref", "from-remote@{upstream}"]), "origin/remote-only", "git's usual: a branch started from a remote one tracks it");
    // The other checkout is where it was.
    assert_eq!(git(&r.main, &["branch", "--show-current"]), "main");
}

#[test]
fn an_existing_branch_is_checked_out_and_a_remote_only_one_gets_a_local_branch_that_tracks_it() {
    let r = Repo::new("existing");
    let wt = r.wt.join("my repo");
    let plan = r.make(&existing(Some("old")));
    assert_eq!(plan.kind, Kind::Existing { branch: "old".into() });
    assert_eq!(git(&wt.join("old"), &["branch", "--show-current"]), "old");
    assert_eq!(git(&wt.join("old"), &["rev-parse", "HEAD"]), git(&r.main, &["rev-parse", "old"]));
    let before = git(&r.main, &["branch", "--list", "--format=%(refname)"]);
    r.make(&existing(Some("origin/remote-only")));
    let tracked = wt.join("remote-only");
    assert_eq!(git(&tracked, &["branch", "--show-current"]), "remote-only");
    assert_eq!(git(&tracked, &["rev-parse", "--abbrev-ref", "@{upstream}"]), "origin/remote-only");
    assert_eq!(git(&r.main, &["branch", "--list", "--format=%(refname)"]).lines().count(), before.lines().count() + 1, "one local branch gained");
}

#[test]
fn a_duplicate_branch_is_refused_and_nothing_is_made_even_if_git_is_asked() {
    let r = Repo::new("duplicate");
    let before = r.state();
    let v = evaluate(&r.facts(), &new_branch("old", HEAD));
    assert!(v.plan.is_none() && v.branch.unwrap().contains("already exists"));
    // Asked anyway (a branch made after the form was read): git refuses, and the folder is not there.
    let plan = Plan { top: r.main.to_string_lossy().into_owned(), path: r.wt.join("my repo/old").to_string_lossy().into_owned(), kind: Kind::New { branch: "old".into(), base: HEAD.into() } };
    let failed = add(&plan).unwrap_err();
    assert!(failed.message.to_lowercase().contains("already exists"), "{}", failed.message);
    assert!(!failed.left && !Path::new(&plan.path).exists());
    assert_eq!(failed.branch, None, "the branch was there before git was asked: it is not one git left behind");
    assert_eq!(r.state(), before);
}

#[test]
fn a_folder_with_something_in_it_is_refused_and_what_is_in_it_stays() {
    let r = Repo::new("folder");
    let target = r.wt.join("my repo/feature-login");
    std::fs::create_dir_all(&target).unwrap();
    // An empty folder is one git takes.
    assert!(r.facts().taken.is_empty());
    std::fs::write(target.join("keep.txt"), "mine\n").unwrap();
    let f = r.facts();
    assert!(f.taken.contains("feature-login"));
    let v = evaluate(&f, &new_branch("feature/login", HEAD));
    assert!(v.plan.is_none() && v.place.as_deref() == Some("This folder already exists and is not empty"), "{v:?}");
    let before = r.state();
    // Asked anyway: git says no, the folder is reported as left (it was there before), and nothing in it moved.
    let plan = Plan { top: r.main.to_string_lossy().into_owned(), path: target.to_string_lossy().into_owned(), kind: Kind::New { branch: "feature/login".into(), base: HEAD.into() } };
    let failed = add(&plan).unwrap_err();
    assert!(failed.message.to_lowercase().contains("already exists"), "{}", failed.message);
    assert!(failed.left);
    assert_eq!(std::fs::read_to_string(target.join("keep.txt")).unwrap(), "mine\n");
    assert_eq!(r.state(), before, "no branch was made either");
    // Emptied, the same form is fine.
    std::fs::remove_file(target.join("keep.txt")).unwrap();
    assert!(evaluate(&r.facts(), &new_branch("feature/login", HEAD)).plan.is_some());
}

#[test]
fn a_branch_checked_out_elsewhere_is_off_and_git_would_refuse_it() {
    let r = Repo::new("elsewhere");
    r.make(&existing(Some("old")));
    let f = r.facts();
    let rows = f.existing_choices();
    let why = |id: &str| rows.iter().find(|c| c.id == id).and_then(|c| c.disabled.clone());
    assert_eq!(why("old").as_deref(), Some("Checked out in old"));
    assert_eq!(why("main").as_deref(), Some("Checked out in my repo"));
    assert!(evaluate(&f, &existing(Some("old"))).plan.is_none());
    let count = || git(&r.main, &["worktree", "list", "--porcelain"]).matches("worktree ").count();
    let before = count();
    let plan = Plan { top: r.main.to_string_lossy().into_owned(), path: r.wt.join("my repo/again").to_string_lossy().into_owned(), kind: Kind::Existing { branch: "old".into() } };
    let failed = add(&plan).unwrap_err();
    assert!(failed.message.contains("old"), "{}", failed.message);
    assert!(!Path::new(&plan.path).exists() && !failed.left);
    assert_eq!(count(), before);
}

#[test]
fn a_name_git_would_refuse_is_refused_before_git_is_asked() {
    let r = Repo::new("invalid");
    let f = r.facts();
    for name in ["bad name", "a..b", "-x", "x.lock", "x/", "~x"] {
        assert!(evaluate(&f, &new_branch(name, HEAD)).plan.is_none(), "{name}");
        // Git agrees.
        let plan = Plan { top: f.top.clone(), path: r.wt.join("my repo/zz").to_string_lossy().into_owned(), kind: Kind::New { branch: name.into(), base: HEAD.into() } };
        assert!(add(&plan).is_err(), "git took {name:?}");
        assert!(!r.wt.join("my repo/zz").exists());
    }
}

#[test]
fn a_folder_that_is_no_repository_a_bare_one_or_one_without_commits_is_refused() {
    let tmp = Tmp::new("worktree-refusals");
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    let wt = root.join("worktrees");
    let ask = |dir: &Path| inspect(dir.to_str().unwrap(), wt.to_str().unwrap(), "/nowhere").unwrap_err();
    let plain = root.join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    assert_eq!(ask(&plain), Refusal::NotARepository);
    let gone = ask(&root.join("missing"));
    assert!(matches!(&gone, Refusal::Git(why) if why.contains("is not there any more")), "{gone:?}");
    let bare = root.join("bare.git");
    git(&root, &["init", "-q", "--bare", bare.to_str().unwrap()]);
    assert_eq!(ask(&bare), Refusal::Bare);
    let fresh = root.join("fresh");
    std::fs::create_dir_all(&fresh).unwrap();
    git(&fresh, &["init", "-q", "-b", "main"]);
    assert_eq!(ask(&fresh), Refusal::NoCommits);
    // Nothing was made by asking.
    assert!(!wt.exists());
}

#[test]
fn a_folder_for_new_worktrees_inside_the_repository_is_refused_and_not_made() {
    let r = Repo::new("inside");
    let inside = r.main.join(".worktrees");
    let f = inspect(r.main.to_str().unwrap(), inside.to_str().unwrap(), "/nowhere").unwrap();
    let v = evaluate(&f, &new_branch("feature/login", HEAD));
    assert!(v.plan.is_none() && v.place.unwrap().contains("inside the checkout at"), "{:?}", v.reason);
    assert!(!inside.exists());
}

#[test]
fn a_detached_head_is_offered_as_the_commit_and_the_new_branch_starts_there() {
    let r = Repo::new("detached");
    git(&r.main, &["checkout", "-q", "--detach", "old"]);
    let f = r.facts();
    assert_eq!(f.branch, None);
    let short = git(&r.main, &["rev-parse", "--short=7", "HEAD"]);
    assert_eq!(f.base_choices()[0].label, format!("Current commit ({short})"));
    r.make(&new_branch("from-detached", HEAD));
    assert_eq!(git(&r.wt.join("my repo/from-detached"), &["rev-parse", "HEAD"]), git(&r.main, &["rev-parse", "old"]));
    assert_eq!(git(&r.main, &["rev-parse", "HEAD"]), git(&r.main, &["rev-parse", "old"]), "the checkout is where it was");
}

#[test]
fn an_empty_folder_that_is_there_already_is_taken_by_git() {
    let r = Repo::new("empty");
    let target = r.wt.join("my repo/feature-login");
    std::fs::create_dir_all(&target).unwrap();
    r.make(&new_branch("feature/login", HEAD));
    assert!(target.join(".git").exists());
}
