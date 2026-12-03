//! The request of the Overview's scenes: a GitLab merge request with a description (a heading, a list, a task list, a table, code, an image, a link
//! that may be opened and one that may not), reviewers in each state, labels and checks of every status in four stages. Fixed data: no forge is
//! asked. Times are counted back from the clock at the start of the run (opened three days ago, updated two hours ago), so a picture reads the
//! same on any day.

use rundr_explain::forge::{Check, CheckStatus, RequestDetails, RequestState, Reviewer, ReviewState};
use rundr_explain::model::Forge;
use std::time::Duration;

pub const NUMBER: u64 = 565;
pub const TITLE: &str = "Carry the section git prints after the second @@";
pub const URL: &str = "https://gitlab.com/acme/rundr/-/merge_requests/565";
/// What a check's page is under, and an address on another host.
pub const EXTERNAL_LINK: &str = "https://example.com/hooks/pages";
pub const UNIT_URL: &str = "https://gitlab.com/acme/rundr/-/jobs/4";

pub const DESCRIPTION: &str = "## What this changes

The header reader keeps the section git prints after the second `@@`, so a hunk says **where** it is.

- Parse the section
- Keep it in the index
- Show it in the walkthrough

### Still to do

- [x] The parser
- [x] The index
- [ ] The walkthrough's rail

| File | Change |
| --- | --- |
| `head.rs` | reads the section |
| `util.rs` | adds `is_empty` |

```rust
let section = header.section();
```

![the new header](https://example.com/header.png)

See [the design notes](https://gitlab.com/acme/rundr/-/wikis/headers), [a script](javascript:alert(1)) and [a file](file:///etc/passwd).
";

fn check(name: &str, status: CheckStatus, group: &str, secs: Option<u64>, url: Option<&str>, external: Option<&str>) -> Check {
    Check { name: name.to_owned(), status, url: url.map(str::to_owned), external_url: external.map(str::to_owned), duration: secs.map(Duration::from_secs), group: Some(group.to_owned()) }
}

/// The request as the scene's space has it, with times counted back from `now_ms`.
pub fn details(now_ms: u64) -> RequestDetails {
    let now = (now_ms / 1000) as i64;
    let job = |n: u64| Some(format!("https://gitlab.com/acme/rundr/-/jobs/{n}"));
    let reviewer = |login: &str, state: ReviewState| Reviewer { login: login.to_owned(), state };
    RequestDetails {
        number: NUMBER,
        forge: Forge::Gitlab,
        host: "gitlab.com".to_owned(),
        url: URL.to_owned(),
        state: RequestState::Open,
        title: TITLE.to_owned(),
        description: DESCRIPTION.to_owned(),
        description_cut: false,
        author: "weskor".to_owned(),
        draft: false,
        source_branch: "feature/hunk-signatures".to_owned(),
        target_branch: "develop".to_owned(),
        head_sha: Some("0123456789abcdef0123456789abcdef01234567".to_owned()),
        diff_refs: None,
        created_at: Some(now - 3 * 86_400),
        updated_at: Some(now - 2 * 3_600),
        reviewers: vec![reviewer("bo", ReviewState::ChangesRequested), reviewer("ana", ReviewState::Approved), reviewer("di", ReviewState::Commented), reviewer("cy", ReviewState::Pending)],
        labels: vec!["bug".to_owned(), "backend".to_owned(), "needs review".to_owned()],
        conflicts: false,
        mergeable: Some(true),
        checks: vec![
            check("compile", CheckStatus::Passing, "build", Some(83), job(1).as_deref(), None),
            check("lint", CheckStatus::Passing, "build", Some(12), job(2).as_deref(), None),
            check("unit", CheckStatus::Failing, "test", Some(124), Some(UNIT_URL), None),
            check("integration", CheckStatus::Running, "test", None, job(5).as_deref(), None),
            check("e2e", CheckStatus::Pending, "test", None, None, None),
            check("slow", CheckStatus::Cancelled, "test", Some(31), job(6).as_deref(), None),
            check("preview", CheckStatus::Skipped, "deploy", None, None, None),
            check("pages", CheckStatus::Passing, "docs", Some(9), None, Some(EXTERNAL_LINK)),
        ],
        checks_more: false,
    }
}
