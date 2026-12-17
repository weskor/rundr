//! The Walkthrough mode of the Changes view: a lesson over the change, read (the Read layout: one page a step, its excerpts, the notes under their lines) or played (the Play layout: the narration, the code
//! pane and the figure), its steps and rest, the figures it draws, and what makes one: the run of the model CLI and the person's own instructions for it.
//!
//! What this crate is: the layouts' own state ([`View`] for each view, [`State`] for the window), their keys and polls, how they are drawn, the generation's driver and its dialog, and the scenes. What
//! it reads is the model (`rundr_change::Change`: the lesson, the player's clock, the coverage). What belongs to the window, or to Review, is asked through [`WalkHost`]: the keyboard's focus, the
//! speech, the menus, the cards under a line of code and showing a step's code in Review.
//!
//! The crate depends on the model, the UI foundation and the vendored OpenCode crates, and on no other feature.

#![forbid(unsafe_code)]

mod poses;
pub mod bar;
pub mod diagram;
pub mod excerpt;
pub mod excerpt_kit;
pub mod generate;
pub mod host;
pub mod instructions;
pub mod layout;
pub mod pan;
pub mod plan;
pub mod play;
pub mod playback;
pub mod read;
pub mod readview;
pub mod rest;
pub mod scenes;
pub mod speech;
pub mod stale;
pub mod state;
pub mod states;
pub mod stepsview;
pub mod view;
pub mod walkview;

use rundr_change::Change;
use rundr_change::host::ChangeHost;
use rundr_kernel::command::{Arg, cmd, opt, req, unkeyed};
use rundr_kernel::registry::Area;
use rundr_ui::story::Registry;
pub use host::{Voice, WalkDialogs, WalkHost, WalkReview, WalkScenes, WalkSpeech, WalkViews};
pub use state::State;
pub use view::View;

/// The Change view of a host.
pub type CV<H> = Change<<H as ChangeHost>::Views>;

/// The traits whose methods the Walkthrough's files (and the window that composes it) call: import it with `use rundr_feature_walkthrough::prelude::*`.
/// The extension traits whose methods the window calls on its state and on a view (the host traits themselves are the window's to import where it implements them: two features' hosts share method names).
pub mod traits {
    pub use crate::excerpt::ExcerptExt;
    pub use crate::generate::GenerateActs;
    pub use crate::instructions::InstructionsActs;
    pub use crate::pan::{PanActs, PanExt};
    pub use crate::plan::PlanActs;
    pub use crate::play::PlayActs;
    pub use crate::playback::{PlaybackActs, PlaybackExt};
    pub use crate::read::{ReadActs, ReadExt};
    pub use crate::rest::{RailExt, RestActs, RestActs2};
    pub use crate::stale::StaleActs;
    pub use crate::stepsview::StepsviewActs;
    pub use rundr_change::Views as _;
}

/// Everything the crate's own files use: the traits and the host.
pub mod prelude {
    pub use crate::traits::*;
    pub use crate::excerpt::ExcerptExt;
    pub use crate::generate::GenerateActs;
    pub use crate::instructions::InstructionsActs;
    pub use crate::pan::{PanActs, PanExt};
    pub use crate::plan::PlanActs;
    pub use crate::play::PlayActs;
    pub use crate::playback::{PlaybackActs, PlaybackExt};
    pub use crate::read::{ReadActs, ReadExt};
    pub use crate::rest::{RailExt, RestActs, RestActs2};
    pub use crate::stale::StaleActs;
    pub use crate::stepsview::StepsviewActs;
    pub use crate::{CV, WalkHost, WalkViews};
    pub use rundr_change::host::Place;
    pub use rundr_change::{Change, Views as _};
}

const SPACE: &[Arg] = &[opt("space")];
const CONFIRMED: &[Arg] = &[opt("confirmed")];
const TO: &[Arg] = &[req("to")];

/// Lists the feature: its commands and their palette entries, its scenes and its `look.sh` areas.
pub fn register<H: WalkScenes + rundr_kernel::host::SceneHost>(r: &mut Registry<H>) {
    r.poses_from(poses::POSES);
    scenes::register(r);
    r.area(Area { name: "diagrams", about: "the walkthrough's diagrams: the stage, the pan, the caps", paths: &["crates/features/walkthrough/src/diagram", "crates/features/walkthrough/src/pan.rs", "crates/rundr-ui/src/mermaid"], scenes: &["*-read-diagram*", "*-overview-diagram"], stories: &[] });
    r.area(Area {
        name: "walkthrough",
        about: "the walkthrough: player, steps, read, rest, generating, stale and failed",
        paths: &["crates/features/walkthrough/", "crates/rundr-change/src/walk", "crates/rundr-change/src/steps.rs", "crates/rundr-change/src/rest.rs", "crates/rundr-change/src/generate", "crates/rundr-change/src/plan", "app/src/speech/"],
        scenes: &["change-walk*", "change-read*", "change-rest", "change-steps*", "change-spaces-steps", "change-generating", "change-plan", "change-stale-walk", "change-auth-failed", "change-replace-confirm", "read-rich-*"],
        stories: &[],
    });
    r.command(cmd("change.instructions", SPACE, "Open the dialog for the walkthrough instructions of a space's repository (default: the selected space), your own text for how its walkthroughs are written: emphasis and ordering only, never the layout or which files are covered. It is kept in rundr's own folder, never in the repository, and replaces the global instructions of the Settings page for this repository. No key is bound to it; nothing here makes a walkthrough."));
    r.command(unkeyed("change.generate", CONFIRMED, "In the Change view: make the walkthrough of the change with claude (a subscription login). With one already there it asks first; it is replaced only if the new one passes its checks. No key is bound to it.").destroying());
    r.command(cmd("change.walk", TO, "In the Walkthrough: \"layout\" (the layout of Walkthrough mode, Read or Play; `v`; \"layout-read\" and \"layout-play\" choose one; remembered), \"map\" (the Read layout's Map opens or folds; `d`, remembered), \"steps\" (the steps' dropdown where the card is too narrow for the rail; `s`), \"up\" and \"down\" (the arrows: a step inside the list the Read page's cursor is in; in the player they scroll the code), \"play\" (play or pause; in Read, speak the step or pause it, where the system speaks), \"next\" and \"previous\" step (in Read, page), \"replay\" the step, \"faster\" and \"slower\" (\"speed\": the next speed), \"mute\" (speak the narration or not; `m` does it in the player), \"open\" the step in Review (in Read, what has the cursor: an excerpt, an also-file), \"pan-left\", \"pan-right\", \"pan-up\" and \"pan-down\" (move the diagram 64 points when it is larger than its stage), \"recentre\" (back to the step's focus), \"code-grow\" and \"code-shrink\" (the code panel three rows taller or shorter; `=` and `-`) and \"code-auto\" (the code panel as the layout gives it, `\\`); in Review \"here\": back to the step that owns the hunk under the cursor."));
    r.palette("Walkthrough instructions for this repository\u{2026}", "change.instructions", Some("change.close"));
    r.palette("Generate walkthrough", "change.generate", Some("change.instructions"));
    r.palette("Toggle Read and Play layout", "change.walk:layout", Some("change.discussion"));
    r.palette("Read layout", "change.walk:layout-read", Some("change.walk:layout"));
    r.palette("Play layout", "change.walk:layout-play", Some("change.walk:layout-read"));
    r.palette("Toggle the map in the Read layout", "change.walk:map", Some("change.walk:layout-play"));
}
