//! The scenes of rewind (`tools-rewind`) and its story: the window recording its frames, and the scrubber over a clip with a jump in it. The scratch window under the recorder
//! is the story's own (`Demo`), so nothing of the machine is in the clip.

use crate::RewindHost;
use rundr_kernel::host::SceneHost;
use rundr_ui::story::Ctx;
use rundr_ui::tokens::border::Borders as _;
use rune::{Cx, El, Env, Runtime, Tx, el, text};
use std::sync::Arc;

/// What a scene of rewind needs of the window.
pub trait Scene: RewindHost + SceneHost {}

impl<T: RewindHost + SceneHost> Scene for T {}

/// The window with the scrubber open (Developer: Frame rewind on, `app.rewind` pressed): over a clip that is the story's own, since a scene has recorded nothing.
pub fn rewind<H: Scene>(s: &mut H) {
    s.scene_from("split");
    open_rewind(s);
}

/// The window the stretch was recorded in.
const VIEWPORT: (f32, f32) = (1280.0, 800.0);
/// Where the card rests and how far it is thrown for one frame.
const REST_Y: f32 = 220.0;
const BLIP: f32 = 18.0;

/// What the scratch window under the recorder draws: a card and its title at `y`.
struct Demo {
    y: f32,
}

fn demo_view(s: &Demo, _: &mut Cx<Demo>) -> El {
    el()
        .size(VIEWPORT.0, VIEWPORT.1)
        .child(el().key("story-rewind-title").absolute(48.0, 120.0).size(120.0, 20.0))
        .child(el().key("story-rewind-card").absolute(48.0, s.y).size(360.0, 76.0))
        .child(el().key("story-rewind-still").absolute(480.0, 120.0).size(200.0, 40.0))
}

/// A stretch of the scratch window's frames: a card slides in, sits, and, just after it settles, is thrown down 18 pt for one frame and back: the glitch nobody can point at once it is gone.
pub fn demo_clip() -> Arc<rune::rewind::Clip> {
    let rewind = rune::rewind::Rewind::new();
    let mut rt = Runtime::new(Demo { y: 40.0 }, demo_view, VIEWPORT, Env::new(true, 1.0));
    rt.frame(0.0);
    let handle = rewind.clone();
    rt.update(move |_, tx: &mut Tx| tx.record_rewind(Some(&handle)));
    rt.frame(1.0 / 60.0);
    let at = |rt: &mut Runtime<Demo>, y: f32| {
        rt.update(move |s, tx: &mut Tx| {
            s.y = y;
            tx.instant();
        });
        rt.frame(1.0 / 60.0);
    };
    for i in 1..=12 {
        at(&mut rt, 40.0 + (REST_Y - 40.0) * (1.0 - (1.0 - i as f32 / 12.0).powi(2)));
    }
    for _ in 0..30 {
        at(&mut rt, REST_Y);
    }
    at(&mut rt, REST_Y + BLIP);
    for _ in 0..16 {
        at(&mut rt, REST_Y);
    }
    rewind.freeze()
}

/// The story's state: the scrubber over the demo clip.
pub fn open_rewind<H: RewindHost>(s: &mut H) {
    s.settings_mut().dev_rewind = true;
    let clip = demo_clip();
    // The scrubber stands on the frame of the jump with the stretch after it selected, as a person would have it.
    s.rewind_mut().show_clip(clip.clone());
    if let Some(scrub) = s.rewind_mut().scrub_mut()
        && let Some(k) = (0..clip.len()).find(|k| clip.has_jump(*k))
    {
        scrub.seek(k + 8, false);
        scrub.seek(k, true);
        scrub.set_note("The card blips down a line right after it lands");
    }
}

pub fn rewind_story<H: RewindHost + 'static>(ctx: &Ctx<H>, layer: &mut Vec<El>) -> El {
    // What was recorded is drawn where it was (window points) under the scrubber: the layer's first element.
    let p = ctx.p;
    layer.push(
        el()
            .key("story-rewind-window")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .child(text("Assistant").key("story-rewind-title").absolute(48.0, 120.0).font(opencode_ui::style::UI).color(p.faint))
            .child(el().key("story-rewind-card").absolute(48.0, REST_Y).size(360.0, 76.0).radius(rundr_ui::tokens::radius::CARD).fill(p.layer1).edge(p.border_muted).child(text("Working").font(opencode_ui::style::UI_MED).color(p.text).key("t")))
            .child(el().key("story-rewind-still").absolute(480.0, 120.0).size(200.0, 40.0).radius(rundr_ui::tokens::radius::CONTROL).fill(p.layer2)),
    );
    crate::overlay(ctx.s, p, layer);
    el().key("story-rewind").size(1.0, 1.0)
}
