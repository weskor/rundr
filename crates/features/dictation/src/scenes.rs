//! The scenes of dictation (`tools-dictation-*`) and its story: the window with dictation on and Hex running, the machine put in a phase. A scene has no Hex: the machine is forced and
//! where Hex is pinned, so a render reads nothing of the computer it runs on.

use crate::hex::NOT_RUNNING;
use crate::{DictationHost, Phase, Presence, Problem, mic_in};
use rundr_kernel::host::SceneHost;
use rundr_ui::story::{Ctx, states};
use rune::El;

/// What a scene of dictation needs of the window.
pub trait Scene: DictationHost + SceneHost {}

impl<T: DictationHost + SceneHost> Scene for T {}

/// The window with dictation on and Hex running; the machine is put in `phase`.
fn dictating<H: Scene>(s: &mut H, phase: Phase) {
    s.scene_from("split");
    s.settings_mut().dictation = true;
    s.dictation_mut().pin(Presence::Running);
    s.dictation_mut().force(phase);
}

pub fn idle<H: Scene>(s: &mut H) {
    dictating(s, Phase::Idle);
}

pub fn listening<H: Scene>(s: &mut H) {
    dictating(s, Phase::Idle);
    // It began where the keyboard is, as a real one does (a recording that began elsewhere ends).
    let place = s.keyboard_place();
    s.dictation_mut().force(Phase::Listening { attempt: 1, ready: true, since: 0.0, held: None, place });
}

pub fn transcribing<H: Scene>(s: &mut H) {
    dictating(s, Phase::Transcribing { attempt: 1, stopped: 0.0 });
}

pub fn failed<H: Scene>(s: &mut H) {
    dictating(s, Phase::Failed(Problem::of(NOT_RUNNING)));
}

/// Hex is not on this computer: no mic.
pub fn missing<H: Scene>(s: &mut H) {
    dictating(s, Phase::Idle);
    s.dictation_mut().pin(Presence::Missing);
}

/// The mic in each of its phases, side by side.
pub fn dictation_mic<H: DictationHost + 'static>(ctx: &Ctx<H>, _layer: &mut Vec<El>) -> El {
    let (s, k) = (ctx.s, ctx.k);
    let phases: Vec<(&str, Phase)> = vec![
        ("idle", Phase::Idle),
        ("starting", Phase::Listening { attempt: 1, ready: false, since: 0.0, held: None, place: None }),
        ("listening", Phase::Listening { attempt: 1, ready: true, since: 0.0, held: None, place: None }),
        ("transcribing", Phase::Transcribing { attempt: 1, stopped: 0.0 }),
        ("failed: Hex is not running", Phase::Failed(Problem::of(NOT_RUNNING))),
    ];
    states(ctx, "story-dictation", phases.into_iter().map(|(label, phase)| (label, mic_in(s, k, &phase))).collect())
}
