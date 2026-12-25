//! The notices (see `notices`): one chip each in the sub-bar and never a band under the header, a popover with the sentence and the button, two chips
//! that become one where the sub-bar has no room, and nothing that starts a run or a send by a key.

use rundr_change::refresh::{Newer, drift::State};
use super::tests::{runtime, scene};
use crate::state::Rundr;
use rune::{ElementInfo, Runtime};

fn frames(rt: &mut Runtime<Rundr>) {
    rt.invalidate();
    for _ in 0..6 {
        rt.frame(1.0 / 60.0);
    }
}

fn keyed<'a>(els: &'a [ElementInfo], key: &str) -> Vec<&'a ElementInfo> {
    els.iter().filter(|e| e.key.as_deref() == Some(key) && !e.exiting).collect()
}

fn has(rt: &Runtime<Rundr>, key: &str) -> bool {
    !keyed(&rt.elements(), key).is_empty()
}

fn tap(rt: &mut Runtime<Rundr>, key: &str) {
    let els = rt.elements();
    let r = keyed(&els, key)[0].rect;
    let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    for _ in 0..6 {
        rt.frame(1.0 / 60.0);
    }
}

/// The stale walkthrough's scene (the walkthrough written for an earlier range, in Review) with newer commits on top: two notices.
fn two(size: (f32, f32)) -> Runtime<Rundr> {
    let mut s = scene("notices-two", "change-stale-walk");
    s.changes.get_mut("sp1").unwrap().subject.range = State::behind(Newer { base: "0".repeat(40), head: "f".repeat(40), commits: 4 });
    // The Walkthrough says the old walkthrough in its step list; Review has the chips.
    s.changes.get_mut("sp1").unwrap().mode = rundr_change::Mode::Review;
    let mut rt = runtime(s, size);
    frames(&mut rt);
    rt
}

#[test]
fn regenerate_in_the_popover_opens_the_replace_dialog_and_is_out_of_the_keyboard_s_reach_and_space_r_only_opens_the_popover() {
    let mut rt = two((1280.0, 800.0));
    // `space r` (the action behind it): opens the popover and starts nothing.
    rt.state.change_notices_open_act();
    frames(&mut rt);
    assert!(rt.state.changes.notices.is_open() && has(&rt, "change-rewrite"));
    assert!(!rt.state.changes["sp1"].lesson.generation.running() && rt.state.over.overlays.is_empty());
    let button = keyed(&rt.elements(), "change-rewrite")[0].focusable;
    assert!(!button, "Regenerate is a press, never a key: it is not a Tab stop");
    // The press is the ordinary Regenerate: a walkthrough is there, so the dialog asks before anything is replaced.
    tap(&mut rt, "change-rewrite");
    assert!(!rt.state.changes.notices.is_open(), "the popover goes first");
    assert!(!rt.state.over.overlays.is_empty(), "the Regenerate walkthrough dialog");
    assert!(!rt.state.changes["sp1"].lesson.generation.running(), "nothing runs until its Danger button");
    // Without notices `space r` does nothing.
    let mut s = scene("notices-none", "change-review");
    s.change_notices_open_act();
    assert!(!s.changes.notices.is_open());
}

