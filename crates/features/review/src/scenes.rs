//! The scenes of Review and of the Changes view's sources and states (`rundr --scene change-review`, `change-notes`, `change-commits`, `since-…` and the others of `look.sh changes`): each is a variant of the window's
//! state, which the window builds (`ReviewScenes::scene`: it owns the model of spaces, the fixtures' views, the request watcher and the agents these scenes put data in).

use crate::ReviewScenes;
use rundr_kernel::host::SceneHost;
use rundr_ui::story::Registry;

/// Which Review scene the window is put in: the scene's name, in camel case.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    ChangeReview,
    ChangeTree,
    ChangeSpaces,
    ChangeSpacesHidden,
    ChangeWrap,
    ChangeSplit,
    ChangeTicks,
    ChangeEmpty,
    ChangeLoading,
    ChangeNotes,
    ChangeCompose,
    ChangeSummary,
    ChangeSummaryRich,
    ChangeSummaryLook,
    ChangeStale,
    ChangeChips,
    ChangeCommits,
    ChangeUncommitted,
    ChangeKinds,
    ChangeTestsHidden,
    ChangeCaveats,
    ChangeCaveatsReview,
    ChangeRequest,
    ChangeDiscussion,
    ChangeDiscussionSplit,
    ChangeTabBehind,
    ChangeGit,
    ChangeAsk,
    ChangeAskAgents,
    ChangeSendReview,
    ChangeMenu,
    ChangeNotesPop,
    ChangeFiles,
    ChangeFilePicker,
    ChangeBuffer,
    ChangeGrep,
    ChangeConfirm,
    ChangeAgents,
    ChangeKindsReview,
    ChangeTreeMenu,
    ChangeFailed,
    ChangeRemote,
    ChangeToasts,
    SinceStopped,
    SinceLook,
    SinceNothing,
    SinceCapped,
    SinceMenu,
    SinceMenuNone,
}

/// Lists the scenes.
pub fn register<H: ReviewScenes + SceneHost>(r: &mut Registry<H>) {
    r.scene("change-review", |s: &mut H| s.scene(Scene::ChangeReview));
    r.scene("change-tree", |s: &mut H| s.scene(Scene::ChangeTree));
    r.scene("change-spaces", |s: &mut H| s.scene(Scene::ChangeSpaces));
    r.scene("change-spaces-hidden", |s: &mut H| s.scene(Scene::ChangeSpacesHidden));
    r.scene("change-wrap", |s: &mut H| s.scene(Scene::ChangeWrap));
    r.scene("change-split", |s: &mut H| s.scene(Scene::ChangeSplit));
    r.scene("change-ticks", |s: &mut H| s.scene(Scene::ChangeTicks));
    r.scene("change-empty", |s: &mut H| s.scene(Scene::ChangeEmpty));
    r.scene("change-loading", |s: &mut H| s.scene(Scene::ChangeLoading));
    r.scene("change-notes", |s: &mut H| s.scene(Scene::ChangeNotes));
    r.scene("change-compose", |s: &mut H| s.scene(Scene::ChangeCompose));
    r.scene("change-summary", |s: &mut H| s.scene(Scene::ChangeSummary));
    r.scene("change-summary-rich", |s: &mut H| s.scene(Scene::ChangeSummaryRich));
    r.scene("change-summary-look", |s: &mut H| s.scene(Scene::ChangeSummaryLook));
    r.scene("change-stale", |s: &mut H| s.scene(Scene::ChangeStale));
    r.scene("change-chips", |s: &mut H| s.scene(Scene::ChangeChips));
    r.scene("change-commits", |s: &mut H| s.scene(Scene::ChangeCommits));
    r.scene("change-uncommitted", |s: &mut H| s.scene(Scene::ChangeUncommitted));
    r.scene("change-kinds", |s: &mut H| s.scene(Scene::ChangeKinds));
    r.scene("change-tests-hidden", |s: &mut H| s.scene(Scene::ChangeTestsHidden));
    r.scene("change-caveats", |s: &mut H| s.scene(Scene::ChangeCaveats));
    r.scene("change-caveats-review", |s: &mut H| s.scene(Scene::ChangeCaveatsReview));
    r.scene("change-request", |s: &mut H| s.scene(Scene::ChangeRequest));
    r.scene("change-discussion", |s: &mut H| s.scene(Scene::ChangeDiscussion));
    r.scene("change-discussion-split", |s: &mut H| s.scene(Scene::ChangeDiscussionSplit));
    r.scene("change-tab-behind", |s: &mut H| s.scene(Scene::ChangeTabBehind));
    r.scene("change-git", |s: &mut H| s.scene(Scene::ChangeGit));
    r.scene("change-ask", |s: &mut H| s.scene(Scene::ChangeAsk));
    r.scene("change-ask-agents", |s: &mut H| s.scene(Scene::ChangeAskAgents));
    r.scene("change-send-review", |s: &mut H| s.scene(Scene::ChangeSendReview));
    r.scene("change-menu", |s: &mut H| s.scene(Scene::ChangeMenu));
    r.scene("change-notes-pop", |s: &mut H| s.scene(Scene::ChangeNotesPop));
    r.scene("change-files", |s: &mut H| s.scene(Scene::ChangeFiles));
    r.scene("change-file-picker", |s: &mut H| s.scene(Scene::ChangeFilePicker));
    r.scene("change-buffer", |s: &mut H| s.scene(Scene::ChangeBuffer));
    r.scene("change-grep", |s: &mut H| s.scene(Scene::ChangeGrep));
    r.scene("change-confirm", |s: &mut H| s.scene(Scene::ChangeConfirm));
    r.scene("change-agents", |s: &mut H| s.scene(Scene::ChangeAgents));
    r.scene("change-kinds-review", |s: &mut H| s.scene(Scene::ChangeKindsReview));
    r.scene("change-tree-menu", |s: &mut H| s.scene(Scene::ChangeTreeMenu));
    r.scene("change-failed", |s: &mut H| s.scene(Scene::ChangeFailed));
    r.scene("change-remote", |s: &mut H| s.scene(Scene::ChangeRemote));
    r.scene("change-toasts", |s: &mut H| s.scene(Scene::ChangeToasts));
    r.scene("since-stopped", |s: &mut H| s.scene(Scene::SinceStopped));
    r.scene("since-look", |s: &mut H| s.scene(Scene::SinceLook));
    r.scene("since-nothing", |s: &mut H| s.scene(Scene::SinceNothing));
    r.scene("since-capped", |s: &mut H| s.scene(Scene::SinceCapped));
    r.scene("since-menu", |s: &mut H| s.scene(Scene::SinceMenu));
    r.scene("since-menu-none", |s: &mut H| s.scene(Scene::SinceMenuNone));
}
