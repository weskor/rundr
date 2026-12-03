//! The walkthrough's diagram panned by the keys, the wheel and a drag, in a window narrower than 768 points (`app/tests/change.rs` has the harness: `Script`, `big`,
//! `offset`). They run at 352 wide, where the card is the 344 they were written for, because a window under 768 has no sidebar beside the card.

use super::*;

#[test]
fn diagram2_on_the_real_11_node_file_the_first_node_is_out_of_the_stage_until_the_pan_keys_bring_it_in_and_zero_sends_the_view_back() {
    // A window where the drawing is larger than its stage both ways (a stage 344 x 430 over a drawing of 724 x 540): 352 wide leaves the card 344 (a window under 768 has no sidebar beside it: this was 620 with one) and the
    // steps' rail folded, so the column is 342 wide as it was beside the rail in 900; 1237 tall is the 1200 it was and the 37 points the header's second
    // row and the strip's control take.
    let size = "352x1237";
    let mut s = Script::new();
    to_the_last_step(&mut s);
    let before = s.tree_run(WALK_FILE, &big(size));
    let (stage, first) = (before.rect("walk-stage"), before.rect("node-cli"));
    assert!(before.has("walk-pan"), "a diagram larger than its stage is in a scroll viewport");
    assert!(!inside(first, stage) && first[0] < stage[0], "the step's own view has the first node out of the stage, to its left: {first:?} in {stage:?}");
    assert!(!before.has("walk-recentre"), "and offers nothing while it is where the step put it");
    // Three presses of shift-h: 192 points to the left.
    s.shifted("H").shifted("H").shifted("H").wait(0.3);
    let panned = s.tree_run(WALK_FILE, &big(size));
    let (stage, first) = (panned.rect("walk-stage"), panned.rect("node-cli"));
    assert!(inside(first, stage), "after the keys the first node is in the stage: {first:?} in {stage:?}");
    assert!(near(offset(&panned)[0], offset(&before)[0] - 192.0), "{:?} from {:?}", offset(&panned), offset(&before));
    assert!(panned.has("walk-recentre"), "and the button is there, the step's focus being partly out of the stage");
    let help = panned.with_key("walk-recentre")[0]["help"].as_str().unwrap_or_default().to_owned();
    assert_eq!(help, "Recentre 0", "its tooltip says what it is and its key");
    // `0` goes to the step's focus (the last step's two nodes, whole in the stage), and the button goes.
    s.key("0").wait(1.0);
    let back = s.tree_run(WALK_FILE, &big(size));
    let stage = back.rect("walk-stage");
    assert!(inside(back.rect("node-undock"), stage) && inside(back.rect("node-record"), stage), "the step's focus is in the stage");
    assert_eq!(offset(&back), offset(&before), "and it is the step's own view");
    assert!(!back.has("walk-recentre") && !inside(back.rect("node-cli"), stage));
}

#[test]
fn diagram2_the_pan_keys_move_the_drawing_64_points_and_the_other_ones_do_the_same_the_other_way() {
    let mut s = Script::new();
    to_the_last_step(&mut s);
    let first = s.tree_run(WALK_FILE, &big("352x837"));
    let start = offset(&first);
    let end = [first.rect("diagram")[2] - first.rect("walk-stage")[2], first.rect("diagram")[3] - first.rect("walk-stage")[3]];
    assert!(start[0] > 64.0 && start[1] > 0.0 && end[0] > 64.0 && end[1] > 64.0, "a drawing larger than the stage both ways: {start:?} of {end:?}");
    let hold = |v: f64, to: f64, end: f64| (v + to).clamp(0.0, end);
    // shift-h shows what is to the left (the offset shrinks) and shift-l brings it back; shift-k and shift-j the same up and down.
    s.shifted("H").wait(0.3);
    let left = offset(&s.tree_run(WALK_FILE, &big("352x837")));
    assert!(near(left[0], hold(start[0], -64.0, end[0])) && near(left[1], start[1]), "{left:?} from {start:?}");
    s.shifted("L").wait(0.3);
    let right = offset(&s.tree_run(WALK_FILE, &big("352x837")));
    assert!(near(right[0], start[0]) && near(right[1], start[1]), "{right:?}");
    s.shifted("K").wait(0.3);
    let up = offset(&s.tree_run(WALK_FILE, &big("352x837")));
    assert!(near(up[1], hold(start[1], -64.0, end[1])) && near(up[0], start[0]), "{up:?}");
    s.shifted("J").shifted("J").shifted("J").wait(0.3);
    let down = offset(&s.tree_run(WALK_FILE, &big("352x837")));
    assert!(near(down[1], end[1]) && near(down[0], start[0]), "shift-j goes as far as the end and no further: {down:?}");
    s.shifted("L").shifted("L").shifted("L").shifted("L").wait(0.3);
    let right = offset(&s.tree_run(WALK_FILE, &big("352x837")));
    assert!(near(right[0], end[0]), "and shift-l: {right:?}");
}

#[test]
fn diagram2_dragging_the_background_and_the_wheel_move_the_drawing_both_ways_and_stop_at_its_ends() {
    let mut s = Script::new();
    to_the_last_step(&mut s);
    let first = s.tree_run(WALK_FILE, &big("352x837"));
    let start = offset(&first);
    // The drag starts in the middle of the stage (the drawing's own middle is out of it, to the left, over the rail).
    let stage = first.rect("walk-stage");
    let mid = [stage[0] + stage[2] / 2.0, stage[1] + stage[3] / 2.0];
    let t = s.t;
    // The drawing goes with the pointer: 60 to the right and 50 down shows what was above and to the left.
    s.push(json!({ "t": t, "type": "drag", "x": mid[0], "y": mid[1], "dx": 60, "dy": 50, "dur": 0.3 })).wait(0.5);
    let dragged = s.tree_run(WALK_FILE, &big("352x837"));
    let moved = offset(&dragged);
    assert!(near(moved[0], start[0] - 60.0) && near(moved[1], start[1] - 50.0), "{moved:?} from {start:?}");
    assert!(dragged.has("walk-recentre"), "and it is away from the step's focus");
    // The wheel moves it the same way (a positive delta shows what is above), on one axis and then the other (a trackpad moves the axis it starts on).
    let t = s.t;
    s.push(json!({ "t": t, "type": "wheel", "key": "walk-stage", "dx": 20, "dy": 0 })).wait(0.5);
    let wheeled = offset(&s.tree_run(WALK_FILE, &big("352x837")));
    assert!(near(wheeled[0], moved[0] - 20.0) && near(wheeled[1], moved[1]), "{wheeled:?} from {moved:?}");
    let t = s.t;
    s.push(json!({ "t": t, "type": "wheel", "key": "walk-stage", "dx": 0, "dy": 10 })).wait(0.5);
    let wheeled = offset(&s.tree_run(WALK_FILE, &big("352x837")));
    assert!(near(wheeled[0], moved[0] - 20.0) && near(wheeled[1], moved[1] - 10.0), "{wheeled:?} from {moved:?}");
    // A long drag stops where the drawing does.
    let t = s.t;
    s.push(json!({ "t": t, "type": "drag", "x": mid[0], "y": mid[1], "dx": 5000, "dy": 5000, "dur": 0.3 })).wait(0.5);
    let end = s.tree_run(WALK_FILE, &big("352x837"));
    assert!(near(offset(&end)[0], 0.0) && near(offset(&end)[1], 0.0), "held to the start: {:?}", offset(&end));
    let (stage, d) = (end.rect("walk-stage"), end.rect("diagram"));
    assert!(d[0] <= stage[0] + 0.5 && d[0] + d[2] >= stage[0] + 48.0 && d[1] + d[3] >= stage[1] + 48.0, "the drawing is not dragged out of view");
}

/// The pan tests above ran at 620 wide, which left the card 336 inside its margins; a window under 768 has no sidebar beside the card, so they run at 352, where the card is
/// the same 336. At the old 620 the window is narrow all the same: the drawer's toggle is in the titlebar in place of the sidebar, shut, and the stage has the room the
/// sidebar took (the window is 268 wider than the 352 one and so is the stage), so the drawing overhangs it sideways by 120 points, not 388: the pan tests' precondition
/// (larger than the stage by far) is the 352 window's.
#[test]
fn diagram2_at_the_old_620_wide_window_the_drawer_stands_in_for_the_sidebar_and_the_stage_has_the_room_it_took() {
    let mut s = Script::new();
    to_the_last_step(&mut s);
    let (small, old) = (s.tree_run(WALK_FILE, &big("352x1237")), s.tree_run(WALK_FILE, &big("620x1237")));
    for (size, run) in [(352.0, &small), (620.0, &old)] {
        assert!(run.has("titlebar-sidebar-toggle") && !run.has("sidebar") && !run.has("drawer"), "{size}: the toggle is in the titlebar, no sidebar is beside the card and the drawer is shut");
        assert_eq!(run.rect("work")[2], size, "{size}: the work column is the whole window");
    }
    let ((s_small, d_small), (s_old, d_old)) = ((small.rect("walk-stage"), small.rect("diagram")), (old.rect("walk-stage"), old.rect("diagram")));
    assert!(near(s_old[2] - s_small[2], 268.0), "the stage has the 268 points the window gained: {s_small:?} then {s_old:?}");
    assert!(near(d_small[2] - s_small[2], 388.13) && near(d_old[2] - s_old[2], 120.13), "the drawing overhangs the stage by 388 points at 352 and by 120 at 620: {d_small:?} in {s_small:?}, {d_old:?} in {s_old:?}");
}

#[test]
fn diagram2_a_pan_by_hand_holds_while_the_step_does_and_a_step_whose_focus_is_not_whole_puts_the_view_back() {
    // A window where the drawing is larger than its stage both ways (a stage 344 x 430 over a drawing of 724 x 540; 352 x 1237 as above): the first step's
    // excerpt is short, so the stage takes the spare of the panel, up to 55 % of the column: about 430 points, in a window 937 tall.
    let size = "352x937";
    // The step's own view of the third step.
    let third = offset(&Script::new().key("l").key("l").wait(1.0).tree_run(WALK_FILE, &big(size)));
    // Panned down a press at the first step (the focus is the top nodes, so the view is away from it), left for a good while: it holds.
    // (The first step's own view, before any press: the stage is 5 pt shorter than it was since the excerpt's head grew to 40, so the view starts a little down.)
    let own = offset(&Script::new().wait(1.0).tree_run(WALK_FILE, &big(size)));
    let mut s = Script::new();
    s.shifted("J").wait(3.0);
    let held = s.tree_run(WALK_FILE, &big(size));
    assert!(near(offset(&held)[1], own[1] + 64.0), "{:?} from {own:?}", offset(&held));
    assert!(held.has("walk-recentre"), "away from the first step's focus");
    // The next step's focus is whole in the stage where the view is: it does not move, and nothing is offered.
    s.key("l").wait(1.0);
    let kept = s.tree_run(WALK_FILE, &big(size));
    assert!(near(offset(&kept)[1], own[1] + 64.0) && !kept.has("walk-recentre"), "{:?}", offset(&kept));
    // At the second step panned down to the end of the drawing (540 less the stage's 373, 5 less than it was with the excerpt's head at 35: its excerpt is longer than the first step's, so the stage has less of the panel's spare): its focus is no longer whole, the button shows.
    let mut s = Script::new();
    s.key("l").wait(1.0).shifted("J").shifted("J").wait(0.3);
    let away = s.tree_run(WALK_FILE, &big(size));
    assert!(near(offset(&away)[1], 166.6) && away.has("walk-recentre"), "{:?}", offset(&away));
    // A new step puts the view where that step has it, whatever was done by hand, and the button goes.
    s.key("l").wait(1.0);
    let arrived = s.tree_run(WALK_FILE, &big(size));
    assert_eq!(offset(&arrived), third, "the third step's own view");
    assert!(!arrived.has("walk-recentre"));
    // And `0` at the second step goes back to its focus: the view leaves where the hand put it and the button goes.
    let mut s = Script::new();
    s.key("l").wait(1.0).shifted("J").shifted("J").wait(0.3).key("0").wait(1.0);
    let zero = s.tree_run(WALK_FILE, &big(size));
    assert!(near(offset(&zero)[1], 73.0), "the second step's focus is centred: {:?}", offset(&zero));
    assert!(!zero.has("walk-recentre"));
}

