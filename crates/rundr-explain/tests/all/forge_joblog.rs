//! `forge::job_log`: the log of a failed job is one GET, named by the address of the check's page, and only the end of it is kept. `glab` and `gh` are the shim of
//! `tests/common/shim.rs`. The calls are read by `assert_read_only`, which is itself tested: a call that writes must fail it.
use crate::common;

use std::time::Duration;

use common::shim::{Call, begin};
use common::make_repo;
use rundr_explain::change::parse_origin;
use rundr_explain::forge::{LOG_MAX, ForgeError, job_id_of, job_log, tail_of_log};

const T: Duration = Duration::from_secs(20);

fn assert_read_only(calls: &[Call]) {
    const WRITES: [&str; 12] = ["create", "merge", "approve", "comment", "edit", "close", "note", "update", "delete", "rebase", "resolve", "reply"];
    for call in calls {
        for arg in &call.args {
            assert!(!WRITES.contains(&arg.as_str()), "{} {:?} names a write subcommand", call.tool, call.args);
        }
        assert_eq!(call.args.first().map(String::as_str), Some("api"), "{} {:?} is not an api read", call.tool, call.args);
        assert!(!call.args.iter().any(|a| ["-f", "-F", "--field", "--raw-field", "--form", "--input", "-X", "POST", "PATCH", "PUT", "DELETE"].contains(&a.as_str())), "a write flag: {:?}", call.args);
        assert_eq!(call.input, "", "a GET sends no body");
        let last = call.args.last().map(String::as_str).unwrap_or("");
        match call.tool.as_str() {
            "glab" => {
                let method = call.args.iter().position(|a| a == "--method").map(|i| call.args[i + 1].as_str());
                assert_eq!(method, Some("GET"), "{:?}", call.args);
                assert!(call.args.iter().any(|a| a == "--hostname"), "the host is named in every api call: {:?}", call.args);
                assert!(last.starts_with("projects/") && last.ends_with("/trace"), "{last}");
            }
            "gh" => assert!(last.starts_with("repos/") && last.ends_with("/logs"), "{last}"),
            tool => panic!("{tool} {:?} is not a read", call.args),
        }
    }
}

#[test]
#[should_panic(expected = "a write flag")]
fn a_post_would_fail_the_read_only_check() {
    assert_read_only(&[Call { tool: "gh".into(), args: ["api", "-X", "POST", "repos/a/b/actions/jobs/1/logs"].map(String::from).to_vec(), env: "1 0".into(), input: String::new(), login: String::new() }]);
}

#[test]
fn the_job_is_named_by_the_address_of_its_page() {
    assert_eq!(job_id_of("https://gitlab.com/acme/widget/-/jobs/4412"), Some(4412));
    assert_eq!(job_id_of("https://github.com/cli/cli/actions/runs/99/job/77?pr=3"), Some(77));
    assert_eq!(job_id_of("https://github.com/cli/cli/actions/runs/99"), None);
    assert_eq!(job_id_of("https://ci.example.com/build/12"), None);
    assert_eq!(job_id_of("https://gitlab.com/acme/widget/-/jobs/x"), None);
}

#[test]
fn gitlab_reads_the_trace_of_the_job_with_one_get() {
    let (w, _g) = begin();
    w.says("glab_api", "section_start\nrunning tests\nerror: assertion failed\n");
    let repo = make_repo();
    let origin = parse_origin("https://gitlab.com/acme/widget.git").expect("origin");
    let log = job_log(&repo.path, &origin, "https://gitlab.com/acme/widget/-/jobs/4412", T).expect("a log");
    assert_eq!(log, "section_start\nrunning tests\nerror: assertion failed\n");
    let calls = w.calls();
    assert_read_only(&calls);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].args, ["api", "--hostname", "gitlab.com", "--method", "GET", "projects/acme%2Fwidget/jobs/4412/trace"]);
}

#[test]
fn github_reads_the_logs_of_the_job_with_one_get() {
    let (w, _g) = begin();
    w.says("gh_graphql", "2026-01-01T00:00:00Z ##[error]Process completed with exit code 1.\n");
    let repo = make_repo();
    let origin = parse_origin("git@github.com:cli/cli.git").expect("origin");
    let log = job_log(&repo.path, &origin, "https://github.com/cli/cli/actions/runs/99/job/77", T).expect("a log");
    assert!(log.contains("exit code 1"));
    let calls = w.calls();
    assert_read_only(&calls);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].args, ["api", "repos/cli/cli/actions/jobs/77/logs"]);
}

#[test]
fn an_address_that_is_not_a_job_makes_no_call() {
    let (w, _g) = begin();
    let repo = make_repo();
    let origin = parse_origin("https://gitlab.com/acme/widget.git").expect("origin");
    let err = job_log(&repo.path, &origin, "https://ci.example.com/build/12", T).expect_err("not a job");
    assert!(matches!(err, ForgeError::Failed(_)), "{err:?}");
    assert!(w.calls().is_empty());
}

#[test]
fn a_long_log_keeps_its_end_from_a_line_start() {
    let line = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\n";
    let text = line.repeat(LOG_MAX / line.len() + 10) + "the end\n";
    let kept = tail_of_log(&text);
    assert!(kept.len() <= LOG_MAX, "{}", kept.len());
    assert!(kept.ends_with("the end\n"));
    assert!(kept.starts_with("0123456789abcdef"), "starts at a whole line");
    assert_eq!(tail_of_log("short\n"), "short\n");
}
