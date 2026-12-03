//! Stories: the window's tools (`toolbox`): the rewind scrubber over a recorded stretch with a jump in it, a tip card, "Search in files", and the dictation mic in its phases.

use super::{Ctx, Story, states};
use crate::state::{Overlay, Rundr};
use crate::toolbox::dictation::{self, Phase, Problem};
use crate::toolbox::find_files::{Find, Run};
use crate::toolbox::tips::{self, Tip};
use rundr_explain::find::{Backend, Done, GrepMatch};
use rune::{Cx, El, Env, Runtime, Tx, el, text};
use rundr_ui::tokens::border::Borders as _;
use std::sync::Arc;

pub const STORIES: &[Story] = &[
    Story::new("rewind", "Tools", "Rewind: the window frozen over its last minute, what moved outlined, a jump in red on the track", rewind).setup(open_rewind),
    Story::new("tip-card", "Tools", "A tip card: one thing rundr can do, its button and \u{201c}Don\u{2019}t show tips\u{201d}", tip_card).setup(show_tip),
    Story::new("find-in-files", "Tools", "Search in files: results grouped by file, line previews, the matches lit, the three switches", find_in_files).setup(open_find),
    Story::new("dictation-mic", "Tools", "Dictation: the mic idle, listening, transcribing, and a failure that says what to do", dictation_mic),
];

// ---- rewind ---------------------------------------------------------------------------------------------------------------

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

fn open_rewind(s: &mut Rundr) {
    s.settings.dev_rewind = true;
    let clip = demo_clip();
    // The scrubber stands on the frame of the jump with the stretch after it selected, as a person would have it.
    s.toolbox.rewind.show_clip(clip.clone());
    if let Some(scrub) = s.toolbox.rewind.scrub_mut()
        && let Some(k) = (0..clip.len()).find(|k| clip.has_jump(*k))
    {
        scrub.seek(k + 8, false);
        scrub.seek(k, true);
        scrub.set_note("The card blips down a line right after it lands");
    }
}

fn rewind(ctx: &Ctx, layer: &mut Vec<El>) -> El {
    // What was recorded is drawn where it was (window points) under the scrubber: the layer's first element.
    let p = ctx.p;
    layer.push(
        el()
            .key("story-rewind-window")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .child(text("Assistant").key("story-rewind-title").absolute(48.0, 120.0).font(opencode_ui::style::UI).color(p.faint))
            .child(el().key("story-rewind-card").absolute(48.0, REST_Y).size(360.0, 76.0).radius(crate::tokens::radius::CARD).fill(p.layer1).edge(p.border_muted).child(text("Working").font(opencode_ui::style::UI_MED).color(p.text).key("t")))
            .child(el().key("story-rewind-still").absolute(480.0, 120.0).size(200.0, 40.0).radius(crate::tokens::radius::CONTROL).fill(p.layer2)),
    );
    crate::toolbox::rewind::overlay(ctx.s, p, layer);
    el().key("story-rewind").size(1.0, 1.0)
}

// ---- a tip ----------------------------------------------------------------------------------------------------------------

fn show_tip(s: &mut Rundr) {
    tips::force(s, Tip::SearchFiles);
}

fn tip_card(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
    el().key("story-tip").size(360.0, 28.0).child(text("Tips come as a toast, at most one a day").font(opencode_ui::style::UI).color(ctx.p.muted))
}

// ---- search in files ------------------------------------------------------------------------------------------------------

fn hit(path: &str, line: u32, text: &str, needle: &str) -> GrepMatch {
    let at = text.find(needle).unwrap_or(0);
    let word = at..at + needle.len();
    GrepMatch { path: path.to_owned(), line, col: at as u32 + 1, text: text.to_owned(), spans: vec![word] }
}

fn open_find(s: &mut Rundr) {
    let hits = vec![
        hit("crates/rundr-explain/src/find.rs", 41, "pub struct GrepOptions {", "Grep"),
        hit("crates/rundr-explain/src/find.rs", 168, "    pub fn grep(repo: &Path, head: &Sha, query: &str, opts: GrepOptions)", "grep"),
        hit("crates/rundr-explain/src/find.rs", 196, "    pub fn grep_worktree(repo: &Path, query: &str, opts: GrepOptions)", "grep"),
        hit("app/src/change/files.rs", 262, "    pub fn change_grep_open(&mut self, n: usize, tx: &mut Tx) {", "grep"),
        hit("app/src/change/next/grep.rs", 3, "//! The repository search (`space g`, the command `change.grep`, `Panel::Grep`)", "grep"),
        hit("README.md", 88, "The Changes view has a repository grep: `space g`.", "grep"),
    ];
    let done = Done { backend: Backend::Rg, truncated: false, timed_out: false, cancelled: false };
    s.toolbox.find = Find::ended("rundr", "/home/dev/rundr".into(), "grep", hits, Run::Done(done));
    s.toolbox.find.case = false;
    s.open_overlay(Overlay::FindFiles);
}

fn find_in_files(ctx: &Ctx, layer: &mut Vec<El>) -> El {
    crate::toolbox::find_view::dialog(ctx.s, ctx.k, layer);
    el().key("story-find").size(1.0, 1.0)
}

// ---- dictation ------------------------------------------------------------------------------------------------------------

fn dictation_mic(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
    let (s, k) = (ctx.s, ctx.k);
    let phases: Vec<(&str, Phase)> = vec![
        ("idle", Phase::Idle),
        ("starting", Phase::Listening { attempt: 1, ready: false, hold: None }),
        ("listening", Phase::Listening { attempt: 1, ready: true, hold: None }),
        ("transcribing", Phase::Transcribing { attempt: 1, stopped: 0.0 }),
        ("failed: Hex is not running", Phase::Failed(Problem::of(dictation::hex::NOT_RUNNING))),
    ];
    states(ctx, "story-dictation", phases.into_iter().map(|(label, phase)| (label, dictation::mic_in(s, k, &phase))).collect())
}

