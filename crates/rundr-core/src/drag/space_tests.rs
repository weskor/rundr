//! A space's row dragged over the list: where it may land and what a release does. The list is a checkout `a` with two worktrees, a checkout `b` and a space `c`;
//! each row is 28 tall from y 0, with no gap.

use super::hit::hit_test;
use super::{FolderRow, Geometry, Indicator, Intent, Source, SpaceRow};

fn list() -> Geometry {
    let row = |space: &str, y: f32, parent: Option<&str>| SpaceRow { space: space.into(), rect: [0.0, y, 240.0, 28.0], accepts: true, parent: parent.map(str::to_owned), folder: None };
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

/// Two rows in no folder (`a`, `b`), then folder `f` with `c`, folder `g` with `d`, and `h`, which is empty; heads are 24 tall, rows 28.
fn foldered() -> Geometry {
    let row = |space: &str, y: f32, folder: Option<&str>| SpaceRow { space: space.into(), rect: [0.0, y, 240.0, 28.0], accepts: true, parent: None, folder: folder.map(str::to_owned) };
    let head = |folder: &str, y: f32| FolderRow { folder: folder.into(), rect: [0.0, y, 240.0, 24.0], accepts: true };
    Geometry { spaces: vec![row("a", 0.0, None), row("b", 28.0, None), row("c", 80.0, Some("f")), row("d", 132.0, Some("g"))], folders: vec![head("f", 56.0), head("g", 108.0), head("h", 160.0)], ..Geometry::default() }
}

/// A space goes into a folder on its head, or beside a row that is in it; the end of one folder and the start of the next are two places. A folder goes between folders, never among loose rows.
#[test]
fn a_space_lands_in_a_folder_by_its_head_or_beside_its_rows_and_a_folder_among_the_folders() {
    let into = |space: &str, folder: &str| Some(Intent::JoinFolder { space: space.into(), folder: folder.into() });
    let folder = |id: &str, target: &str, before: bool| Some(Intent::MoveFolder { folder: id.into(), target: target.into(), before });
    let space = |id: &str| Source::Space { space: id.into() };
    let head = |id: &str| Source::Folder { folder: id.into() };
    let table: &[(Source, f32, Option<Intent>)] = &[
        (space("a"), 60.0, into("a", "f")),
        (space("a"), 170.0, into("a", "h")),
        (space("c"), 60.0, None),
        (space("c"), 120.0, into("c", "g")),
        (space("b"), 85.0, go("b", "c", true)),
        (space("b"), 100.0, go("b", "c", false)),
        (space("b"), 135.0, go("b", "d", true)),
        (space("b"), 50.0, None),
        (space("c"), 50.0, go("c", "b", false)),
        (space("c"), 100.0, None),
        (space("a"), 50.0, go("a", "b", false)),
        (head("f"), 140.0, folder("f", "h", true)),
        (head("g"), 60.0, folder("g", "f", true)),
        (head("f"), 180.0, folder("f", "h", false)),
        (head("f"), 100.0, None),
        (head("g"), 10.0, None),
    ];
    for (source, y, intent) in table {
        assert_eq!(hit_test(source, &foldered(), [100.0, *y], None).intent, *intent, "{source:?} dragged to y {y}");
    }
}
