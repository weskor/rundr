//! One poller for the merge requests: while the engine runs it is the only process that asks the forge, for every workspace a window says it shows, and the window reads what it found from a file.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use rundr_automations::ipc::Client;
use rundr_automations::requests;
use rundr_explain::forge::watch::{Fingerprint, Step, Watched};
use rundr_explain::forge::{self, Checks, Known, RequestInfo, Review};
use rundr_explain::model::Forge;
use rundr_service::forge::Reply;

use crate::common::*;

fn info() -> RequestInfo {
    RequestInfo { number: 12, forge: Forge::Github, host: "github.com".into(), title: "Fix the parser".into(), url: "https://github.com/a/b/pull/12".into(), draft: false, checks: Checks::Passing, review: Review::Pending, conflicts: false, target_branch: "main".into(), head_sha: Some("abc".into()) }
}

fn first_read() -> Step {
    let i = info();
    let check = forge::Check { name: "build".into(), status: forge::CheckStatus::Passing, url: None, external_url: None, duration: None, group: None };
    let read = Watched {
        details: forge::RequestDetails {
            number: i.number,
            forge: i.forge,
            host: i.host.clone(),
            url: i.url.clone(),
            state: forge::RequestState::Open,
            title: i.title.clone(),
            description: String::new(),
            description_cut: false,
            author: "me".into(),
            draft: false,
            source_branch: "fix".into(),
            target_branch: "main".into(),
            head_sha: i.head_sha.clone(),
            diff_refs: None,
            created_at: None,
            updated_at: None,
            reviewers: Vec::new(),
            labels: Vec::new(),
            conflicts: false,
            mergeable: Some(true),
            checks: vec![check],
            checks_more: false,
        },
        review: i.review,
        remarks: Vec::new(),
        unresolved: None,
        reads: None,
    };
    let known = Known { origin: rundr_explain::change::Origin { forge: Forge::Github, repo_arg: "a/b".into() }, number: i.number };
    Step::Read { known, fingerprint: Some(Fingerprint { status: "passing".into(), remarks: String::new() }), read: Box::new(read) }
}

/// The number of calls to the forge for one workspace with an open request over an hour of the engine's clock, with a window that says every minute that it shows it: one poll every 90 seconds, made by
/// the engine alone, and what it found is in `requests.json` for the window. A window that stops saying it shows the workspace stops the polls.
#[test]
fn the_engine_is_the_one_poller_for_a_window_and_the_window_reads_what_it_found() {
    let mut lab = lab();
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = calls.clone();
    let mut config = lab.config();
    config.probes.forge = Arc::new(move |_, ask| {
        counted.fetch_add(1, Ordering::SeqCst);
        Ok(Reply { step: if ask.known.is_none() { first_read() } else { Step::Unchanged }, viewer: None })
    });
    lab.start_with(config);
    let key = lab.key("rundr");
    let say = |lab: &Lab| {
        // After the clock went on the engine renews its lease at the new time: a window that asks in that moment waits for it, as a real one retries on its next turn.
        let mut client = None;
        assert!(lab.until(10.0, |l| {
            client = Client::to_running(l.store().root(), l.now(), Duration::from_secs(5)).ok().map(|(c, _)| c);
            client.is_some()
        }), "an engine");
        client.expect("an engine").watch(vec![key.clone()], false).expect("watched");
    };
    assert_eq!(calls.load(Ordering::SeqCst), 0, "nothing is polled for a workspace no automation listens to and no window shows");
    say(&lab);
    assert!(lab.until(8.0, |_| calls.load(Ordering::SeqCst) == 1), "the first poll is made at once");
    let dir = lab.dir();
    let facts = loop {
        if let Some(f) = requests::read(&dir).filter(|f| f.workspaces.get(&key).is_some_and(|w| w.info.is_some())) {
            break f;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(facts.workspaces[&key].info.as_ref().map(|i| i.number), Some(12));
    assert!(facts.workspaces[&key].polled_at.is_some() && facts.workspaces[&key].known.is_some(), "how fresh it is, and where it is");
    // An hour, the window saying every minute that it shows the workspace.
    for step in 1..=240 {
        lab.advance(15_000);
        if step % 4 == 0 {
            say(&lab);
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    lab.quiet(200);
    let hour = calls.load(Ordering::SeqCst);
    assert!((39..=42).contains(&hour), "one poll every 90 s: {hour} in an hour");
    // The window is gone: nothing says it shows the workspace, and the polls stop within the three minutes it is heard for.
    for _ in 0..40 {
        lab.advance(15_000);
        std::thread::sleep(Duration::from_millis(8));
    }
    lab.quiet(200);
    let after = calls.load(Ordering::SeqCst);
    assert!(after - hour <= 3, "{} more polls in ten minutes with no window", after - hour);
}
