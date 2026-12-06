//! The scenes of the Board page: the window of two spaces with a terminal each (`t1` in rundr, `t2` in herdr-core) at the instant the fixtures are drawn at, an in-process engine that runs, and the
//! board's files as the page's fixture says them. The scenes themselves are the feature's (`rundr_feature_board::scenes`).

use crate::state::Rundr;
use rundr_automations::boardfiles::BoardFiles;
use rundr_automations::engine::live::{EngineState, NotRunning};

/// The window, an engine of the scene's own, the board's files, and the page in front.
pub(crate) fn adopt(s: &mut Rundr, files: BoardFiles, engine_down: bool) {
    super::waiting(s);
    super::listing(s, rundr_feature_board::fixtures::terminals());
    s.activity_clock.pin(rundr_feature_board::fixtures::NOW as u64);
    super::automations::attach_engine(s, "board", false);
    if let Some(a) = s.automations.as_mut() {
        a.client.pretend_board(files);
        if engine_down {
            a.client.pretend(EngineState::NotRunning(NotRunning::Gone { pid: 4242, last_seen: rundr_feature_board::fixtures::ENGINE_LAST_SEEN }));
        }
    }
    s.poll_automations();
    let _ = s.toasts.take_queue();
    rundr_feature_board::open_board(s);
}
