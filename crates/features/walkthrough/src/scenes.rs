//! The scenes of the Walkthrough (`rundr --scene change-walk…`, `change-read…`, `change-generating` and the others of `look.sh walkthrough`, and the instructions' dialog): each is a variant of the window's state,
//! which the window builds (`WalkScenes::scene`: it owns the model of spaces, the fixtures' views and the request watcher these scenes put data in).

use crate::WalkScenes;
use rundr_kernel::host::SceneHost;
use rundr_ui::story::Registry;

/// Which Walkthrough scene the window is put in: the scene's name, in camel case.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    ChangeSpacesSteps,
    ChangeSteps,
    ChangeStepsSeen,
    ChangeWalk,
    ChangeWalkSummary,
    ChangeWalkFile,
    ChangeWalkLook,
    ChangeWalkRich,
    ChangeRest,
    ChangeRead,
    ChangeReadNarrow,
    ChangeReadRest,
    ChangeReadDiagram,
    ChangeReadDiagramWide,
    ChangeReadDiagramBad,
    ChangeReadDiagramCap,
    ChangeReadDiagramMany,
    ChangeReadAgent,
    ChangeStaleWalk,
    ChangeGenerating,
    ChangePlan,
    ChangeAuthFailed,
    ChangeReplaceConfirm,
    ChangeInstructions,
    ChangeReadFirst,
    ChangeReadLook,
    ChangeReadMap,
    ChangeWalkRegenerating,
    ChangeWalkInstructions,
    ChangeInstructionsDialog,
    ReadRichCard,
    ReadRichFacts,
    ReadRichBad,
    ReadRichMany,
}

/// Lists the scenes.
pub fn register<H: WalkScenes + SceneHost>(r: &mut Registry<H>) {
    r.scene("change-spaces-steps", |s: &mut H| s.scene(Scene::ChangeSpacesSteps));
    r.scene("change-steps", |s: &mut H| s.scene(Scene::ChangeSteps));
    r.scene("change-steps-seen", |s: &mut H| s.scene(Scene::ChangeStepsSeen));
    r.scene("change-walk", |s: &mut H| s.scene(Scene::ChangeWalk));
    r.scene("change-walk-summary", |s: &mut H| s.scene(Scene::ChangeWalkSummary));
    r.scene("change-walk-file", |s: &mut H| s.scene(Scene::ChangeWalkFile));
    r.scene("change-walk-look", |s: &mut H| s.scene(Scene::ChangeWalkLook));
    r.scene("change-walk-rich", |s: &mut H| s.scene(Scene::ChangeWalkRich));
    r.scene("change-rest", |s: &mut H| s.scene(Scene::ChangeRest));
    r.scene("change-read", |s: &mut H| s.scene(Scene::ChangeRead));
    r.scene("change-read-narrow", |s: &mut H| s.scene(Scene::ChangeReadNarrow));
    r.scene("change-read-rest", |s: &mut H| s.scene(Scene::ChangeReadRest));
    r.scene("change-read-diagram", |s: &mut H| s.scene(Scene::ChangeReadDiagram));
    r.scene("change-read-diagram-wide", |s: &mut H| s.scene(Scene::ChangeReadDiagramWide));
    r.scene("change-read-diagram-bad", |s: &mut H| s.scene(Scene::ChangeReadDiagramBad));
    r.scene("change-read-diagram-cap", |s: &mut H| s.scene(Scene::ChangeReadDiagramCap));
    r.scene("change-read-diagram-many", |s: &mut H| s.scene(Scene::ChangeReadDiagramMany));
    r.scene("change-read-agent", |s: &mut H| s.scene(Scene::ChangeReadAgent));
    r.scene("change-stale-walk", |s: &mut H| s.scene(Scene::ChangeStaleWalk));
    r.scene("change-generating", |s: &mut H| s.scene(Scene::ChangeGenerating));
    r.scene("change-plan", |s: &mut H| s.scene(Scene::ChangePlan));
    r.scene("change-auth-failed", |s: &mut H| s.scene(Scene::ChangeAuthFailed));
    r.scene("change-replace-confirm", |s: &mut H| s.scene(Scene::ChangeReplaceConfirm));
    r.scene("change-instructions", |s: &mut H| s.scene(Scene::ChangeInstructions));
    r.scene("change-read-first", |s: &mut H| s.scene(Scene::ChangeReadFirst));
    r.scene("change-read-look", |s: &mut H| s.scene(Scene::ChangeReadLook));
    r.scene("change-read-map", |s: &mut H| s.scene(Scene::ChangeReadMap));
    r.scene("change-walk-regenerating", |s: &mut H| s.scene(Scene::ChangeWalkRegenerating));
    r.scene("change-walk-instructions", |s: &mut H| s.scene(Scene::ChangeWalkInstructions));
    r.scene("change-instructions-dialog", |s: &mut H| s.scene(Scene::ChangeInstructionsDialog));
    r.scene("read-rich-card", |s: &mut H| s.scene(Scene::ReadRichCard));
    r.scene("read-rich-facts", |s: &mut H| s.scene(Scene::ReadRichFacts));
    r.scene("read-rich-bad", |s: &mut H| s.scene(Scene::ReadRichBad));
    r.scene("read-rich-many", |s: &mut H| s.scene(Scene::ReadRichMany));
}
