//! The request line of a space in the sidebar (`!565 in review`, and its colour word): what rundr's own watcher found (`watch`) with the words of its latest event, and what a `herdr-mr-watch` terminal
//! labels (the data of herdr-app's `spaces-mr` mod). Pure data in, lines out.

use super::{self as forge, RequestInfo};
use serde_json::Value;
use std::collections::HashMap;

/// What a space's merge request line says: the line under the space (`!565 in review`) and its colour word.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Request {
    pub summary: String,
    /// `blocked` (failing), `done` (approved), or anything else (in review).
    pub status: String,
    /// The request's title: in the row's tooltip. Empty for one only a `herdr-mr-watch` terminal reported.
    pub title: String,
    /// Where the request is, when it is safe to open: only the native watcher's, only `https://` on the origin's own host.
    pub url: Option<String>,
    pub draft: bool,
    /// The checks run and nothing is wrong so far (the summary says `checks running`).
    pub checking: bool,
}

impl Request {
    /// The row's tooltip line: the summary, and the title after it where the request has one.
    pub fn tip(&self) -> String {
        if self.title.is_empty() { self.summary.clone() } else { format!("{} \u{b7} {}", self.summary, self.title) }
    }
}

/// The requests of each space (by space id): what rundr's own watcher found (`requests::Watcher`), with the words of its latest event where there
/// is one (`events`: words, bad, good), and for the spaces it has nothing for (another machine's, or the watcher off) what a still-running
/// `herdr-mr-watch` reports. The native result wins.
///
/// That program's terminal, while it runs in front, has the labels `mr-watch.space`, `mr-watch.summary` and `mr-watch.status` (herdr-app's
/// `spaces-mr` mod reads exactly these). A terminal on another machine (`vps/t7`) names its space as that machine does: the id here carries the
/// machine.
pub fn requests(live: &HashMap<String, Value>, native: &HashMap<String, RequestInfo>, events: &HashMap<String, (String, bool, bool)>) -> HashMap<String, Request> {
    let mut out = HashMap::new();
    for (address, rec) in live {
        let labels = &rec["labels"];
        let (Some(space), Some(summary)) = (labels["mr-watch.space"].as_str().filter(|s| !s.is_empty()), labels["mr-watch.summary"].as_str().filter(|s| !s.is_empty())) else {
            continue;
        };
        let program = rec["foreground"]["argv"][0].as_str().unwrap_or_default();
        // A watcher that died leaves its labels behind.
        if rec["state"] != "live" || !(program == "herdr-mr-watch" || program.ends_with("/herdr-mr-watch")) {
            continue;
        }
        let id = match address.split_once('/') {
            Some((machine, _)) => format!("{machine}/{space}"),
            None => space.to_owned(),
        };
        out.insert(id, Request { summary: summary.to_owned(), status: labels["mr-watch.status"].as_str().unwrap_or_default().to_owned(), ..Default::default() });
    }
    for (id, info) in native {
        // The request's state word always stays (`!565 checks failing`); the latest event's words (`review from alice`, `checks passed`) follow it, for
        // a while (`requests::EVENT_SHOWN`), and say nothing twice. The dot is the state's colour: blocked for failing and conflicts only, done for
        // settled good news, the state's own otherwise.
        let (summary, status) = match events.get(id) {
            Some((words, _, good)) => {
                let state = forge::summary(info);
                (if state.ends_with(words.as_str()) { state } else { format!("{state} \u{b7} {words}") }, if *good { "done" } else { forge::status(info) }.to_owned())
            }
            None => (forge::summary(info), forge::status(info).to_owned()),
        };
        out.insert(id.clone(), Request { summary, status, title: info.title.clone(), url: info.openable_url().map(str::to_owned), draft: info.draft, checking: forge::word(info) == "checks running" });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_running_watcher_names_the_request_of_its_space_and_a_dead_one_says_nothing() {
        let watcher = |state: &str, program: &str| {
            json!({ "state": state, "foreground": { "argv": [program] },
                    "labels": { "mr-watch.space": "p3", "mr-watch.summary": "!565 in review", "mr-watch.status": "idle" } })
        };
        let live: HashMap<String, Value> = [
            ("t9".to_owned(), watcher("live", "/Users/me/.local/bin/herdr-mr-watch")),
            ("vps/t2".to_owned(), watcher("live", "herdr-mr-watch")),
            ("t4".to_owned(), watcher("exited", "herdr-mr-watch")),
            ("t5".to_owned(), watcher("live", "zsh")),
            ("t6".to_owned(), json!({ "state": "live", "foreground": { "argv": ["herdr-mr-watch"] }, "labels": {} })),
        ]
        .into();
        let found = requests(&live, &HashMap::new(), &HashMap::new());
        assert_eq!(found.len(), 2);
        assert_eq!(found["p3"], Request { summary: "!565 in review".into(), status: "idle".into(), ..Default::default() });
        assert!(found.contains_key("vps/p3"), "a machine's watcher names its space with the machine in front");
    }

    fn native(forge: rundr_git::model::Forge, number: u64, url: &str, checks: forge::Checks, review: forge::Review) -> RequestInfo {
        RequestInfo {
            number,
            forge,
            host: "gitlab.com".into(),
            title: "Retry the deploy".into(),
            url: url.into(),
            draft: false,
            checks,
            review,
            conflicts: false,
            target_branch: "main".into(),
            head_sha: None,
        }
    }

    #[test]
    fn the_native_result_wins_and_a_watchers_labels_are_read_for_the_spaces_it_has_nothing_for() {
        use forge::{Checks, Review};
        use rundr_git::model::Forge;
        let watcher = json!({ "state": "live", "foreground": { "argv": ["herdr-mr-watch"] },
                "labels": { "mr-watch.space": "p3", "mr-watch.summary": "!1 in review", "mr-watch.status": "idle" } });
        let other = json!({ "state": "live", "foreground": { "argv": ["herdr-mr-watch"] },
                "labels": { "mr-watch.space": "p4", "mr-watch.summary": "!2 in review", "mr-watch.status": "idle" } });
        let live: HashMap<String, Value> = [("t9".to_owned(), watcher), ("t8".to_owned(), other)].into();
        let mine: HashMap<String, RequestInfo> = [
            ("p3".to_owned(), native(Forge::Gitlab, 565, "https://gitlab.com/a/b/-/merge_requests/565", Checks::Failing, Review::Pending)),
            ("p5".to_owned(), native(Forge::Github, 12, "https://evil.example/a/b/pull/12", Checks::Passing, Review::Approved)),
        ]
        .into();
        let found = requests(&live, &mine, &HashMap::new());
        assert_eq!(found.len(), 3);
        // The native watcher's request replaces the label's for the same space, with its title and address.
        assert_eq!(
            found["p3"],
            Request { summary: "!565 checks failing".into(), status: "blocked".into(), title: "Retry the deploy".into(), url: Some("https://gitlab.com/a/b/-/merge_requests/565".into()), ..Default::default() }
        );
        // The label's, where the native watcher has nothing: unchanged, and with nothing to open.
        assert_eq!(found["p4"], Request { summary: "!2 in review".into(), status: "idle".into(), ..Default::default() });
        // An address off the origin's host is still a request line, and is not openable.
        assert_eq!((found["p5"].summary.as_str(), found["p5"].status.as_str(), found["p5"].url.clone()), ("#12 approved", "done", None));
        // The watcher off: the labels alone, as before.
        assert_eq!(requests(&live, &HashMap::new(), &HashMap::new()).len(), 2);
    }
}
