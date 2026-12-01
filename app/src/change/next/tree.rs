//! The file tree of the `next` view, as OpenCode draws its Review tree (`rune_theme_opencode::tree_icons`, the kit's `Tree` in its style): 28 pt rows,
//! 21.5 per level, folders as a chevron alone, a grey badge for the file's type, the name in 12/500, the pressed overlay on the selected row. Under
//! a 28 pt filter that has no fill until it is used. Nothing but what a file is: no counts (they are in the row's tooltip), a letter only for a
//! file added, deleted or renamed, and a viewed file has its name faint and a check where the letter would be.

use super::super::tree::{self, Mark, Model, Node};
use super::super::ChangeView;
use super::frame::ROW_H;
use crate::state::Rundr;
use opencode_ui::palette::{Pal, kit};
use rune::{El, Key, KeyEvent, Tx, col, el, icon, row, text};
use rune_kit::{Kit, Tree, TreeItem};
use rune_theme_opencode::{icons as ic, tree_icons};
use rundr_explain::coverage::Tick;
use std::collections::HashMap;
use std::rc::Rc;

/// The key of the filter field.
pub use super::super::tree::FILTER;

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

/// What the rows know that the model does not.
struct Decor {
    dark: bool,
    faint: rune::Color,
    success: rune::Color,
    danger: rune::Color,
    warning: rune::Color,
    muted: rune::Color,
    ticks: HashMap<String, Tick>,
    query: String,
}

/// The column at `width`: the filter, then the tree.
pub fn column(s: &Rundr, v: &ChangeView, p: &'static Pal, width: f32) -> El {
    let nk = kit(p);
    let filter = filter(s, p);
    col().key("chg-tree").w(width).h_full().child(filter).child(rows(s, v, p, nk))
}

/// The filter: 28 pt, no fill until hovered or focused, a magnifier and "Filter files".
fn filter(s: &Rundr, p: &Pal) -> El {
    opencode_ui::panel_chrome::filter_field(
        p,
        FILTER,
        &s.change_tree_edit,
        "change-tree-filter-field",
        "Filter files",
        |s: &mut Rundr| &mut s.change_tree_edit,
        |_s: &mut Rundr, tx: &mut Tx| tx.focus(tree::KEY, true),
        |s: &mut Rundr, tx: &mut Tx| s.change_tree_filter_clear(tx),
        false,
        |s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| match ev.key {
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
        },
    )
}

/// The tree, or what stands in for it while there is none to show.
fn rows(s: &Rundr, v: &ChangeView, p: &'static Pal, nk: &'static Kit) -> El {
    let said = |words: &str| col().key("change-tree-empty").w_full().grow(1.0).min_h(0.0).items_center().px(10.0).pt(8.0).child(text(words.to_owned()).font(opencode_ui::style::UI_SMALL).color(p.muted).wrap().key("tree-said"));
    if v.tree.scope == tree::Scope::All && v.tree.model.is_empty() {
        return said("Loading\u{2026}");
    }
    if v.tree.model.visible_len() == 0 {
        return said("No file matches");
    }
    let mut ticks = HashMap::new();
    for (f, file) in v.diff.files().iter().enumerate() {
        if let Some(tick) = v.tick(f) {
            ticks.insert(file.path().to_owned(), tick);
        }
    }
    let decor = Rc::new(Decor { dark: p.dark, faint: p.faint, success: p.success, danger: p.danger, warning: p.warning, muted: p.muted, ticks, query: v.tree.query.clone() });
    let mut style = tree_icons::style(nk);
    style.row_height = ROW_H;
    Tree::new(model_ref, model_mut, Node::label)
        .row(move |n, _| item(&decor, n))
        .on_select(|s: &mut Rundr, path: &str, tx: &mut Tx| s.change_tree_select(path, tx))
        .style(style)
        .name("Files")
        .build(s, nk)
        .grow(1.0)
        .min_h(0.0)
        .focus_ring(1.0, -1.0, nk.c.border_focus)
        // The kit's own handler is replaced: the arrows only move the row, Enter and a press select, and the leader keys work inside.
        .on_key(|s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| s.change_tree_key(ev, tx))
}

/// One row: a folder is its name behind a chevron, a file its badge and name and a slot at the end for what is notable.
fn item(d: &Decor, n: &Node) -> TreeItem {
    if n.dir {
        return tree_icons::item(&n.name, &n.path, true, false, d.dark);
    }
    let e = n.data.clone().unwrap_or_default();
    let viewed = d.ticks.get(&n.path) == Some(&Tick::Viewed);
    let mut item = tree_icons::item(&n.name, &n.path, false, false, d.dark);
    if let Some(word) = tree::mark_in(&n.name, &d.query) {
        item = item.highlight(word);
    }
    // Outside the totals (a lock file, a deleted or binary file), and viewed: faint.
    if viewed || e.dimmed {
        item = item.label_color(d.faint);
    }
    let counts = format!("+{} \u{2212}{}", e.added, e.removed);
    let (letter, ink) = match e.mark {
        Some(Mark::Added) => (Some("A"), d.success),
        Some(Mark::Deleted) => (Some("D"), d.danger),
        Some(Mark::Renamed) => (Some("R"), d.muted),
        _ => (None, d.muted),
    };
    // A file that was viewed and has been pushed to since is not viewed: its slot says so (the one place a warning hue is for).
    let updated = d.ticks.get(&n.path) == Some(&Tick::Changed);
    let tip = match e.mark {
        _ if updated => "Updated: pushed to since you viewed it".to_owned(),
        Some(mark) => format!("{} \u{b7} {counts}", mark.word()),
        None => String::new(),
    };
    let slot = row().key("tail").size(16.0, 16.0).center().help(tip);
    let slot = if viewed {
        slot.child(icon(&ic::CHECK, 14.0).color(d.success).key("viewed-check"))
    } else if updated {
        slot.child(text("U").font(rune::TextStyle::new(11.0, 530.0).lh(11.0)).color(d.warning).key("updated"))
    } else if let Some(letter) = letter {
        slot.child(text(letter).font(rune::TextStyle::new(11.0, 530.0).lh(11.0).features("'tnum' 1")).color(ink).key("letter"))
    } else {
        slot.child(el().size(16.0, 16.0))
    };
    item.trailing(slot)
}

/// The filter's text, after a key: the tree narrows to it (the field cannot say it changed, so the window looks, see `Rundr::next_apply`).
pub fn filter_changed(s: &Rundr) -> bool {
    s.change_front().and_then(|id| s.changes.get(id)).is_some_and(|v| v.next.on && v.tree.query != s.change_tree_edit.text)
}
