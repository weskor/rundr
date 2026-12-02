//! The search engine behind "Search in files" and the Changes view's repository search (`rundr_explain::find`): a folder through `rg` (a program of the test's own
//! in its place, and the real one where it is installed) or the built-in matcher, its toggles, its limits, its cancel, and how it ranks what it found.
mod common;

use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use common::{commit_all, make_repo, temp_dir, write};
use rundr_explain::find::{self, Backend, Cancel, GrepMatch, GrepOptions, RgSeam, Scope};
use rundr_explain::search::SearchError;

/// The seam for `rg` is the process's: the tests that set it run one at a time, and put it back.
static SEAM: Mutex<()> = Mutex::new(());

struct Seam {
    _held: MutexGuard<'static, ()>,
    was: Option<RgSeam>,
}

fn seam(to: RgSeam) -> Seam {
    let held = SEAM.lock().unwrap_or_else(|e| e.into_inner());
    Seam { was: find::set_rg(Some(to)), _held: held }
}

impl Drop for Seam {
    fn drop(&mut self) {
        find::set_rg(self.was.take());
    }
}

fn run(root: &Path, hidden: bool, ignored: bool, pattern: &str, opts: GrepOptions) -> (Vec<GrepMatch>, find::Done) {
    let mut found = Vec::new();
    let done = find::search(&Scope::Folder { root, hidden, ignored }, pattern, opts, Duration::from_secs(20), &Cancel::new(), &mut |b| found.extend(b)).expect("search");
    (found, done)
}

fn paths(found: &[GrepMatch]) -> Vec<&str> {
    let mut p: Vec<&str> = found.iter().map(|m| m.path.as_str()).collect();
    p.sort_unstable();
    p.dedup();
    p
}

/// A repository with tracked, untracked, ignored and hidden files.
fn tree() -> common::Temp {
    let repo = make_repo();
    let r = &repo.path;
    write(r, ".gitignore", "ignored.txt\nbuild/\n");
    write(r, "src/a.rs", "fn Needle() {}\nlet needle = 1;\nlet needles = 2;\n");
    write(r, "src/deep/b.rs", "// a needle here\n");
    write(r, "ignored.txt", "needle in an ignored file\n");
    write(r, "build/out.txt", "needle in a build\n");
    write(r, ".env", "needle=secret\n");
    write(r, "bin.dat", [110u8, 101, 101, 100, 108, 101, 0, 1, 2]);
    commit_all(r, "base");
    write(r, "src/new.rs", "untracked needle\n");
    repo
}

#[test]
fn the_built_in_matcher_lists_what_git_lists_and_leaves_out_ignored_hidden_and_binary_files() {
    let _off = seam(RgSeam::Off);
    let repo = tree();
    let (found, done) = run(&repo.path, false, false, "needle", GrepOptions { ignore_case: true, ..Default::default() });
    assert_eq!(done.backend, Backend::Builtin);
    assert_eq!(paths(&found), ["src/a.rs", "src/deep/b.rs", "src/new.rs"], "the untracked file is in, the ignored, the hidden and the binary ones are not");
    let (with_ignored, _) = run(&repo.path, false, true, "needle", GrepOptions { ignore_case: true, ..Default::default() });
    assert_eq!(paths(&with_ignored), ["build/out.txt", "ignored.txt", "src/a.rs", "src/deep/b.rs", "src/new.rs"]);
    let (with_hidden, _) = run(&repo.path, true, false, "needle", GrepOptions { ignore_case: true, ..Default::default() });
    assert!(paths(&with_hidden).contains(&".env"), "{:?}", paths(&with_hidden));
}

#[test]
fn a_match_says_where_in_its_line_it_is() {
    let _off = seam(RgSeam::Off);
    let repo = tree();
    let (found, _) = run(&repo.path, false, false, "needle", GrepOptions::default());
    let m = found.iter().find(|m| m.path == "src/a.rs" && m.line == 2).expect("the second line");
    let word = 4..10;
    assert_eq!((m.text.as_str(), m.col, m.spans.clone()), ("let needle = 1;", 5, vec![word]));
}

#[test]
fn case_whole_word_and_regular_expression_are_three_switches() {
    let _off = seam(RgSeam::Off);
    let repo = tree();
    let lines = |pattern: &str, opts: GrepOptions| -> Vec<u32> {
        let (found, _) = run(&repo.path.join("src"), false, false, pattern, opts);
        let mut l: Vec<u32> = found.iter().filter(|m| m.path == "a.rs").map(|m| m.line).collect();
        l.sort_unstable();
        l
    };
    assert_eq!(lines("needle", GrepOptions::default()), [2, 3], "exact case: `Needle` is another word");
    assert_eq!(lines("needle", GrepOptions { ignore_case: true, ..Default::default() }), [1, 2, 3]);
    assert_eq!(lines("needle", GrepOptions { word: true, ..Default::default() }), [2], "a whole word: `needles` is not it");
    assert_eq!(lines("ne+dle(s)?;?", GrepOptions { regex: true, ..Default::default() }), [2, 3]);
    assert_eq!(lines("ne+dle(s)?", GrepOptions::default()), Vec::<u32>::new(), "typed as text, the same characters are not a pattern");
}

#[test]
fn a_pattern_that_is_not_a_regular_expression_is_said_before_anything_runs() {
    let _off = seam(RgSeam::Off);
    let repo = tree();
    let got = find::search(&Scope::Folder { root: &repo.path, hidden: false, ignored: false }, "(", GrepOptions { regex: true, ..Default::default() }, Duration::from_secs(5), &Cancel::new(), &mut |_| {});
    match got {
        Err(SearchError::BadArgument(why)) => assert!(why.contains("group"), "{why}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_match_limit_stops_the_search_and_says_so() {
    let _off = seam(RgSeam::Off);
    let dir = temp_dir();
    write(&dir.path, "many.txt", "zqx\n".repeat(100));
    let (found, done) = run(&dir.path, false, false, "zqx", GrepOptions { max: 10, ..Default::default() });
    assert_eq!((found.len(), done.truncated), (10, true));
    let (found, done) = run(&dir.path, false, false, "zqx", GrepOptions { max: 100, ..Default::default() });
    assert_eq!((found.len(), done.truncated), (100, false), "exactly the limit is not cut");
}

#[test]
fn matches_arrive_in_batches_while_the_search_runs() {
    let _off = seam(RgSeam::Off);
    let dir = temp_dir();
    for i in 0..5 {
        write(&dir.path, &format!("f{i}.txt"), "zqx\n".repeat(30));
    }
    let mut sizes = Vec::new();
    find::search(&Scope::Folder { root: &dir.path, hidden: false, ignored: false }, "zqx", GrepOptions::default(), Duration::from_secs(20), &Cancel::new(), &mut |b| sizes.push(b.len())).expect("search");
    assert!(sizes.len() > 1 && sizes.iter().sum::<usize>() == 150, "{sizes:?}");
}

#[test]
fn a_cancelled_search_ends_at_once_with_what_it_had() {
    let _off = seam(RgSeam::Off);
    let dir = temp_dir();
    write(&dir.path, "a.txt", "zqx\n");
    let cancel = Cancel::new();
    cancel.cancel();
    let mut got = 0;
    let done = find::search(&Scope::Folder { root: &dir.path, hidden: false, ignored: false }, "zqx", GrepOptions::default(), Duration::from_secs(20), &cancel, &mut |b| got += b.len()).expect("search");
    assert_eq!((got, done.cancelled), (0, true));
}

#[test]
fn a_folder_outside_git_is_walked_leaving_out_dot_files_and_links_and_big_files() {
    let _off = seam(RgSeam::Off);
    let dir = temp_dir();
    let r = &dir.path;
    write(r, "a.txt", "zqx\n");
    write(r, ".hidden/b.txt", "zqx\n");
    write(r, "big.txt", format!("zqx{}", "x".repeat(find::FILE_CAP + 1)));
    #[cfg(unix)]
    std::os::unix::fs::symlink("a.txt", r.join("link.txt")).expect("link");
    let (found, _) = run(r, false, false, "zqx", GrepOptions::default());
    assert_eq!(paths(&found), ["a.txt"]);
    let (found, _) = run(r, true, false, "zqx", GrepOptions::default());
    assert_eq!(paths(&found), [".hidden/b.txt", "a.txt"]);
}

// ---- rg, through the seam ----------------------------------------------------------------------------------------------

/// A program that stands in for `rg`: it writes its arguments, one per line, to `args.txt` beside it, then runs `body`.
#[cfg(unix)]
fn fake_rg(dir: &Path, body: &str) -> String {
    use std::os::unix::fs::PermissionsExt;
    let program = dir.join("rg");
    let log = dir.join("args.txt");
    std::fs::write(&program, format!("#!/bin/sh\nfor a in \"$@\"; do printf '%s\\n' \"$a\" >> '{}'; done\n{body}\n", log.display())).expect("script");
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).expect("mode");
    program.to_string_lossy().into_owned()
}

#[cfg(unix)]
fn args_of(dir: &Path) -> Vec<String> {
    std::fs::read_to_string(dir.join("args.txt")).unwrap_or_default().lines().map(str::to_owned).collect()
}

#[cfg(unix)]
#[test]
fn rg_gets_the_pattern_as_an_argument_and_the_switches_as_flags_and_its_json_becomes_matches_with_spans() {
    let scripts = temp_dir();
    let program = fake_rg(
        &scripts.path,
        r#"cat <<'EOF'
{"type":"begin","data":{"path":{"text":"./src/a.rs"}}}
{"type":"match","data":{"path":{"text":"./src/a.rs"},"lines":{"text":"  let needle = needle;\n"},"line_number":7,"absolute_offset":1,"submatches":[{"match":{"text":"needle"},"start":6,"end":12},{"match":{"text":"needle"},"start":15,"end":21}]}}
{"type":"match","data":{"path":{"bytes":"AAEC"},"lines":{"text":"not utf-8\n"},"line_number":1,"absolute_offset":1,"submatches":[]}}
{"type":"end","data":{}}
EOF"#,
    );
    let _seam = seam(RgSeam::At(program));
    let work = temp_dir();
    let hostile = "$(touch pwned); `touch pwned2` --files";
    let (found, done) = run(&work.path, true, true, hostile, GrepOptions { ignore_case: true, word: true, ..Default::default() });
    assert_eq!(done.backend, Backend::Rg);
    assert_eq!(found.len(), 1, "a path that is not text is left out");
    assert_eq!((found[0].path.as_str(), found[0].line, found[0].col, found[0].spans.clone()), ("src/a.rs", 7, 7, vec![6..12, 15..21]));
    assert_eq!(found[0].text, "  let needle = needle;");
    let args = args_of(&scripts.path);
    let at = args.iter().position(|a| a == "--regexp").expect("--regexp");
    assert_eq!(args[at + 1], hostile, "the pattern is one argument, whatever is in it");
    assert_eq!(&args[at + 2..], ["--", "."], "after `--`, so a pattern that looks like an option is not one");
    for flag in ["--json", "--no-config", "--fixed-strings", "--ignore-case", "--word-regexp", "--hidden", "--no-ignore"] {
        assert!(args.iter().any(|a| a == flag), "{flag} in {args:?}");
    }
    assert!(!work.path.join("pwned").exists() && !work.path.join("pwned2").exists(), "no shell saw it");
}

#[cfg(unix)]
#[test]
fn rg_with_no_flags_for_hidden_and_ignored_and_a_regular_expression_case_sensitive() {
    let scripts = temp_dir();
    let program = fake_rg(&scripts.path, "exit 1");
    let _seam = seam(RgSeam::At(program));
    let work = temp_dir();
    let (found, done) = run(&work.path, false, false, "a+", GrepOptions { regex: true, ..Default::default() });
    assert!(found.is_empty() && !done.truncated, "exit 1 is no match");
    let args = args_of(&scripts.path);
    for flag in ["--hidden", "--no-ignore", "--fixed-strings", "--ignore-case", "--word-regexp"] {
        assert!(!args.iter().any(|a| a == flag), "{flag} in {args:?}");
    }
    assert!(args.iter().any(|a| a == "--case-sensitive"));
}

#[cfg(unix)]
#[test]
fn rg_that_cannot_be_started_hands_the_search_to_the_built_in_matcher() {
    let _seam = seam(RgSeam::At("/nonexistent/rg".into()));
    let dir = temp_dir();
    write(&dir.path, "a.txt", "zqx\n");
    let (found, done) = run(&dir.path, false, false, "zqx", GrepOptions::default());
    assert_eq!((found.len(), done.backend), (1, Backend::Builtin));
}

#[cfg(unix)]
#[test]
fn rg_stops_at_the_match_limit_and_a_slow_one_is_ended_by_cancel() {
    let scripts = temp_dir();
    let program = fake_rg(
        &scripts.path,
        r#"i=0; while [ $i -lt 500 ]; do i=$((i+1)); printf '{"type":"match","data":{"path":{"text":"./a.txt"},"lines":{"text":"zqx\\n"},"line_number":%s,"submatches":[{"match":{"text":"zqx"},"start":0,"end":3}]}}\n' $i; done"#,
    );
    let _seam = seam(RgSeam::At(program));
    let work = temp_dir();
    let (found, done) = run(&work.path, false, false, "zqx", GrepOptions { max: 25, ..Default::default() });
    assert_eq!((found.len(), done.truncated), (25, true));
    // A program that prints nothing and does not end.
    let slow = temp_dir();
    let program = fake_rg(&slow.path, "sleep 30");
    find::set_rg(Some(RgSeam::At(program)));
    let cancel = Cancel::new();
    let flag = cancel.clone();
    let t = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        flag.cancel();
    });
    let started = Instant::now();
    let done = find::search(&Scope::Folder { root: &work.path, hidden: false, ignored: false }, "zqx", GrepOptions::default(), Duration::from_secs(60), &cancel, &mut |_| {}).expect("search");
    t.join().expect("thread");
    assert!(done.cancelled && started.elapsed() < Duration::from_secs(5), "{done:?} after {:?}", started.elapsed());
}

#[cfg(unix)]
#[test]
fn rg_that_runs_out_of_time_has_its_matches_kept_and_the_search_called_cut() {
    let scripts = temp_dir();
    let program = fake_rg(&scripts.path, r#"printf '{"type":"match","data":{"path":{"text":"./a.txt"},"lines":{"text":"zqx\\n"},"line_number":1,"submatches":[{"match":{"text":"zqx"},"start":0,"end":3}]}}\n'; sleep 30"#);
    let _seam = seam(RgSeam::At(program));
    let work = temp_dir();
    let mut found = Vec::new();
    let done = find::search(&Scope::Folder { root: &work.path, hidden: false, ignored: false }, "zqx", GrepOptions::default(), Duration::from_millis(600), &Cancel::new(), &mut |b| found.extend(b)).expect("search");
    assert_eq!((found.len(), done.timed_out, done.truncated), (1, true, true));
}

#[cfg(unix)]
#[test]
fn the_real_rg_and_the_built_in_matcher_find_the_same_lines_where_rg_is_installed() {
    let _seam = SEAM.lock().unwrap_or_else(|e| e.into_inner());
    let was = find::set_rg(None);
    let real = find::rg();
    find::set_rg(was);
    let Some(real) = real else {
        eprintln!("no rg on PATH: the comparison with the real one is not made here");
        return;
    };
    let repo = tree();
    let key = |found: &[GrepMatch]| {
        let mut k: Vec<(String, u32, Vec<std::ops::Range<usize>>)> = found.iter().map(|m| (m.path.clone(), m.line, m.spans.clone())).collect();
        k.sort_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
        k
    };
    for (hidden, ignored) in [(false, false), (true, false), (false, true)] {
        let opts = GrepOptions { ignore_case: true, ..Default::default() };
        find::set_rg(Some(RgSeam::At(real.clone())));
        let (with_rg, done) = run(&repo.path, hidden, ignored, "needle", opts);
        assert_eq!(done.backend, Backend::Rg);
        find::set_rg(Some(RgSeam::Off));
        let (built_in, _) = run(&repo.path, hidden, ignored, "needle", opts);
        find::set_rg(None);
        assert_eq!(key(&with_rg), key(&built_in), "hidden {hidden}, ignored {ignored}");
    }
}

// ---- git grep, ranking ------------------------------------------------------------------------------------------------

#[test]
fn a_commit_is_searched_by_git_grep_and_a_word_switch_reaches_it() {
    let repo = make_repo();
    write(&repo.path, "a.txt", "needle\nneedles\n");
    let head = commit_all(&repo.path, "one");
    let (found, done) = {
        let mut found = Vec::new();
        let done = find::search(&Scope::Revision { repo: &repo.path, rev: &head }, "needle", GrepOptions { word: true, ..Default::default() }, Duration::from_secs(20), &Cancel::new(), &mut |b| found.extend(b)).expect("search");
        (found, done)
    };
    assert_eq!((found.iter().map(|m| m.line).collect::<Vec<_>>(), done.backend), (vec![1], Backend::GitGrep));
}

fn hit(path: &str, line: u32) -> GrepMatch {
    GrepMatch { path: path.into(), line, col: 1, text: "x".into(), ..Default::default() }
}

#[test]
fn files_are_ranked_by_name_then_path_then_how_many_matches_they_have() {
    let found = [hit("docs/notes.md", 3), hit("src/deep/er/query.rs", 9), hit("src/query.rs", 2), hit("src/query.rs", 1), hit("src/lib.rs", 4), hit("src/lib.rs", 5), hit("src/lib.rs", 6)];
    let order: Vec<String> = find::ranked(&found, "query").into_iter().map(|g| g.path).collect();
    assert_eq!(order, ["src/query.rs", "src/deep/er/query.rs", "src/lib.rs", "docs/notes.md"], "name holds the query first (more matches, then shallower), then by matches");
    let within: Vec<u32> = find::ranked(&found, "query")[0].hits.iter().map(|i| found[*i].line).collect();
    assert_eq!(within, [1, 2], "the matches of a file are in line order");
    let plain: Vec<String> = find::groups(&found).into_iter().map(|g| g.path).collect();
    assert_eq!(plain, ["docs/notes.md", "src/deep/er/query.rs", "src/query.rs", "src/lib.rs"], "grouped in the order found");
}
