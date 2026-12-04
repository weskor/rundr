//! A space's row dragged over the list: where it may land and what a release does. The list is a checkout `a` with two worktrees, a checkout `b` and a space `c`;
//! each row is 28 tall from y 0, with no gap.

use super::hit::hit_test;
use super::{Geometry, Indicator, Intent, Source, SpaceRow};

fn list() -> Geometry {
    let row = |space: &str, y: f32, parent: Option<&str>| SpaceRow { space: space.into(), rect: [0.0, y, 240.0, 28.0], accepts: true, parent: parent.map(str::to_owned) };
    Geometry { spaces: vec![row("a", 0.0, None), row("a1", 28.0, Some("a")), row("a2", 56.0, Some("a")), row("b", 84.0, None), row("c", 112.0, None)], ..Geometry::default() }
}

fn drag(space: &str, y: f32) -> (Option<Intent>, Option<f32>) {
    let hit = hit_test(&Source::Space { space: space.into() }, &list(), [100.0, y], None);
    (hit.intent, hit.indicator.map(|i| match i {
        Indicator::RowLine { y, .. } => y,
        other => panic!("a space shows a line between rows, not {other:?}"),
    }))
}

fn go(space: &str, target: &str, before: bool) -> Option<Intent> {
    Some(Intent::MoveSpace { space: space.into(), target: target.into(), before })
}

/// A checkout is lifted with its worktrees and lands between the blocks of its level; a worktree lands among its checkout's; nothing else lights, and a release there does nothing.
#[test]
fn a_space_lands_between_the_blocks_of_its_own_level_and_nowhere_else() {
    // (what is dragged, the pointer's y, the intent, the line's y)
    let table: &[(&str, f32, Option<Intent>, Option<f32>)] = &[
        ("a", 100.0, go("a", "c", true), Some(112.0)),
        ("a", 130.0, go("a", "c", false), Some(140.0)),
        ("a", 40.0, None, None),
        ("a", 90.0, None, None),
        ("a", 400.0, None, None),
        ("c", 4.0, go("c", "a", true), Some(0.0)),
        ("c", 80.0, go("c", "b", true), Some(84.0)),
        ("b", 10.0, go("b", "a", true), Some(0.0)),
        ("a2", 30.0, go("a2", "a1", true), Some(28.0)),
        ("a1", 75.0, go("a1", "a2", false), Some(84.0)),
        ("a1", 40.0, None, None),
        ("a1", 100.0, None, None),
        ("a1", 10.0, None, None),
        ("a2", 90.0, None, None),
    ];
    for (space, y, intent, line) in table {
        assert_eq!(drag(space, *y), (intent.clone(), *line), "{space} dragged to y {y}");
    }
}

#[test]
fn a_pointer_beside_the_list_and_a_list_that_takes_no_space_are_no_target() {
    let source = Source::Space { space: "a".into() };
    assert!(hit_test(&source, &list(), [400.0, 100.0], None).intent.is_none());
    let mut closed = list();
    closed.spaces.iter_mut().for_each(|r| r.accepts = false);
    assert!(hit_test(&source, &closed, [100.0, 100.0], None).intent.is_none());
}
