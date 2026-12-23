//! The page over made-up repositories (`--scene repositories…`): no forge is asked and no git is run.

use crate::model::{Problem, Read};
use crate::{RepositoriesHost, poll, toggle};
use rundr_core::model::Tab;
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
    let spaces = [("sp1", "gateway", "main"), ("sp2", "price-parser", "costs"), ("sp3", "herdr-core", "main"), ("sp4", "rundr", "main"), ("sp5", "shop-app", "main"), ("sp6", "dotfiles", "main")];
    let shell = |n: usize, title: &str| json!({ "address": format!("t{n}"), "argv": ["/bin/zsh"], "title": title, "state": "live", "status": "idle" });
    s.scene_listing(spaces.iter().enumerate().map(|(n, (_, name, _))| shell(n, name)).collect());
    for (n, (id, name, branch)) in spaces.iter().enumerate() {
        let (folder, terminal) = (format!("/work/{name}"), format!("t{n}"));
        s.model_mut().add_space(id, name, &folder, Tab::new(&format!("tab{n}"), "main", &format!("p{n}"), &terminal));
        let main = if *id == "sp2" { "/work/gateway" } else { &folder };
        s.scene_repo(&terminal, &folder, main, branch);
    }
    s.model_mut().active = Some("sp1".into());
}

fn read<H: RepositoriesHost>(s: &mut H) {
    let now = s.repositories_now();
    let (lab, hub) = (Sample { now, forge: Forge::Gitlab }, Sample { now, forge: Forge::Github });
    let mut asked = lab.request(565, "Retry the deploy when the registry times out", "sam", (120, 34), 3);
    asked.asked = true;
    let mut failing = OpenRequest { branch: "costs".into(), ..lab.request(571, "Split the price parser from the reader", "wes", (412, 188), 5) };
    failing.info.checks = Checks::Failing;
    let mut approved = lab.request(560, "Move the event names to one table", "wes", (54, 61), 49);
    approved.info.review = Review::Approved;
    let mut conflicts = lab.request(558, "Read the limits from the team\u{2019}s own settings, and say which one was met when a request is refused", "milan", (1204, 987), 75);
    conflicts.info.conflicts = true;
    let mut draft = lab.request(570, "Try a smaller image", "noor", (12, 80), 28);
    draft.info.draft = true;
    let gateway = vec![asked, failing, lab.request(569, "Show the delivery date per order", "noor", (86, 12), 26), approved, conflicts, lab.request(572, "Update tokio to 1.52", "renovate", (4, 4), 2), draft, lab.request(568, "Update serde to 1.0.240", "renovate", (4, 4), 30)];
    let mut core = hub.request(88, "Attach credits to a terminal", "milan", (230, 41), 20);
    core.asked = true;
    let core = vec![core, hub.request(91, "Name the socket after the user", "milan", (18, 6), 2)];
    let listed = |forge, requests| Read { listed: Some(Listed { forge, requests, more: false }), problem: None };
    let failed = "glab is not signed in to gitlab.example.com (run glab auth login --hostname gitlab.example.com)";
    let all = [
        ("gateway", listed(Forge::Gitlab, gateway)),
        ("herdr-core", listed(Forge::Github, core)),
        ("rundr", listed(Forge::Github, Vec::new())),
        ("shop-app", Read { listed: None, problem: Some(Problem::Failed(failed.into())) }),
        ("dotfiles", Read { listed: None, problem: Some(Problem::NoForge) }),
    ];
    let keys: Vec<(String, String)> = s.repository_places().into_iter().map(|p| (p.name, p.repo)).collect();
    for (name, read) in all {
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
