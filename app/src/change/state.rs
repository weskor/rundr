//! What the window keeps for the Changes views, as one value of `Rundr`: the views by space, and what no one view owns (the loads counted, the text fields, the popovers, the chips of the sidebar's rows, the sends and the walkthrough plan).

use super::ChangeView;
use std::collections::HashMap;
use std::ops::{Deref, DerefMut};

/// The views derefs to the map of the views by space (`changes.get(space)`): that is what most of the window asks of it.
pub struct Changes {
    /// The Change views, by space (`change`): only for spaces on this computer, made when one is opened.
    pub views: HashMap<String, ChangeView>,
    /// Counts the loads of Change views: an answer for an older one is dropped.
    pub loads: u64,
    /// What Review keeps for the window: the text fields, the popovers, the review being sent (`rundr-feature-review`).
    pub review: rundr_feature_review::State,
    /// The sub-bar's notices popover (see `change::notices`): closed, or open for a space (`change::notices::popover`).
    pub notices: rundr_change::notices::popover::State,
    /// When the cursor of the Change view last moved and is not saved yet (`Tx::clock`).
    pub dirty: Option<f64>,
    /// What a space shows on its sidebar row of the change it has a session for, where its Change view is not open
    /// (`rundr_change::Chip`): read again off the UI thread each time its folder was looked at (`change_looks`).
    pub chips: HashMap<String, rundr_change::Chip>,
    /// How many times each folder (as `folder_for` names it) of this computer has been looked at by `folders`: bumped by every answer,
    /// which comes when a commit, a checkout or a fetch moved the repository, and as the periodic look. A chip older than it is read again.
    pub looks: HashMap<String, u64>,
    /// What the Walkthrough keeps for the window: the Play divider's drag, the failure card's details, the plan of a run, the generator's environment, the instructions (`rundr-feature-walkthrough`).
    pub walk: rundr_feature_walkthrough::State,
}

impl Default for Changes {
    fn default() -> Changes {
        Changes {
            views: HashMap::new(),
            loads: 0,
            review: rundr_feature_review::State { poster: send_poster(), ..Default::default() },
            notices: Default::default(),
            dirty: None,
            chips: HashMap::new(),
            looks: HashMap::new(),
            walk: rundr_feature_walkthrough::State { generate_env: super::seams::claude_env(), ..Default::default() },
        }
    }
}

impl Deref for Changes {
    type Target = HashMap<String, ChangeView>;

    fn deref(&self) -> &Self::Target {
        &self.views
    }
}

impl DerefMut for Changes {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.views
    }
}

/// What does the sending: the real one calls `glab`; a scene holds one that touches nothing (it calls no forge, and a script can press the buttons: `RUNDR_SEND_OUTCOME`), and the window's own tests one that
/// refuses.
fn send_poster() -> rundr_change::send::Poster {
    if cfg!(test) {
        rundr_change::send::refuses
    } else if crate::scenes::requested() {
        rundr_feature_review::send::scene_post
    } else {
        rundr_change::send::post
    }
}
