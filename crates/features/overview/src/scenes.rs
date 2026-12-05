//! The scenes of the Overview (`rundr --scene change-overview…`): the Change view of the three-commit change in Overview mode over a request that is fixed data (a scene calls no forge). Each is a
//! variant of the window's state, which the window builds (`OverviewScenes::scene_overview`: it owns the model of spaces and the request watcher these scenes put data in).

use crate::OverviewScenes;
use rundr_kernel::host::SceneHost;
use rundr_ui::story::Registry;

/// Which Overview scene the window is put in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    /// A merge request with its description, labels, reviewers and checks of four stages and every status, failing first, over the commits.
    Failing,
    /// `Failing` with every check passing: the Checks section is its heading and one summary line.
    Passing,
    /// `Passing` after an event: the Request section's "Last event" row shows its words.
    Tell,
    /// A branch that has no open request: the change is named by its first commit.
    NoRequest,
    /// The Discussion section lists the seven threads, the ones that wait for an answer first.
    Discussion,
    /// The checks cut at the page the forge gave: caveat marks on the Checks heading.
    Caveats,
    /// A description that holds diagrams: a flowchart, a sequence diagram and a block that is not a diagram.
    Diagram,
    /// A description with generated `ui` blocks in it.
    Rich,
}

fn scene<H: OverviewScenes>(s: &mut H, which: Scene) {
    s.scene_overview(which);
}

fn failing<H: OverviewScenes>(s: &mut H) {
    scene(s, Scene::Failing);
}

fn passing<H: OverviewScenes>(s: &mut H) {
    scene(s, Scene::Passing);
}

fn tell<H: OverviewScenes>(s: &mut H) {
    scene(s, Scene::Tell);
}

fn no_request<H: OverviewScenes>(s: &mut H) {
    scene(s, Scene::NoRequest);
}

fn discussion<H: OverviewScenes>(s: &mut H) {
    scene(s, Scene::Discussion);
}

fn caveats<H: OverviewScenes>(s: &mut H) {
    scene(s, Scene::Caveats);
}

fn diagram<H: OverviewScenes>(s: &mut H) {
    scene(s, Scene::Diagram);
}

fn rich<H: OverviewScenes>(s: &mut H) {
    scene(s, Scene::Rich);
}

pub fn register<H: OverviewScenes + SceneHost>(r: &mut Registry<H>) {
    r.scene("change-overview", failing::<H>);
    r.scene("change-overview-passing", passing::<H>);
    r.scene("change-overview-tell", tell::<H>);
    r.scene("change-overview-none", no_request::<H>);
    r.scene("change-discussion-overview", discussion::<H>);
    r.scene("change-caveats-overview", caveats::<H>);
    r.scene("change-overview-diagram", diagram::<H>);
    r.scene("overview-rich", rich::<H>);
}
