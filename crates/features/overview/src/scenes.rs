//! The scenes of the Overview (`rundr --scene change-overview…`): the Change view of the three-commit change in Overview mode over a request that is fixed data (a scene calls no forge). Each is a
//! variant of the window's state, which the window builds (`OverviewHost::scene_overview`: it owns the model of spaces and the request watcher these scenes put data in).

use crate::OverviewHost;
use rundr_kernel::host::SceneHost;
use rundr_ui::story::Registry;

/// Which Overview scene the window is put in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    /// A merge request with its description, labels, reviewers and checks of four stages and every status, failing first, over the commits.
    Failing,
    /// `Failing` with every check passing: the Checks section is its heading and one summary line.
    Passing,
    /// `Failing` after an event: the state row shows the event's words.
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

fn scene<H: OverviewHost>(s: &mut H, which: Scene) {
    s.scene_overview(which);
}

fn failing<H: OverviewHost>(s: &mut H) {
    scene(s, Scene::Failing);
}

fn passing<H: OverviewHost>(s: &mut H) {
    scene(s, Scene::Passing);
}

fn tell<H: OverviewHost>(s: &mut H) {
    scene(s, Scene::Tell);
}

fn no_request<H: OverviewHost>(s: &mut H) {
    scene(s, Scene::NoRequest);
}

fn discussion<H: OverviewHost>(s: &mut H) {
    scene(s, Scene::Discussion);
}

fn caveats<H: OverviewHost>(s: &mut H) {
    scene(s, Scene::Caveats);
}

fn diagram<H: OverviewHost>(s: &mut H) {
    scene(s, Scene::Diagram);
}

fn rich<H: OverviewHost>(s: &mut H) {
    scene(s, Scene::Rich);
}

pub fn register<H: OverviewHost + SceneHost>(r: &mut Registry<H>) {
    r.scene("change-overview", failing::<H>);
    r.scene("change-overview-passing", passing::<H>);
    r.scene("change-overview-tell", tell::<H>);
    r.scene("change-overview-none", no_request::<H>);
    r.scene("change-discussion-overview", discussion::<H>);
    r.scene("change-caveats-overview", caveats::<H>);
    r.scene("change-overview-diagram", diagram::<H>);
    r.scene("overview-rich", rich::<H>);
}
