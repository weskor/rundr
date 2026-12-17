//! Stories: the pieces of the Changes view and the Files pane, drawn by their own builders from the state of the scenes they belong to (`from`).

use super::{Ctx, Story};
use crate::change::ChangeView;
use rundr_feature_review::diff;
use rundr_feature_walkthrough::stepsview;
use rune::{El, col, el, row};
use rundr_ui::tokens::border::Borders as _;

pub const STORIES: &[Story] = &[
    Story::new("file-header", "Review", "A file\u{2019}s header: badge, name and folder, its status and counts", file_header).from("change-review"),
    Story::new("diff-rows", "Review", "Diff rows: added, removed, context, with the words that changed marked; a fold between hunks", diff_rows).from("change-review"),
    Story::new("diff-note", "Review", "A note on a line: the card under it, and the line it is on", diff_rows).from("change-notes"),
    Story::new("diff-thread", "Review", "A thread of the request\u{2019}s discussion under its line", diff_rows).from("change-discussion"),
    Story::new("change-bar-review", "Review", "The Changes view\u{2019}s one bar over Review at each width: 320 to 1200 (ten steps, each plan break among them)", change_bar).from("change-review"),
    Story::new("change-bar-walk", "Review", "The same bar over the Walkthrough\u{2019}s player", change_bar).from("change-walk"),
    Story::new("change-bar-overview", "Review", "The same bar over the Overview", change_bar).from("change-overview"),
    Story::new("step-row", "Review", "The Walkthrough\u{2019}s steps: the current one, the ones read, the rest", step_rows).from("change-read"),
    Story::new("tile", "Review", "The summary\u{2019}s tiles: Viewed, Seen not viewed, Not seen", summary).from("change-summary"),
    Story::new("tree-row", "Review", "The Files tree: a filter row, folders, files with git\u{2019}s letters, a selected row", tree).from("files-tree"),
    Story::new("find-bar", "Review", "The find bar over a terminal: field, count, steps, case, close", find_bar).from("term-find-matches"),
];

/// The front view of the scene, and its space.
fn front<'a>(ctx: &'a Ctx) -> Option<(&'a str, &'a ChangeView)> {
    let id = ctx.s.change_front()?;
    Some((id, ctx.s.changes.get(id)?))
}

/// A story whose scene did not make what it draws: a mistake of the story, so it fails (the test of every story finds it) and does not draw a note in its place.
fn missing(key: &str, what: &str) -> ! {
    panic!("story {key} needs {what}: its scene did not make it")
}

fn file_header(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
    let Some((space, _)) = front(ctx) else { missing("story-file-header", "a Changes view") };
    let one = |f: usize| row().key(format!("story-file-header-{f}")).w_full().child(diff::file_header(ctx.s, space, ctx.p, f, false));
    col().key("story-file-header").w(760.0).gap(8.0).child(one(0)).child(one(1))
}

fn diff_rows(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
    let Some((space, v)) = front(ctx) else { missing("story-diff-rows", "a Changes view") };
    col().key("story-diff").w(860.0).h(520.0).radius(ctx.k.radius.md).clip_rounded(ctx.k.radius.md).fill(ctx.p.bg_base).edge(ctx.p.border_muted).child(diff::column(ctx.s, v, space, ctx.p))
}

/// The bar of the front view at each width step, each in a box of that width: what the switch is, and what has given way.
fn change_bar(ctx: &Ctx, layer: &mut Vec<El>) -> El {
    let Some((space, v)) = front(ctx) else { missing("story-change-bar", "a Changes view") };
    let mut bars = col().key("story-change-bars").gap(12.0);
    for w in [320.0, 352.0, 400.0, 480.0, 560.0, 640.0, 760.0, 840.0, 1000.0, 1200.0] {
        let bar = crate::change::header::build_at(ctx.s, Some(v), space, layer, w);
        bars = bars.child(el().key(format!("story-change-bar-{w}")).w(w).radius(ctx.k.radius.md).clip_rounded(ctx.k.radius.md).fill(ctx.p.bg_base).edge(ctx.p.border_muted).child(bar));
    }
    bars
}

fn step_rows(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
    let Some((_, v)) = front(ctx) else { missing("story-step-rows", "a Changes view") };
    col().key("story-steps").w(320.0).h(480.0).radius(ctx.k.radius.md).clip_rounded(ctx.k.radius.md).edge(ctx.p.border_muted).child(stepsview::column(ctx.s, v, ctx.p))
}

fn summary(ctx: &Ctx, layer: &mut Vec<El>) -> El {
    let Some((_, v)) = front(ctx) else { missing("story-summary", "a Changes view") };
    layer.extend(rundr_feature_review::summary::dialog(ctx.s, v, ctx.p, None));
    el().key("story-summary").size(1.0, 1.0)
}

fn tree(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
    let Some(space) = rundr_feature_files::files_front(ctx.s).map(str::to_owned) else { missing("story-tree", "a Files pane") };
    let Some(pane) = ctx.s.files.panes.get(&space) else { missing("story-tree", "a Files pane") };
    col().key("story-tree").w(300.0).h(520.0).radius(ctx.k.radius.md).clip_rounded(ctx.k.radius.md).fill(ctx.p.bg_base).edge(ctx.p.border_muted).child(rundr_feature_files::treeview::column(ctx.s, pane, ctx.p, &space, 300.0, false))
}

fn find_bar(ctx: &Ctx, _layer: &mut Vec<El>) -> El {
    let Some(key) = ctx.s.safety.find.key.clone() else { missing("story-find-bar", "a terminal find") };
    let stage = el().key("story-find-stage").w_full().h_full().fill(ctx.p.bg_base);
    el().key("story-find-bar").w(640.0).h(120.0).radius(ctx.k.radius.md).clip_rounded(ctx.k.radius.md).edge(ctx.p.border_muted).child(rundr_feature_terminal_safety::with_bar(ctx.s, &key, stage))
}
