//! The scenes of a newer rundr: what the feature shows with a version that no server was asked for.

use crate::{Phase, UpdatesHost};
use rundr_kernel::host::SceneHost;

const NEW: &str = "0.2.0";

fn set<H: UpdatesHost>(s: &mut H, phase: Phase) {
    let u = s.updates_mut();
    u.phase = phase;
    u.version = "0.1.0".into();
    u.looked = Some(crate::engine::now() - 5 * 60_000);
    u.notes = [
        "Right-click a file in Changes to open it in your editor.",
        "The sidebar remembers which folders you folded.",
        "Walkthroughs of large changes open twice as fast.",
        "Fixed: a notification could open the wrong terminal after a restart.",
    ]
    .map(str::to_owned)
    .to_vec();
}

/// A version is ready: the row over the footer.
pub fn ready<H: UpdatesHost + SceneHost>(s: &mut H) {
    s.scene_from("side-agents");
    set(s, Phase::Ready { version: NEW.into() });
}

/// The row was pressed.
pub fn dialog<H: UpdatesHost + SceneHost>(s: &mut H) {
    ready(s);
    s.updates_dialog(true);
}

/// This copy cannot replace itself.
pub fn elsewhere<H: UpdatesHost + SceneHost>(s: &mut H) {
    ready(s);
    set(s, Phase::Elsewhere { version: NEW.into() });
    s.updates_dialog(true);
}

/// The states Settings › Updates shows, by the end of their scene's name: the window opens its page over one (`settings-updates-…`).
pub fn settings<H: UpdatesHost>(s: &mut H, state: &str) {
    set(s, match state {
        "fetching" => Phase::Fetching { version: NEW.into(), share: 0.42 },
        "ready" => Phase::Ready { version: NEW.into() },
        "failed" => Phase::Failed { why: "GitHub could not be reached. rundr tries again later".into() },
        "own" => Phase::OwnBuild,
        _ => Phase::Current,
    });
}
