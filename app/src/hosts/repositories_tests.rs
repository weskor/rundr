//! Review on the Repositories page, in process: a checkout that was made becomes a space of its own with its Changes view in Review, over a real client of the fake core. The checkout itself is
//! `crates/features/repositories`'s (against real git), what is read of the forges `rundr_forge::open_requests`'s.

use crate::state::{Host, Rundr};
use rundr_core::fake::{self, Options};
use rundr_core::model::FolderInfo;
use rundr_feature_repositories::{self as repositories, RepositoriesHost, checkout::Ready};
use rundr_testkit::tmp::Tmp;
use rune::{AppSpec, Tx};

#[test]
fn a_requests_checkout_opens_as_a_space_in_review_and_one_that_failed_opens_nothing_and_says_why() {
    let home = Tmp::new("repositories");
    rundr_settings::set_test_home(home.to_path_buf());
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), || unreachable!("given its state"), crate::views::view));
    let mut s = Rundr::new(Host { handle: app.handle() });
    (crate::scenes::table().iter().find(|(n, _)| *n == "repositories").expect("the scene").1)(&mut s);
    let (core, _fake) = fake::start(Options::default()).expect("a fake core");
    s.link.core = Some(core);
    s.link.documents.entry(String::new()).or_default().available = true;
    let place = s.repository_places().remove(0);
    let request = s.repositories().first_request(&place.repo).expect("the scene's");
    let (spaces, tx) = (s.model.spaces.len(), &mut Tx::default());

    repositories::ended(&mut s, &request, Err("The branch could not be fetched".into()), tx);
    assert_eq!((s.model.spaces.len(), s.page_front()), (spaces, true), "the page stays, nothing opened");
    assert!(s.toasts.take_queue().iter().any(|t| t.body.contains("could not be fetched")));

    let folder = home.join("fix").to_string_lossy().into_owned();
    let info = FolderInfo { top: folder.clone(), branch: Some(request.branch.clone()), repo: place.repo.clone(), linked: true, ..Default::default() };
    repositories::ended(&mut s, &request, Ok(Ready { folder: folder.clone(), info: Some(info), note: None }), tx);
    let space = s.model.active_space().expect("a space").clone();
    assert_eq!((s.model.spaces.len(), space.folder.as_str(), s.page_front()), (spaces + 1, folder.as_str(), false));
    assert_eq!(s.change_front(), Some(space.id.as_str()), "its Changes view is in front");
    assert_eq!(s.changes.get(&space.id).expect("a view").mode, rundr_change::Mode::Review);

    // Open, for a request whose branch a space has: that space, no other.
    repositories::toggle(&mut s);
    repositories::review(&mut s, &place, &request, Some("sp2"), tx);
    assert_eq!((s.model.active.as_deref(), s.change_front(), s.model.spaces.len()), (Some("sp2"), Some("sp2"), spaces + 1));
}
