//! What the page lists and in what order. Pure data: who reads the forge is `lib.rs`.

use crate::checkout::local_branch;
use rundr_core::model::Model;
use rundr_forge::merged_requests::Merged;
use rundr_forge::open_requests::{Listed, OpenRequest};
use rundr_forge::{Checks, Review, reference};

/// Where an open request stands, the one thing its row says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// The person was asked to review it.
    ReviewAsked,
    Draft,
    ChecksFailing,
    Conflicts,
    ChangesRequested,
    Approved,
    InReview,
}

pub fn standing(q: &OpenRequest) -> Standing {
    let info = &q.info;
    if q.asked {
        Standing::ReviewAsked
    } else if info.draft {
        Standing::Draft
    } else if info.conflicts {
        Standing::Conflicts
    } else if info.checks == Checks::Failing {
        Standing::ChecksFailing
    } else if info.review == Review::ChangesRequested {
        Standing::ChangesRequested
    } else if info.review == Review::Approved {
        Standing::Approved
    } else {
        Standing::InReview
    }
}

/// A draft, or one a program opened: listed after the others, folded.
pub fn minor(q: &OpenRequest) -> bool {
    q.info.draft || q.bot && !q.asked
}

/// Whether it waits for the person: a review they were asked for, or their own that cannot go on.
pub fn needs_you(q: &OpenRequest) -> bool {
    !minor(q) && (q.asked || q.mine && matches!(standing(q), Standing::ChecksFailing | Standing::Conflicts | Standing::ChangesRequested))
}

/// A space whose folder is a checkout: the repository it is of (its common git folder), and the branch it is on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub space: String,
    pub repo: String,
    pub name: String,
    pub top: String,
    pub branch: Option<String>,
}

/// The checkouts of the spaces of this computer (`local`), in the order of the spaces.
pub fn places(model: &Model, local: impl Fn(&str) -> bool) -> Vec<Place> {
    model
        .spaces
        .iter()
        .filter(|sp| local(&sp.id))
        .filter_map(|sp| {
            let info = model.space_info(sp).filter(|i| !i.repo.is_empty() && !i.top.is_empty())?;
            Some(Place { space: sp.id.clone(), repo: info.repo.clone(), name: info.name.clone(), top: info.top.clone(), branch: info.branch.clone() })
        })
        .collect()
}

/// What was last read of a repository. A read that fails keeps what the one before it listed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Read {
    /// None: never listed, or on neither GitHub nor GitLab (`problem` says which).
    pub listed: Option<Listed>,
    /// Why the last read gave nothing.
    pub problem: Option<Problem>,
    /// What was merged lately; none until the page was in front for a round.
    pub merged: Option<Merged>,
    /// Why the last read of that gave nothing.
    pub merged_problem: Option<String>,
    /// When the read of it began, in ms.
    pub merged_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// Its `origin` is on neither GitHub nor GitLab: asking again changes nothing.
    NoForge,
    Failed(String),
}

/// One request as the page shows it.
#[derive(Clone, Debug)]
pub struct Item<'a> {
    pub repo: &'a Place,
    pub request: &'a OpenRequest,
    /// The space its branch is checked out in.
    pub space: Option<&'a str>,
}

pub struct Section<'a> {
    pub repo: &'a Place,
    /// None: not read yet.
    pub read: Option<&'a Read>,
    pub open: Vec<Item<'a>>,
    pub minor: Vec<Item<'a>>,
}

/// The page: what needs the person first, over every repository; then each repository with what is left of it. A request is listed once.
pub struct Page<'a> {
    pub needs: Vec<Item<'a>>,
    pub repos: Vec<Section<'a>>,
    /// Every request on the page.
    pub count: usize,
}

/// Why a repository has no card: there is one thing to say of it, and the page says it once for all of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quiet {
    /// It was read, and it has no open request.
    NothingOpen,
    /// Every open request of it is under "Needs you".
    AllAbove,
    /// It is on neither GitHub nor GitLab.
    NoForge,
}

/// Whether there is no more to say of a repository than a [`Quiet`]. One that was not read, or could not be, is never said to have nothing open.
pub fn quiet(s: &Section) -> Option<Quiet> {
    let read = s.read?;
    match read.problem {
        Some(Problem::NoForge) => return Some(Quiet::NoForge),
        Some(Problem::Failed(_)) => return None,
        None => {}
    }
    let listed = read.listed.as_ref()?;
    let merged = read.merged_problem.is_some() || read.merged.as_ref().is_some_and(|m| !m.requests.is_empty());
    if merged || listed.more || !s.open.is_empty() || !s.minor.is_empty() {
        return None;
    }
    Some(if listed.requests.is_empty() { Quiet::NothingOpen } else { Quiet::AllAbove })
}

/// Whether `q` answers a search: every word of it is in the title, the author, the repository, the branch or the number.
fn found(repo: &Place, q: &OpenRequest, query: &str) -> bool {
    let text = format!("{} {} {} {} {}", q.info.title, q.author, repo.name, q.branch, reference(&q.info)).to_lowercase();
    query.to_lowercase().split_whitespace().all(|w| text.contains(w))
}

pub fn page<'a>(places: &'a [Place], read: impl Fn(&str) -> Option<&'a Read>, query: &str) -> Page<'a> {
    let mut page = Page { needs: Vec::new(), repos: Vec::new(), count: 0 };
    for repo in places {
        if page.repos.iter().any(|s| s.repo.repo == repo.repo) {
            continue;
        }
        let read = read(&repo.repo);
        let mut section = Section { repo, read, open: Vec::new(), minor: Vec::new() };
        for request in read.and_then(|r| r.listed.as_ref()).map_or(&[][..], |l| &l.requests).iter().filter(|q| found(repo, q, query)) {
            let branch = local_branch(request);
            let space = places.iter().find(|p| p.repo == repo.repo && p.branch.as_deref() == Some(branch.as_str())).map(|p| p.space.as_str());
            let item = Item { repo, request, space };
            page.count += 1;
            if needs_you(request) {
                page.needs.push(item);
            } else if minor(request) {
                section.minor.push(item);
            } else {
                section.open.push(item);
            }
        }
        page.repos.push(section);
    }
    // Reviews others wait for, the one that has waited longest first; then the person's own.
    page.needs.sort_by_key(|i| (!i.request.asked, i.request.updated));
    page
}
