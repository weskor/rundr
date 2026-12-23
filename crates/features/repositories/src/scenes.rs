//! The page over made-up repositories (`--scene repositories…`): no forge is asked and no git is run.

use crate::model::{Problem, Read};
use crate::summary::Summary;
use crate::{RepositoriesHost, poll, summing, toggle};
use rundr_core::model::Tab;
use rundr_explain::forge::merged_requests::{Merged, MergedRequest};
use rundr_explain::forge::open_requests::{Listed, OpenRequest};
use rundr_explain::forge::{Checks, RequestInfo, Review};
use rundr_explain::model::Forge;
use rundr_kernel::host::SceneHost;
use rune::TextEdit;
use serde_json::json;

const HOUR: i64 = 3_600_000;

/// A request in review by `author`, with nothing wrong.
pub(crate) fn request(number: u64, title: &str, author: &str) -> OpenRequest {
    OpenRequest {
        info: RequestInfo {
            number,
            forge: Forge::Github,
            host: "github.com".into(),
            title: title.into(),
            url: format!("https://github.com/acme/app/pull/{number}"),
            draft: false,
            checks: Checks::Passing,
            review: Review::Pending,
            conflicts: false,
            target_branch: "main".into(),
            head_sha: None,
        },
        author: author.into(),
        mine: author == "wes",
        bot: author == "renovate",
        asked: false,
        branch: format!("branch-{number}"),
        fork: false,
        size: Some((4, 4)),
        updated: None,
    }
}

struct Sample {
    now: i64,
    forge: Forge,
}

impl Sample {
    fn request(&self, number: u64, title: &str, author: &str, size: (u64, u64), hours: i64) -> OpenRequest {
        let mut q = OpenRequest { size: Some(size), updated: Some(self.now - hours * HOUR), ..request(number, title, author) };
        q.info.forge = self.forge;
        q
    }
}

fn world<H: RepositoriesHost + SceneHost>(s: &mut H) {
    s.scene_base();
    let spaces = [("sp1", "webshop", "main"), ("sp2", "price-parser", "prices"), ("sp3", "herdr-core", "main"), ("sp4", "rundr", "main"), ("sp5", "shop-app", "main"), ("sp6", "dotfiles", "main")];
    let shell = |n: usize, title: &str| json!({ "address": format!("t{n}"), "argv": ["/bin/zsh"], "title": title, "state": "live", "status": "idle" });
    s.scene_listing(spaces.iter().enumerate().map(|(n, (_, name, _))| shell(n, name)).collect());
    for (n, (id, name, branch)) in spaces.iter().enumerate() {
        let (folder, terminal) = (format!("/work/{name}"), format!("t{n}"));
        s.model_mut().add_space(id, name, &folder, Tab::new(&format!("tab{n}"), "main", &format!("p{n}"), &terminal));
        let main = if *id == "sp2" { "/work/webshop" } else { &folder };
        s.scene_repo(&terminal, &folder, main, branch);
    }
    s.model_mut().active = Some("sp1".into());
}

fn read<H: RepositoriesHost>(s: &mut H) {
    let now = s.repositories_facts().now;
    let (lab, hub) = (Sample { now, forge: Forge::Gitlab }, Sample { now, forge: Forge::Github });
    let mut asked = lab.request(565, "Retry the deploy when the registry times out", "sam", (120, 34), 3);
    asked.asked = true;
    let mut failing = OpenRequest { branch: "prices".into(), ..lab.request(571, "Split the price parser from the reader", "wes", (412, 188), 5) };
    failing.info.checks = Checks::Failing;
    let mut approved = lab.request(560, "Move the event names to one table", "wes", (54, 61), 49);
    approved.info.review = Review::Approved;
    let mut conflicts = lab.request(558, "Read the limits from the shop\u{2019}s own settings, and say which one was met when an order is refused", "alex", (1204, 987), 75);
    conflicts.info.conflicts = true;
    let mut draft = lab.request(570, "Try a smaller image", "robin", (12, 80), 28);
    draft.info.draft = true;
    let webshop = vec![asked, failing, lab.request(569, "Show the delivery date per order", "robin", (86, 12), 26), approved, conflicts, lab.request(572, "Update tokio to 1.52", "renovate", (4, 4), 2), draft, lab.request(568, "Update serde to 1.0.240", "renovate", (4, 4), 30)];
    let mut core = hub.request(88, "Attach credits to a terminal", "alex", (230, 41), 20);
    core.asked = true;
    let core = vec![core, hub.request(91, "Name the socket after the user", "alex", (18, 6), 2)];
    let listed = |forge, requests| Read { listed: Some(Listed { forge, requests, more: false }), ..Read::default() };
    let failed = "glab is not signed in to gitlab.example.com (run glab auth login --hostname gitlab.example.com)";
    let all = [
        ("webshop", listed(Forge::Gitlab, webshop)),
        ("herdr-core", listed(Forge::Github, core)),
        ("rundr", listed(Forge::Github, Vec::new())),
        ("shop-app", Read { problem: Some(Problem::Failed(failed.into())), ..Read::default() }),
        ("dotfiles", Read { problem: Some(Problem::NoForge), ..Read::default() }),
    ];
    let keys: Vec<(String, String)> = s.repository_places().into_iter().map(|p| (p.name, p.repo)).collect();
    let landed = |forge, rows: &[(u64, &str, &str, i64)]| {
        let request = |(number, title, author, hours): &(u64, &str, &str, i64)| MergedRequest { number: *number, title: (*title).into(), author: (*author).into(), bot: *author == "renovate", at: now - hours * HOUR, url: None };
        Some(Merged { forge, requests: rows.iter().map(request).collect(), more: false })
    };
    let webshop = [
        (566, "Count returned items in the sales report", "robin", 7),
        (567, "Update rustls to 0.24.2", "renovate", 9),
        (564, "Refuse an order with no address", "sam", 22),
        (563, "Keep the search history for 90 days", "wes", 28),
        (562, "Update clap to 4.6.1", "renovate", 40),
        (561, "Faster cold start: one connection pool", "alex", 51),
    ];
    let merged = [("webshop", landed(Forge::Gitlab, &webshop)), ("herdr-core", landed(Forge::Github, &[(90, "Hold terminals when the core restarts", "alex", 30)])), ("rundr", landed(Forge::Github, &[]))];
    // The last visit was yesterday.
    s.repositories_mut().seen = now - 24 * HOUR;
    for (name, mut read) in all {
        read.merged = merged.iter().find(|(n, _)| *n == name).and_then(|(_, m)| m.clone());
        let repo = keys.iter().find(|(n, _)| n == name).map(|(_, repo)| repo.clone()).unwrap_or_else(|| panic!("the scene has no repository {name}"));
        s.repositories_mut().read.insert(repo, read);
    }
}

/// Every kind of row: what needs you over two repositories, what does not, nothing open, a login that is missing, no forge.
pub fn page<H: RepositoriesHost + SceneHost>(s: &mut H) {
    world(s);
    read(s);
    toggle(s);
}

pub fn unfolded<H: RepositoriesHost + SceneHost>(s: &mut H) {
    page(s);
    let all = s.repository_places().into_iter().map(|p| p.repo).collect();
    s.repositories_mut().unfolded = all;
}

/// What was merged, unfolded, with what is new since the last visit; one repository whose merged list could not be read.
pub fn merged<H: RepositoriesHost + SceneHost>(s: &mut H) {
    page(s);
    let (places, now) = (s.repository_places(), s.repositories_facts().now);
    let page = s.repositories_mut();
    page.merged_open = places.iter().map(|p| p.repo.clone()).collect();
    if let Some(read) = places.iter().find(|p| p.name == "herdr-core").and_then(|p| page.read.get_mut(&p.repo)) {
        (read.merged, read.merged_problem) = (None, Some("gh did not answer in time".into()));
    }
    if let Some(webshop) = places.iter().find(|p| p.name == "webshop") {
        let text = "Sales reports now count returned items, and orders without an address are refused. Cold starts are faster with one shared connection pool.";
        page.summaries.insert(webshop.repo.clone(), Summary { text: text.into(), of: vec![564, 563, 561], by: "claude-haiku-5-5".into(), at: now - 20 * HOUR });
    }
    // The cards with a merged list are what the picture is of.
    page.read.values_mut().filter_map(|r| r.listed.as_mut()).for_each(|l| l.requests.truncate(3));
}

/// The model is asked again: one summary is of today, one misses what was merged since.
pub fn summarising<H: RepositoriesHost + SceneHost>(s: &mut H) {
    merged(s);
    summing::step(&mut s.repositories_mut().summing, summing::Event::Pressed);
}

/// `!565` is fetched and checked out.
pub fn making<H: RepositoriesHost + SceneHost>(s: &mut H) {
    page(s);
    let repo = s.repository_places().remove(0).repo;
    s.repositories_mut().making = crate::making::State::Making { repo, number: 565 };
}

/// The first round is out: nothing is known yet.
pub fn reading<H: RepositoriesHost + SceneHost>(s: &mut H) {
    world(s);
    toggle(s);
    poll::step(&mut s.repositories_mut().poll, poll::Event::Tick { now: 0.0 });
}

pub fn search<H: RepositoriesHost + SceneHost>(s: &mut H) {
    page(s);
    s.repositories_mut().query = TextEdit::new("update".to_owned());
}

/// No space is in a repository.
pub fn none<H: RepositoriesHost + SceneHost>(s: &mut H) {
    s.scene_base();
    toggle(s);
}
