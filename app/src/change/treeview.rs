//! Drawing the file tree beside Review's diff: a panel with the scope switch and the filter at its head, and the kit's [`Tree`] under
//! them, one hairline from the diff. The rows are the kit's (chevron on a fixed indent grid, icon, name, `+N −M`), with rundr's own
//! trailing column after the counts: a note count, the read coverage (a check once every countable hunk of the file is read, else the
//! thin bar the diff's file rows use) and the git status letter. Type, icon size and colours are the diff's file rows' own
//! ([`Look`]), so the two read as one surface. What a tree does is in [`super::tree`].

use super::layout::{COUNT_GAP, ICON};
use super::tree::{self, Entry, FILTER, Model, Node, Scope};
use super::view::{FILE_H, Look, coverage_bar_of};
use super::{ChangeView, files::Files};
use crate::state::Rundr;
use rune::{Cursor, Drag, El, Key, KeyEvent, Phase, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{Kit, SegmentedControl, TextInput, Tree, TreeItem, TreeRow, TreeStyle};
use rune_theme_opencode::file_icons;
use rune_theme_opencode::icons as ic;
use rundr_explain::coverage::{Tally, Tick};
use rundr_explain::kinds::Kind;
use std::collections::HashMap;
use std::rc::Rc;

/// A tree row's height: the diff's secondary rows' (hunk headers and bars), so a screenful holds more files than the diff's 40 point file
/// headers would let it.
pub(super) const ROW_H: f32 = 28.0;
/// The scope switch and the filter field: the rows above the tree.
const FILTER_H: f32 = 36.0;
/// The columns of the trailing block, right to left: the git letter, then the coverage (a bar this wide, or a check centred in it).
const MARK_W: f32 = 12.0;
const COVER_W: f32 = 24.0;
/// Space between the pieces of the trailing block.
const TAIL_GAP: f32 = 4.0;
/// Width of the grab area of the hairline, inside the panel.
const GRAB_W: f32 = 6.0;

/// What the rows know that the model does not: the figures of each file as the view has them now, read when the view is built.
struct Decor {
    look: Look,
    tallies: HashMap<String, Tally>,
    /// The files that are viewed, or were and have been pushed to since (see [`ChangeView::tick`]).
    ticks: HashMap<String, Tick>,
    notes: HashMap<String, usize>,
    query: String,
    scope: Scope,
    /// The counts of a file that is outside the totals: the kit's own face, in the same colours at half strength.
    count_font: TextStyle,
    add_dim: rune::Color,
    del_dim: rune::Color,
}

fn model_ref(s: &Rundr) -> &Model {
    s.change_front().and_then(|id| s.changes.get(id)).map_or(&s.change_tree_none, |v| &v.tree.model)
}

fn model_mut(s: &mut Rundr) -> &mut Model {
    match s.change_front().map(str::to_owned) {
        Some(id) => match s.changes.get_mut(&id) {
            Some(v) => &mut v.tree.model,
            None => &mut s.change_tree_none,
        },
        None => &mut s.change_tree_none,
    }
}

/// The kind chips under the scope switch (`All`, `Source`, `Tests`, `Generated`, `Docs`, `Config`, each with how many changed files it has): a press narrows
/// the tree to that kind, a press on the chosen one lets go of it. They filter the tree only, never the diff, and are there for the `Changed` scope, since only a
/// changed file has a kind. A kind with no file is dimmed and does nothing; while test files are hidden (see `kinds`) so is Tests, with the way back in its tooltip.
fn chips(v: &ChangeView, k: &Kit) -> Option<El> {
    if v.tree.scope != Scope::Changed || v.index.is_none() {
        return None;
    }
    let c = &k.c;
    let counts = v.kind_counts();
    let chip = |key: String, label: &'static str, n: usize, to: Option<Kind>, off: Option<&'static str>| -> El {
        let on = v.tree.kind == to;
        let ink = if off.is_some() { c.text_faint } else if on { c.text_base } else { c.text_muted };
        let mut chip = row()
            .key(key)
            .h(20.0)
            .px(6.0)
            .gap(4.0)
            .center_y()
            .radius(k.radius.sm)
            .role("button")
            .label(format!("{label}, {n}"))
            .child(text(label).font(k.ty.text_xsmall_medium).color(ink).single_line().a11y_hidden())
            .child(text(n.to_string()).font(k.ty.text_xsmall).color(c.text_faint).single_line().a11y_hidden());
        chip = match off {
            Some(why) => crate::views::tip(chip.disabled(true), why),
            None => {
                let chip = chip.cursor(Cursor::Pointer).on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.change_tree_kind(if on { None } else { to }, tx));
                if on { chip.fill(c.pressed) } else { chip.hover(c.hover) }
            }
        };
        super::view::leaves_keys(chip)
    };
    let mut wrap = row().key("change-tree-kinds").w_full().px(8.0).py(6.0).gap(4.0).flex_wrap().child(chip("kind-chip-all".to_owned(), "All", counts.iter().sum(), None, None));
    for (kind, n) in Kind::ALL.into_iter().zip(counts) {
        let off = if n == 0 {
            Some("No changed file of this kind")
        } else if kind == Kind::Tests && v.hide_tests {
            Some("Test files are hidden: turn off Hide test files (space h) to list them")
        } else {
            None
        };
        wrap = wrap.child(chip(format!("kind-chip-{}", kind.word()), kind.label(), n, Some(kind), off));
    }
    Some(col().key("change-tree-kinds-wrap").w_full().child(wrap).child(el().key("tree-kinds-rule").w_full().h(1.0).fill(k.c.border_weak).a11y_hidden()))
}

/// The panel at `width`: its left hairline (the grab handle of the resize is over it), the scope switch, the filter and the tree.
pub(super) fn panel(s: &Rundr, v: &ChangeView, k: &Kit, look: &Look, width: f32) -> El {
    let c = &k.c;
    let body = col()
        .key("chg-tree-body")
        .w(width - 1.0)
        .h_full()
        .fill(c.layer_01)
        .child(head(v, k))
        .children(chips(v, k))
        .child(filter(s, v, k))
        .child(rows(s, v, k, look));
    let grab = el().key("chg-tree-resize").absolute(0.0, 0.0).w(GRAB_W).h_full().cursor(Cursor::ResizeColumn).on_drag(move |s: &mut Rundr, d: &mut Drag, _tx: &mut Tx| match d.phase {
        Phase::Down => s.tree_drag_from = Some(width),
        Phase::Move => {
            if let Some(from) = s.tree_drag_from {
                s.change_tree_drag(from, d.dx);
            }
        }
        Phase::Up => {
            s.tree_drag_from = None;
            s.change_tree_drag_done();
        }
    });
    row()
        .key("chg-tree")
        .w(width)
        .h_full()
        .child(el().key("tree-rule").w(1.0).h_full().fill(c.border_weak).a11y_hidden())
        .child(body)
        .child(grab)
}

/// The scope switch, on a row as tall as the diff's file headers so its rule lies on the same line as theirs.
fn head(v: &ChangeView, k: &Kit) -> El {
    let c = &k.c;
    let switch = SegmentedControl::new(&["Changed", "All"], Some(v.tree.scope.index()))
        .label("Files shown")
        .width(None)
        .on_pick(|s: &mut Rundr, i: usize, tx: &mut Tx| s.change_tree_scope(if i == 0 { Scope::Changed } else { Scope::All }, tx))
        .build(k)
        .key("change-tree-scope");
    col()
        .key("change-tree-head")
        .w_full()
        .child(row().key("tree-scope-row").w_full().h(FILE_H - 1.0).px(8.0).items_center().child(switch))
        .child(el().key("tree-head-rule").w_full().h(1.0).fill(c.border_weak).a11y_hidden())
}

/// The filter: quiet at rest (a faint fill and no outline), raised and outlined while it has the keys.
fn filter(s: &Rundr, v: &ChangeView, k: &Kit) -> El {
    let c = &k.c;
    let focused = s.change_tree_edit.focused;
    let found = if v.tree.query.trim().is_empty() {
        String::new()
    } else {
        match v.tree_matches() {
            0 => "none".to_owned(),
            1 => "1 file".to_owned(),
            n => format!("{n} files"),
        }
    };
    let field = TextInput::new(&s.change_tree_edit)
        .placeholder("Filter files\u{2026}")
        .label("Filter files")
        .leading_icon(&ic::MAGNIFYING_GLASS)
        .plain()
        .width(None)
        .height(28.0)
        .on_edit(|s: &mut Rundr| &mut s.change_tree_edit)
        .on_change(|s: &mut Rundr, _tx: &mut Tx| s.change_tree_filter_edited())
        .on_key(|s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| match ev.key {
            Key::Escape => {
                s.change_tree_filter_clear(tx);
                true
            }
            // Down or Enter: on to the matches.
            Key::Enter | Key::Down => {
                tx.focus(tree::KEY, true);
                true
            }
            _ => false,
        })
        .trailing(text(found).font(k.ty.small).color(c.text_faint).single_line().key("change-tree-count"))
        .build(k)
        .key(FILTER)
        .radius(k.radius.md);
    let field = if focused { field.fill(c.bg_base).border(1.0, c.border_focus) } else { field.fill(k.alpha(c.text_base, if k.dark { 0.05 } else { 0.04 })) };
    row().key("change-tree-filter-row").w_full().h(FILTER_H).px(8.0).items_center().child(field)
}

/// The tree itself, or what stands in for it while there is none to show.
fn rows(s: &Rundr, v: &ChangeView, k: &Kit, look: &Look) -> El {
    let c = &k.c;
    let said = |text_: &str| col().key("change-tree-empty").w_full().grow(1.0).min_h(0.0).center().px(16.0).child(text(text_.to_owned()).font(k.ty.small).color(c.text_faint).wrap().key("tree-said"));
    if v.tree.scope == Scope::All && v.tree.model.is_empty() {
        return match &v.files.state {
            Files::Failed(message) => said(message),
            _ => said("Reading the files\u{2026}"),
        };
    }
    if v.tree.model.visible_len() == 0 {
        return said("No file matches");
    }
    let mut tallies = HashMap::new();
    let mut ticks = HashMap::new();
    let mut notes = HashMap::new();
    for (f, file) in v.diff.files().iter().enumerate() {
        if let Some(t) = v.file_figures(f) {
            tallies.insert(file.path().to_owned(), t);
        }
        if let Some(tick) = v.tick(f) {
            ticks.insert(file.path().to_owned(), tick);
        }
        let n = v.notes_in_file(f);
        if n > 0 {
            notes.insert(file.path().to_owned(), n);
        }
    }
    let decor = Rc::new(Decor {
        look: *look,
        tallies,
        ticks,
        notes,
        query: v.tree.query.clone(),
        scope: v.tree.scope,
        count_font: k.ty.text_xsmall.features("'tnum' 1"),
        add_dim: k.alpha(c.success.icon, 0.5),
        del_dim: k.alpha(c.danger.icon, 0.5),
    });
    let font = TextStyle { size: 13.0, line_height: 20.0, ..k.ty.ui_medium };
    let mut style = TreeStyle::from_kit(k).label(font, c.text_base, c.text_base).chevron(&crate::icons::CHEVRON_DOWN);
    style.row_height = ROW_H;
    style.indent = 14.0;
    style.padding = 8.0;
    Tree::new(model_ref, model_mut, Node::label)
        .row(move |n, r| item(&decor, n, r))
        .on_select(|s: &mut Rundr, path: &str, tx: &mut Tx| s.change_tree_select(path, tx))
        .style(style)
        .name("Files")
        .build(s, k)
        .grow(1.0)
        .min_h(0.0)
        // The ring that says the tree has the keys: a point wide, inside the panel.
        .focus_ring(1.0, -1.0, c.border_focus)
        // The kit's own handler is replaced: the arrows only move the row, Enter and a press select, and the leader keys work inside.
        .on_key(|s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| s.change_tree_key(ev, tx))
}

/// One row: the folder's name with how many changed files are beneath it, or the file's name, `+N −M` and the trailing block.
fn item(d: &Decor, n: &Node, r: &TreeRow) -> TreeItem {
    let l = &d.look;
    if n.dir {
        let item = TreeItem::file(n, r).label_color(l.muted);
        return match n.data.as_ref().map_or(0, |e| e.changed_files) {
            0 => item,
            count => item.badge(count.to_string()),
        };
    }
    let e = n.data.clone().unwrap_or_default();
    let mut item = TreeItem::new(n.name.clone()).icon(file_icons::file(&n.path));
    if let Some(word) = tree::mark_in(&n.name, &d.query) {
        item = item.highlight(word);
    }
    // Outside the totals (a lock file, a deleted or binary file): faint. In the `All` tree what the change does not touch is muted.
    if e.dimmed {
        item = item.label_color(l.faint).icon_color(l.faint);
    } else if d.scope == Scope::All && e.mark.is_none() {
        item = item.label_color(l.muted);
    }
    // Counts are the kit's; a file outside the totals draws them at half strength in its trailing block instead.
    if !e.dimmed {
        item = item.changes(e.added, e.removed);
    }
    item.trailing(tail(d, n, &e))
}

/// The block after the counts: notes, coverage, status; the last two are columns of their own, so they line up row under row.
fn tail(d: &Decor, n: &Node, e: &Entry) -> El {
    let l = &d.look;
    let mut tail = row().key("tree-tail").items_center().gap(TAIL_GAP).a11y_hidden();
    if e.dimmed && (e.added > 0 || e.removed > 0) {
        let mut counts = row().key("tree-counts").items_center().gap(COUNT_GAP);
        if e.added > 0 {
            counts = counts.child(text(format!("+{}", e.added)).font(d.count_font).color(d.add_dim).key("tree-added"));
        }
        if e.removed > 0 {
            counts = counts.child(text(format!("\u{2212}{}", e.removed)).font(d.count_font).color(d.del_dim).key("tree-removed"));
        }
        tail = tail.child(counts);
    }
    if let Some(&count) = d.notes.get(&n.path) {
        let said = format!("{count} {}", if count == 1 { "note" } else { "notes" });
        tail = tail.child(row().key("tree-notes").items_center().gap(COUNT_GAP).help(said).child(icon(&ic::COMMENT, 14.0).color(l.accent).key("tree-notes-icon")).child(text(count.to_string()).font(l.small).color(l.muted).key("tree-notes-count")));
    }
    let mut cover = row().key("tree-cover").w(COVER_W).items_center().justify_end();
    // The box of the file's header, as the tree shows it: a check once the file is viewed, the "Changed" badge's letter when it was and has
    // been pushed to since, else the bar of what has been read.
    match d.ticks.get(&n.path) {
        Some(Tick::Viewed) => cover = cover.help("Viewed").child(icon(l.check, ICON).color(l.read).key("tree-read")),
        Some(Tick::Changed) => {
            let letter = row().key("tree-changed").size(16.0, 16.0).center().radius(2.0).fill(l.warn_fill).border(0.5, l.warn_border).help("Changed: pushed to since you viewed it");
            cover = cover.child(letter.child(text("C").font(l.badge).color(l.warn).a11y_hidden()));
        }
        None => {
            if let Some(t) = d.tallies.get(&n.path) {
                cover = cover.child(coverage_bar_of(l, *t, COVER_W, "tree-coverage"));
            }
        }
    }
    let mut mark = row().key("tree-mark").w(MARK_W).items_center().justify_end();
    if let Some(m) = e.mark {
        let color = match m {
            tree::Mark::Added => l.add.count,
            tree::Mark::Deleted => l.del.count,
            tree::Mark::Modified => l.warn,
            tree::Mark::Renamed | tree::Mark::TypeChanged => l.info,
        };
        mark = mark.help(m.word()).child(text(m.letter()).font(l.small).color(color).key("tree-letter"));
    }
    tail.child(cover).child(mark)
}
