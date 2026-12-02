//! The Change view's header, two rows on the same 14 pt padding and 12 pt gaps as every other row of the card; the glyph at either end of a row is on the 14 pt line (the picker and the close button hang 6 pt out of the padding, the sub-bar's tools 4).
//!
//! Row 1 (`change-header`, 44 pt) is what is being read and how: the source picker, the request's number, the change's label and title, the mode
//! switch and the close button. Nothing else lives there, so it holds at the narrowest window: the name group is the one thing that gives way
//! (the title leaves first, then the label; never as a bare `…`, see [`name_shows`]) and the picker, the request and the controls never vanish.
//!
//! Row 2 (`change-subbar`, 28 pt, `layer_01`, under it the card's `change-rule`) is quiet: at the left the figures of the current mode
//! (`change-subbar-figures`, one measure each and nothing another mode repeats: Walkthrough the steps done, Review the files viewed with the lines and hunks in
//! its tooltip and what the change is compared with, the Overview the request's state words; a caveat mark by each figure that is partial, see
//! [`super::caveat`]), then the notices (`change-notices-chips`: newer commits, a walkthrough that is out of date, files changed on disk, the request's other
//! target branch; one chip each, or `2 notices` where there is no room, each opening a popover with its button, see [`super::notices`]), and at the right
//! the mode's tools (`change-subbar-tools`: Review has the file jump, the file tree and Diff options, Walkthrough Regenerate where a walkthrough exists). The
//! figures shrink with an ellipsis; the chips and the tools never do. The Overview has no tools, in a bar of the same height, so nothing jumps as the mode changes.

use super::layout::{self, band, control, space, ty};
use super::view::commits_text;
use super::{ChangeView, Load, Mode, caveat, commitpick, request};
use crate::state::Rundr;
use crate::views;
use rune::{El, Tx, el, row, text};
use rune_kit::{ControlSize, IconButton, IconButtonVariant, Kit, SegmentedControl, State};
use rune_theme_opencode::icons as ic;
use rundr_explain::coverage::is_countable;
use serde_json::json;

/// Row 1's height.
pub(super) const ROW_H: f32 = band::HEADER;
/// The sub-bar's height.
pub(super) const SUBBAR_H: f32 = band::SUBBAR;
/// The size of the buttons in the sub-bar: 24 pt, in the 28 pt bar.
pub(super) const TOOL: ControlSize = ControlSize::Regular;
const PAD: f32 = space::INSET;
/// An icon button of the sub-bar: `TOOL` is `Regular`, 24 pt.
const TOOL_W: f32 = control::REGULAR;
const GAP: f32 = space::MD;
/// The mode switch's width and the close button's side.
const MODE_W: f32 = layout::MODE_W;
const CLOSE_W: f32 = control::LARGE;
/// How far the close button's box hangs out of the row's padding to the right: its box ends at card - 8 and its glyph at card - 14.
const CLOSE_TRAIL: f32 = space::LINE;
/// How far the sub-bar's tools hang out of the padding: the last 24 pt button's glyph (4 inside its box) ends at card - 14.
const TOOLS_TRAIL: f32 = space::XS;
/// The card's own 1 pt border, either side.
const BORDER: f32 = 2.0 * space::HAIR;
/// The least the label and the title are given, in points: what they are cut to with an ellipsis, never less. The title's is 16 characters of
/// `ui_medium` and its ellipsis (the test `the_title_gets_at_least_sixteen_characters`), so that even at 1000 pt it says what the change is.
const LABEL_MIN: f32 = 72.0;
const TITLE_MIN: f32 = 112.0;
/// The least a figure is given in the sub-bar before it is cut to nothing.
const FIGURE_MIN: f32 = 56.0;
/// The gap between the label and the title.
const NAME_GAP: f32 = space::SM;

/// What of the name group is drawn, by the room it has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Name {
    /// Nothing: the room is less than the label's least.
    Hidden,
    /// The label, cut with an ellipsis where it is long.
    Label,
    /// The title alone, cut with an ellipsis where it is long (its tooltip has the label).
    Title,
    /// The label and the title.
    Both,
}

/// What the name group shows, by the room row 1 leaves it: `whole` with the source picker drawn whole and `least` with it squeezed to its least
/// (see [`name_room`]). The label leaves first, while the picker still has its words: the title says what the change is and the branch is the
/// sidebar's row too; the title goes only where it has less than its least, and then the label has what is left, until that is less than its
/// least. A card not laid out yet (`None`) shows everything: the first frame is drawn again with the width.
pub(super) fn name_shows(room: Option<(f32, f32)>) -> Name {
    match room {
        None => Name::Both,
        Some((whole, _)) if whole >= LABEL_MIN + NAME_GAP + TITLE_MIN => Name::Both,
        Some((whole, least)) if whole >= TITLE_MIN || least >= TITLE_MIN => Name::Title,
        Some((whole, least)) if whole >= LABEL_MIN || least >= LABEL_MIN => Name::Label,
        Some(_) => Name::Hidden,
    }
}

/// The room row 1 leaves the name group in a card `card_w` wide: what is left of the width once every other item of the row has its own and the
/// gaps between them (the picker's and the close button's margins hang out of the padding), as a pair: with the picker at `picker_w` (its words whole; 0 for no picker) and at its least, since it shrinks to that.
/// `None` while the card has no width yet.
fn name_room(card_w: f32, picker_w: f32, request_w: f32) -> Option<(f32, f32)> {
    if card_w <= 0.0 {
        return None;
    }
    let picker = picker_w > 0.0;
    let items = 3 + usize::from(picker) + usize::from(request_w > 0.0);
    let others = BORDER + 2.0 * PAD + request_w + MODE_W + CLOSE_W - CLOSE_TRAIL + GAP * (items - 1) as f32 - if picker { commitpick::LEAD } else { 0.0 };
    Some((card_w - others - picker_w, card_w - others - if picker { commitpick::MIN_W } else { 0.0 }))
}

/// Both rows of the header: row 1 and the sub-bar. `layer` takes what floats over them (the source picker's list, the file jump, the options menu).
pub(super) fn build(s: &Rundr, v: Option<&ChangeView>, k: &Kit, layer: &mut Vec<El>) -> [El; 2] {
    [name_row(s, v, k, layer), subbar(s, v, k, layer)]
}

/// The branch the space's checkout is on, for the header of a view that has not loaded (or could not): what names the change before it has a label.
fn space_branch(s: &Rundr, space: &str) -> Option<String> {
    let sp = s.model.spaces.iter().find(|sp| sp.id == space)?;
    s.model.space_info(sp)?.branch.clone()
}

fn name_row(s: &Rundr, v: Option<&ChangeView>, k: &Kit, layer: &mut Vec<El>) -> El {
    let c = &k.c;
    let change = v.and_then(|v| v.change.as_ref());
    let mut bar = row().key("change-header").w_full().h(ROW_H).px(PAD).gap(GAP).center_y();
    // At the left, what is being read: All changes, or one commit of it, and the picker that chooses (see `commitpick`).
    let picker = v.is_some_and(ChangeView::has_picker);
    let mut picker_w = 0.0;
    if let Some(v) = v.filter(|_| picker) {
        picker_w = commitpick::natural_w(v, k);
        bar = bar.child(commitpick::build(s, v, k, layer));
    }
    // The space's request, as a quiet link: it never gives way.
    let space = s.change_front().unwrap_or_default();
    let request_w = request::link_width(s, space, k);
    if let Some(link) = request::link(s, space, k) {
        bar = bar.child(link);
    }
    // What the change is called, in `ui_medium`; a commit's view is named by the picker (its subject), the change's own name and title are All changes'.
    // The label is the branch (the repository is the sidebar's row, and in this label's tooltip); the title is the request's when the space has one
    // (as the Overview's page is), else the change's own (its oldest commit's subject).
    let mut name = row().key("change-name").grow(1.0).gap(NAME_GAP).center_y();
    if !v.is_some_and(|v| !v.on_range()) {
        let (label, whole) = match change {
            Some(ch) => (ch.branch.clone().unwrap_or_else(|| ch.label.split_once(' ').map_or(ch.label.clone(), |(_, rest)| rest.to_owned())), ch.label.clone()),
            None => (space_branch(s, space).unwrap_or_else(|| "Changes".to_owned()), String::new()),
        };
        // A change with no commits is named by its label alone: there is no title to add to it.
        let title = request::title(s, space).or_else(|| change.filter(|ch| ch.title != ch.label).map(|ch| ch.title.clone())).unwrap_or_default();
        let shows = match name_shows(name_room(v.map_or(0.0, |v| v.tree.card_w), picker_w, request_w)) {
            Name::Both | Name::Title if title.is_empty() => Name::Label,
            shows => shows,
        };
        // The group is never narrower than what it shows at its least, so the row's flexing cannot cut a text to a sliver: the picker, which
        // shrinks too, is what gives the room back (the budget in `name_room` counts it at its least as well).
        name = name.min_w(match shows {
            Name::Hidden => 0.0,
            Name::Label => LABEL_MIN,
            Name::Title => TITLE_MIN,
            Name::Both => LABEL_MIN + NAME_GAP + TITLE_MIN,
        });
        if matches!(shows, Name::Label | Name::Both) {
            let label = text(label.clone()).font(ty::view_title(k)).color(c.text_muted).truncate().key("change-label").shrink().min_w(LABEL_MIN);
            name = name.child(if whole.is_empty() { label } else { label.help(whole) });
        }
        if matches!(shows, Name::Title | Name::Both) {
            let said = if shows == Name::Title { format!("{title} \u{b7} {label}") } else { title.clone() };
            name = name.child(text(title).font(ty::view_title(k)).color(c.text_base).truncate().key("change-title").shrink().min_w(TITLE_MIN).grow(1.0).help(said));
        }
    } else {
        name = name.min_w(0.0);
    }
    bar = bar.child(name);
    let mode = v.map_or(Mode::Review, |v| v.mode);
    // The n-th segment is key n: `1` Walkthrough, `2` Review, `3` Overview.
    let selected = match mode {
        Mode::Walkthrough => 0,
        Mode::Review => 1,
        Mode::Overview => 2,
    };
    let mut switch = SegmentedControl::new(&["Walkthrough", "Review", "Overview"], Some(selected))
        .label("Mode")
        .width(Some(MODE_W))
        .on_pick(|s: &mut Rundr, i: usize, tx: &mut Tx| {
            let mode = ["walkthrough", "review", "overview"][i.min(2)];
            s.run("change.mode", json!({ "mode": mode }), tx)
        });
    // A change with nothing in it has nothing to read: Walkthrough and Review are off (the Overview still shows the request and the commits).
    if v.is_some_and(|v| matches!(v.all_ref().load, Load::Empty)) {
        switch = switch.segment_state(0, State::Disabled).segment_state(1, State::Disabled);
    }
    let switch = switch.build(k).key("change-mode");
    bar = bar.child(views::tip(switch, "Mode: 1 Walkthrough, 2 Review, 3 Overview"));
    let close = IconButton::new(&ic::XMARK_SMALL)
        .control_size(ControlSize::Large)
        .variant(IconButtonVariant::GhostMuted)
        .label("Close changes")
        .on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.close", serde_json::Value::Null, tx))
        .build(k)
        .mr(-CLOSE_TRAIL)
        .key("change-close");
    bar.child(views::tip_keys(&s.keymap, close, "Close changes", Some("change.close")))
}

/// One figure of the sub-bar: `text_xsmall` in `text_muted`, one line, cut with an ellipsis (never to less than [`FIGURE_MIN`]).
fn figure(k: &Kit, key: &'static str, words: String) -> El {
    text(words).font(ty::figure(k)).color(k.c.text_muted).truncate().shrink().min_w(FIGURE_MIN).key(key)
}

/// A figure and the caveat marks that qualify it, close together.
fn with_marks(figure: El, marks: Vec<El>) -> El {
    if marks.is_empty() {
        return figure;
    }
    row().gap(space::XS).center_y().shrink().min_w(FIGURE_MIN).child(figure).children(marks)
}

/// The removed lines of a commit's countable files: what its figure cannot be credited from reading All changes (see [`caveat::removed`]).
pub(super) fn removed_lines(v: &ChangeView) -> u32 {
    v.index.as_ref().map_or(0, |i| i.files.iter().filter(|f| is_countable(f)).map(|f| f.deletions).sum())
}

/// The words of the Walkthrough sub-bar: `2 of 6 steps done`, and ` · 1 look-closely step left` while a step that asks for a close look is not done.
pub(super) fn steps_words(done: usize, total: usize, looks: usize) -> String {
    let mut words = format!("{done} of {total} steps done");
    match looks {
        0 => {}
        1 => words.push_str(" \u{b7} 1 look-closely step left"),
        n => words.push_str(&format!(" \u{b7} {n} look-closely steps left")),
    }
    words
}

/// Review's figure of what is viewed: `2 of 4 files viewed`, then ` · 1 updated` for the files pushed to since they were ticked. The lines and the hunks
/// are its tooltip (`5 of 10 lines seen · 1 of 3 hunks viewed`), so the bar has one measure and the others are one hover away.
pub(super) fn viewed_words(files_viewed: u32, files_total: u32, files_changed: u32) -> String {
    let mut words = format!("{files_viewed} of {files_total} files viewed");
    if files_changed > 0 {
        words.push_str(&format!(" \u{b7} {files_changed} updated"));
    }
    words
}

/// The sub-bar. Its left side is the figures of the mode, one measure each and nothing that another mode says: Walkthrough has the steps done, Review
/// the files viewed (with the lines and hunks in its tooltip) and what the change is compared with, the Overview the request's state words (or the
/// commits where there is no request). Its right side is the notices (see [`super::notices`]: chips with a popover, never bands under the header) and
/// the mode's tools.
fn subbar(s: &Rundr, v: Option<&ChangeView>, k: &Kit, layer: &mut Vec<El>) -> El {
    let c = &k.c;
    let mut figures = row().key("change-subbar-figures").grow(1.0).min_w(0.0).gap(GAP).center_y().clip_soft(0.0);
    let mut tools = row().key("change-subbar-tools").gap(space::XS).center_y();
    let mut tools_w = 0.0_f32;
    let change = v.and_then(|v| v.change.as_ref());
    let space = s.change_front().unwrap_or_default();
    let mode = v.map_or(Mode::Review, |v| v.mode);
    match mode {
        // The request's own words, as the page says them; with no request, the commits of the range.
        Mode::Overview => {
            if let Some(line) = super::overview_view::state_line(s, space) {
                let tip = super::overview_view::checks_tip(s.request_info(space), s.request_details_of(space));
                let state = figure(k, "change-request-state", line);
                figures = figures.child(match tip {
                    Some(tip) => state.help(tip),
                    None => state,
                });
            } else if let Some(ch) = v.and_then(|v| v.all_ref().change.as_ref()) {
                figures = figures.child(figure(k, "change-commits", commits_text(ch.commits.len(), ch.against.as_deref())));
            }
            if let Some(link) = v.and_then(|v| super::uncommitted::link(v, k)) {
                figures = figures.child(link);
            }
        }
        // The steps, as many as are done: the one measure of the walkthrough (the lines and the files are Review's).
        Mode::Walkthrough => {
            if let Some(v) = v.filter(|v| v.on_range() && v.ready_to_read() && !v.steps().is_empty()) {
                let (done, total) = v.steps_done();
                let words = steps_words(done, total, v.looks_left());
                figures = figures.child(figure(k, "change-steps-done", words).help("A step is done when you came to it yourself and stayed a moment; playing along counts nothing"));
            }
        }
        Mode::Review => {
            match (v.and_then(|v| v.commit()), v.is_some_and(ChangeView::is_worktree)) {
                // A commit's id and parent are in the picker's tooltip; a merge says that it is read against its first parent.
                (Some(commit), _) if commit.merge => figures = figures.child(text("merge").font(ty::figure(k)).color(c.text_muted).single_line().key("change-merge").help("Read against its first parent")),
                (Some(_), _) => {}
                // The uncommitted changes are read against the commit HEAD is at.
                (None, true) => {
                    if let Some(ch) = change {
                        figures = figures.child(figure(k, "change-worktree-head", format!("against HEAD {}", super::commits::short(&ch.head))));
                    }
                }
                (None, false) => {}
            }
            // What the working tree is read against, where that is a snapshot: its time, and a mark where a cap left something out.
            if let Some(line) = v.and_then(|v| super::since::figure(v, k)) {
                figures = figures.child(line);
            }
            // What has been viewed. A change with no files that count has no figure.
            if let Some(v) = v.filter(|v| v.index.is_some()) {
                let t = v.total();
                let sum = v.cover.summary();
                let hidden = v.hidden_count();
                if v.is_commit() {
                    // This commit's own figure, and the whole change's after it: reading a commit counts toward All changes.
                    let all = v.all_ref().total();
                    let this = if t.lines_total > 0 { format!("this commit {} of {}", t.lines_seen, t.lines_total) } else { "this commit has no lines to read".to_owned() };
                    let words = format!("{this} \u{b7} all changes {} of {}", all.lines_seen, all.lines_total);
                    let mut marks = Vec::new();
                    let removed = removed_lines(v);
                    if removed > 0 {
                        marks.push(caveat::mark(k, caveat::KEY_REMOVED, caveat::removed(removed)));
                    }
                    if hidden > 0 {
                        marks.push(caveat::mark(k, caveat::KEY_HIDDEN_TESTS, caveat::hidden_tests(hidden)));
                    }
                    figures = figures.child(with_marks(figure(k, "change-coverage", words), marks));
                }
                // The files viewed, of the files that count, and the ones pushed to since they were ticked; the lines seen and the hunks are the tooltip.
                if sum.files_total > 0 {
                    let words = viewed_words(sum.files_viewed, sum.files_total, sum.files_changed);
                    let mut tip = format!("{} of {} lines seen \u{b7} {} of {} hunks viewed", t.lines_seen, t.lines_total, t.hunks_viewed, t.hunks_total);
                    let mut marks = Vec::new();
                    if !v.is_commit() {
                        // Test files that are hidden are in the figure all the same: hiding is not reading.
                        if hidden > 0 {
                            marks.push(caveat::mark(k, caveat::KEY_HIDDEN_TESTS, caveat::hidden_tests(hidden)));
                        }
                        // What is read here stays here: the lines are in a commit, with a view of its own, once they are committed.
                        if v.is_local_tree() {
                            marks.push(caveat::mark(k, caveat::KEY_UNCOMMITTED, caveat::uncommitted()));
                        }
                        // Changes that are only whitespace are in no total while they are hidden: said in the tooltip and by a mark, so the figure is not read as the whole change.
                        if v.hide_ws && sum.excluded > 0 {
                            tip.push_str(&format!(" \u{b7} {} whitespace-only not counted", sum.excluded));
                            marks.push(caveat::mark(k, caveat::KEY_WHITESPACE, caveat::whitespace(sum.excluded)));
                        }
                        // After a refresh the figure holds lines that were read in the range before it.
                        let carried = v.cover.carried_in_figure();
                        if carried > 0 {
                            marks.push(caveat::mark(k, caveat::KEY_CARRIED, caveat::carried(carried)));
                        }
                    }
                    figures = figures.child(with_marks(figure(k, "change-files-viewed", words).help(tip), marks));
                }
            }
            // What the range is compared with (a request aimed at another branch is a notice chip, see `notices`), and a quiet way to what is on disk while the tree is dirty.
            if v.is_none_or(|v| v.on_range()) {
                if let Some(ch) = change {
                    figures = figures.child(figure(k, "change-commits", commits_text(ch.commits.len(), ch.against.as_deref())));
                }
                if let Some(link) = v.and_then(|v| super::uncommitted::link(v, k)) {
                    figures = figures.child(link);
                }
            }
        }
    }
    // The request's threads that wait for an answer: pressing it goes to the first (see `discuss`).
    if let Some(chip) = v.filter(|v| matches!(v.mode, Mode::Review | Mode::Overview)).and_then(|v| super::discussview::unresolved_chip(v, k)) {
        figures = figures.child(chip);
    }
    // What the model did not see whole of the change: the walkthrough's own caveats.
    if let Some(v) = v.filter(|v| v.mode == Mode::Walkthrough && v.on_range() && v.ready_to_read()) {
        for mark in walkthrough_marks(v, k) {
            figures = figures.child(mark);
        }
        // A quiet mark, not a warning: the walkthrough was written with the person's own instructions.
        if let Some(mark) = super::instructions::mark_of(v, k) {
            figures = figures.child(mark);
        }
    }
    let reading = v.filter(|v| v.ready_to_read() && v.mode == Mode::Review);
    if let Some(v) = reading {
        // Split is the choice but the diff has no room for two halves: said here, where it shows, not only in the menu's item.
        if v.split_wanted_but_cramped(s.settings.change_layout) {
            let need = 2.0 * super::layout::MIN_HALF;
            let said = "Unified (narrow)";
            tools_w += rune::text::measure(said, &[], ty::figure(k), None).0.ceil() + space::XS;
            tools = tools.child(text(said).font(ty::figure(k)).color(c.text_muted).single_line().key("change-layout-narrow").help(format!("Split needs {need} pt of diff; hide the tree or widen the window")));
        }
        tools = tools.child(super::panels::picker(s, v, k, layer)).child(tree_button(s, v, k)).child(super::options::menu(s, Some(v), k, layer));
        tools_w += 3.0 * TOOL_W + 2.0 * space::XS;
    }
    // Making a walkthrough: the icon button for a change that has one, in Walkthrough mode only (a run going on shows in a strip, or in the card of
    // the empty states). Review's tools are the ones for reading code; the Overview has its own Refresh, which re-reads the forge and has another glyph.
    // It sits one slot left of the last one, which is Review's Diff options: a control that asks a model never stands where a harmless toggle does in another
    // mode, so that slot is left empty here.
    if v.is_some_and(|v| v.ready_to_read() && v.mode == Mode::Walkthrough && v.on_range() && !v.generation.running() && v.has_walkthrough()) {
        tools = tools.child(super::genview::regenerate(s, k)).child(el().key("change-subbar-slot").size(TOOL_W, TOOL_W).a11y_hidden());
        tools_w += 2.0 * TOOL_W + space::XS;
    }
    // The tools hang out of the bar's padding by `TOOLS_TRAIL`, so they take that much less of the row (a bar with no tools has nothing to hang).
    let tools = if tools_w > 0.0 {
        tools_w -= TOOLS_TRAIL;
        tools.mr(-TOOLS_TRAIL)
    } else {
        tools
    };
    let mut bar = row().key("change-subbar").w_full().h(SUBBAR_H).px(PAD).gap(GAP).center_y().fill(c.layer_01).child(figures);
    // The notices: chips before the tools, which they never push off (the figures give way first, and two chips become one where the figures would
    // keep less than they need).
    if let Some(v) = v {
        let after = if tools_w > 0.0 { tools_w + GAP } else { 0.0 };
        if let Some(chips) = super::notices::build(s, v, space, k, layer, super::notices::room(v.tree.card_w, after, GAP, PAD)) {
            bar = bar.child(chips);
        }
    }
    bar.child(tools)
}

/// The marks of the walkthrough in front: hunks the model did not see (left out of its prompt for size) and hunks it saw only the start of. The
/// Read layout draws the same marks, from here.
pub(super) fn walkthrough_marks(v: &ChangeView, k: &Kit) -> Vec<El> {
    let mut marks = Vec::new();
    let (Some(w), Some(index)) = (v.walkthrough.as_ref(), v.index.as_ref()) else { return marks };
    let unseen = w.meta.unseen_hunks(index);
    if let Some(what) = caveat::omitted(&unseen.omitted) {
        marks.push(caveat::mark(k, caveat::KEY_OMITTED, what));
    }
    if let Some(what) = caveat::cut(&unseen.cut) {
        marks.push(caveat::mark(k, caveat::KEY_CUT, what));
    }
    marks
}

/// The sub-bar's button for the file tree, active while the tree is shown (`space t`).
fn tree_button(s: &Rundr, v: &ChangeView, k: &Kit) -> El {
    let space = s.change_front().unwrap_or_default();
    let button = IconButton::new(&ic::FILETREE)
        .control_size(TOOL)
        .variant(IconButtonVariant::GhostMuted)
        .label("File tree")
        .expanded(s.change_tree_width(v, space).is_some())
        .on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.tree", serde_json::Value::Null, tx))
        .build(k)
        .key("change-tree-toggle");
    views::tip(button, "File tree").help_keys(["space", "t"])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_label_leaves_first_then_the_title_and_never_a_sliver_of_either() {
        let both = LABEL_MIN + NAME_GAP + TITLE_MIN;
        assert_eq!(name_shows(None), Name::Both, "a card not laid out yet draws it all");
        assert_eq!(name_shows(Some((both, both))), Name::Both);
        assert_eq!(name_shows(Some((both - 1.0, both + 90.0))), Name::Title, "the label does not wait for the picker to squeeze, the title stays");
        assert_eq!(name_shows(Some((TITLE_MIN, TITLE_MIN))), Name::Title, "the title at its least, 16 characters and the ellipsis");
        assert_eq!(name_shows(Some((TITLE_MIN - 1.0, TITLE_MIN))), Name::Title, "the picker gives up its words before the title goes");
        assert_eq!(name_shows(Some((TITLE_MIN - 1.0, TITLE_MIN - 1.0))), Name::Label, "less than the title's least: the label, if it has its own");
        assert_eq!(name_shows(Some((LABEL_MIN, LABEL_MIN))), Name::Label);
        assert_eq!(name_shows(Some((LABEL_MIN - 1.0, LABEL_MIN - 1.0))), Name::Hidden);
        assert_eq!(name_shows(Some((-40.0, -40.0))), Name::Hidden);
    }

    #[test]
    fn the_title_is_shown_at_a_1000_pt_window_with_the_request_number_and_the_picker_at_its_least() {
        // The card at 1000 pt is 724 wide; the request's number is about 44 pt; the picker keeps its words at its natural 150.
        let room = name_room(724.0, commitpick::MIN_W, 44.0).unwrap();
        assert_eq!(name_shows(Some(room)), Name::Title, "the title is there at 1000 pt: {room:?}");
        assert!(room.0 >= TITLE_MIN);
    }

    #[test]
    fn the_sub_bar_says_the_steps_done_and_the_look_closely_steps_left_and_the_files_viewed_with_the_files_updated() {
        assert_eq!(steps_words(2, 6, 0), "2 of 6 steps done");
        assert_eq!(steps_words(2, 6, 1), "2 of 6 steps done \u{b7} 1 look-closely step left");
        assert_eq!(steps_words(0, 6, 3), "0 of 6 steps done \u{b7} 3 look-closely steps left");
        assert_eq!(viewed_words(2, 4, 0), "2 of 4 files viewed");
        assert_eq!(viewed_words(2, 4, 1), "2 of 4 files viewed \u{b7} 1 updated");
    }

    #[test]
    fn row_one_budgets_the_picker_whole_and_at_its_least_the_request_the_switch_the_close_button_and_the_gaps() {
        assert_eq!(name_room(0.0, 200.0, 40.0), None);
        // A 724 pt card (a 1000 pt window): the border, two paddings, 40 request, the switch, the close button less what it hangs out of the padding, four 12 pt gaps, and a picker of 200 or 150 less what it hangs out of the padding.
        let others = 724.0 - BORDER - 2.0 * PAD - 40.0 - MODE_W - (CLOSE_W - CLOSE_TRAIL) - 4.0 * GAP + commitpick::LEAD;
        assert_eq!(name_room(724.0, 200.0, 40.0), Some((others - 200.0, others - commitpick::MIN_W)));
        // Without a picker or a request there are two gaps fewer, and the picker's margin is not there.
        let others = 724.0 - BORDER - 2.0 * PAD - MODE_W - (CLOSE_W - CLOSE_TRAIL) - 2.0 * GAP;
        assert_eq!(name_room(724.0, 0.0, 0.0), Some((others, others)));
    }
}
