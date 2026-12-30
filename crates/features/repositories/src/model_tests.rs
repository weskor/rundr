//! What "needs you" means and which space a request is said to be in: a wrong answer here is a review nobody knows is waited for.

use crate::model::{Place, Problem, Quiet, Read, needs_you, page, quiet};
use crate::scenes::request;
use rundr_forge::Checks;
use rundr_forge::open_requests::{Listed, OpenRequest};
use rundr_git::model::Forge;

fn place(space: &str, repo: &str, branch: &str) -> Place {
    Place { space: space.into(), repo: repo.into(), name: repo.into(), top: format!("/{space}"), branch: Some(branch.into()) }
}

fn failing(mut q: OpenRequest) -> OpenRequest {
    q.info.checks = Checks::Failing;
    q
}

#[test]
fn a_review_asked_of_you_and_your_own_that_is_stuck_need_you_and_nothing_else() {
    assert!(needs_you(&OpenRequest { asked: true, ..request(1, "", "sam") }));
    assert!(needs_you(&OpenRequest { asked: true, ..request(1, "", "renovate") }), "a program's request you were asked to review is not folded away");
    assert!(needs_you(&failing(request(1, "", "wes"))));
    assert!(!needs_you(&failing(request(1, "", "sam"))), "someone else's failing checks are theirs");
    assert!(!needs_you(&request(1, "", "wes")));
    let mut draft = failing(request(1, "", "wes"));
    draft.info.draft = true;
    assert!(!needs_you(&draft));
}

#[test]
fn every_request_is_listed_once_with_the_space_of_its_own_repository_and_branch() {
    let places = [place("a", "one", "main"), place("b", "one", "branch-2"), place("c", "two", "branch-1")];
    let fork = OpenRequest { fork: true, ..request(2, "", "sam") };
    let requests = vec![request(1, "", "sam"), OpenRequest { asked: true, ..request(2, "", "sam") }, OpenRequest { branch: "branch-2".into(), ..fork }, request(4, "", "renovate")];
    let read = Read { listed: Some(Listed { forge: Forge::Github, requests, more: false }), ..Read::default() };
    let page = page(&places, |repo| (repo == "one").then_some(&read), "");
    assert_eq!(page.repos.iter().map(|s| s.repo.repo.as_str()).collect::<Vec<_>>(), ["one", "two"], "two spaces of one repository are one section");
    let one = &page.repos[0];
    assert_eq!((page.needs.len(), one.open.len(), one.minor.len(), page.count), (1, 2, 1, 4));
    assert_eq!(page.needs[0].space, Some("b"));
    assert_eq!(one.open[0].space, None, "branch-1 is checked out in another repository");
    assert_eq!(one.open[1].space, None, "a fork's branch-2 is not yours");
}

#[test]
fn only_a_repository_that_was_read_is_said_to_have_nothing_open() {
    let places = [place("a", "one", "main")];
    let of = |read: Option<&Read>| quiet(&page(&places, |_| read, "").repos[0]);
    let listed = |requests| Read { listed: Some(Listed { forge: Forge::Github, requests, more: false }), ..Read::default() };
    let failed = |read| Read { problem: Some(Problem::Failed("no answer".into())), ..read };
    assert_eq!(of(None), None, "not read yet");
    assert_eq!(of(Some(&Read::default())), None, "read, and nothing came");
    assert_eq!(of(Some(&failed(listed(Vec::new())))), None, "what the read before listed may be old");
    assert_eq!(of(Some(&listed(Vec::new()))), Some(Quiet::NothingOpen));
    assert_eq!(of(Some(&listed(vec![OpenRequest { asked: true, ..request(1, "", "sam") }]))), Some(Quiet::AllAbove));
    assert_eq!(of(Some(&listed(vec![request(1, "", "sam")]))), None);
    assert_eq!(of(Some(&Read { merged_problem: Some("no answer".into()), ..listed(Vec::new()) })), None, "its card says what went wrong");
    assert_eq!(of(Some(&Read { problem: Some(Problem::NoForge), ..Read::default() })), Some(Quiet::NoForge));
}
