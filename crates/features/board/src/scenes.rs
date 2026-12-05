//! The scenes of the Board page (`board-…`, `perf-board`): the page over fixture snapshots built in [`crate::fixtures`], with no engine. The window puts two spaces with a terminal each under them
//! (`t1`, `t2`), pins the clock at [`crate::fixtures::NOW`] and opens the page.
//!
//! `board-narrow` is `board` for a narrow window: render it at a narrow size (`scripts/look.sh board --size 900x700`), where the detail stands under the list.

use rundr_kernel::registry::Area;
use rundr_ui::story::Registry;

use rundr_automations::boardfiles::BoardFiles;

use crate::{BoardScenes, fixtures};

pub fn register<H: BoardScenes>(r: &mut Registry<H>) {
    r.scene("board-empty", empty::<H>);
    r.scene("board", every_state::<H>);
    r.scene("board-stalled", stalled::<H>);
    r.scene("board-proposed", proposed::<H>);
    r.scene("board-places", places::<H>);
    r.scene("board-narrow", narrow::<H>);
    r.scene("board-off", engine_off::<H>);
    r.scene("board-hostile", hostile::<H>);
    r.scene("board-none", none_yet::<H>);
    r.area(Area { name: "board", about: "the Board page: every task and who holds it", paths: &["crates/features/board/", "app/src/hosts/board.rs", "app/src/scenes/board.rs"], scenes: &["board*"], stories: &[] });
}

/// A board with nothing on it: what it is and the command that starts it.
pub fn empty<H: BoardScenes>(s: &mut H) {
    s.scene_board(fixtures::empty(), false);
}

/// Every state: two holders in two spaces, one task held for the person, a chain that waits, labels, and the finished ones open.
pub fn every_state<H: BoardScenes>(s: &mut H) {
    s.scene_board(fixtures::every_state(), false);
    if let Some(page) = s.board_mut() {
        page.finished_open = true;
    }
}

/// A lease that ran out, a hold that waits for an approval, a terminal that is gone.
pub fn stalled<H: BoardScenes>(s: &mut H) {
    s.scene_board(fixtures::stalled(), false);
    if let Some(page) = s.board_mut() {
        page.selected = Some("5".to_owned());
    }
}

/// Tasks the agents proposed, waiting under Needs you with the commands that let them through (the first is selected), beside one a person let through and one an agent kept for itself.
pub fn proposed<H: BoardScenes>(s: &mut H) {
    s.scene_board(fixtures::proposed(), false);
    if let Some(page) = s.board_mut() {
        page.selected = Some("14".to_owned());
    }
}

/// What the claimed tasks changed in their worktrees, and two that touched the same files.
pub fn places<H: BoardScenes>(s: &mut H) {
    s.scene_board(fixtures::with_places(), false);
    if let Some(page) = s.board_mut() {
        page.selected = Some("3".to_owned());
    }
}

/// [`every_state`] with a claimed task selected, for a narrow window.
pub fn narrow<H: BoardScenes>(s: &mut H) {
    s.scene_board(fixtures::with_places(), false);
    if let Some(page) = s.board_mut() {
        page.selected = Some("5".to_owned());
    }
}

/// The engine is not running: its banner with the button that starts it, over what it last wrote.
pub fn engine_off<H: BoardScenes>(s: &mut H) {
    let mut files = fixtures::every_state();
    // The engine stopped two hours ago, and that is when the snapshot was written.
    if let Some(snapshot) = files.snapshot.as_mut() {
        std::sync::Arc::make_mut(snapshot).at = fixtures::NOW - 2 * fixtures::HOUR;
    }
    s.scene_board(files, true);
}

/// Text an agent wrote that is hostile to a row: long, with line breaks and a bidirectional override. The claimed one is selected, so its detail shows too.
pub fn hostile<H: BoardScenes>(s: &mut H) {
    s.scene_board(fixtures::hostile(), false);
    if let Some(page) = s.board_mut() {
        page.selected = Some("22".to_owned());
        page.finished_open = true;
    }
}

/// The engine has not written a snapshot yet.
pub fn none_yet<H: BoardScenes>(s: &mut H) {
    s.scene_board(BoardFiles::default(), false);
}

/// 300 tasks, every state in turn, for `rundr --scene perf-board --measure`.
pub fn stress<H: BoardScenes>(s: &mut H) {
    s.scene_board(fixtures::stress(300), false);
}
