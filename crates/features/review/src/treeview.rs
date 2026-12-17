//! The file tree of the Changes view, as OpenCode draws its Review tree (`rune_theme_opencode::tree_icons`, the kit's `Tree` in its style): 28 pt rows,
//! 21.5 per level, folders as a chevron alone, a grey badge for the file's type, the name in 12/500, the pressed overlay on the selected row. Under
//! a 28 pt filter that has no fill until it is used. A file's row ends in one 16 pt slot: the letter of a file added, deleted or renamed (A, D, R: Pierre's status colours, the theme's success and
//! danger with Code colours "From the theme"), the `accent` check of a viewed file (done is the accent check), `U` for one pushed to since; a modified file's slot is empty. The counts are in the
//! tooltip of the whole row. A viewed file has its badge faint (the name is `PIERRE`'s 12/500 in the muted ink).

use crate::OpenSpot;
use rundr_ui::tokens::ty;
use crate::prelude::*;
use rundr_change::tree::{Mark, Model, Node, Scope};
use opencode_ui::popup::{Align, Menu, MenuButton as _};
use rundr_explain::kinds::Kind;
use rundr_ui::layout::bar::ROW_H;
use opencode_ui::palette::{Pal, kit};
use rundr_ui::tokens::border::line_end;
use rundr_ui::tokens::{Ground, Hue, Surface};
use rune::{El, Key, KeyEvent, Tx, col, el, icon, row, text};
use rune_kit::{Kit, Tree, TreeItem};
use rune_theme_opencode::{icons as ic, tree_icons};
use rundr_explain::coverage::Tick;
use std::collections::HashMap;
use std::rc::Rc;

/// The key of the filter field.
pub use rundr_change::tree::FILTER;

fn model_ref<H: ReviewHost>(s: &H) -> &Model {
    s.change_front().and_then(|id| s.view(id)).map_or(&s.review().tree_none, |v| &v.browse.tree.model)
}

fn model_mut<H: ReviewHost>(s: &mut H) -> &mut Model {
    let id = s.change_front().map(str::to_owned).filter(|id| s.view(id).is_some());
    match id {
        Some(id) => &mut s.view_mut(&id).expect("the view is there: checked above").browse.tree.model,
        None => &mut s.review_mut().tree_none,
    }
}

/// What the rows know that the model does not.
struct Decor {
    dark: bool,
    /// The file the diff shows (`Change::followed_path`) and the inks of its mark: the tree's two marks never merge, the shown file keeps its wash and its `text` wherever the cursor is.
    shown: Option<String>,
    shown_wash: rune::Color,
    text: rune::Color,
    faint: rune::Color,
    accent: rune::Color,
    /// The status letters' words: added, deleted, renamed, each reading 4.5:1 on the selected row (the worst ground a row has); a file pushed to since has the caveat mark, not a letter.
    kit: &'static Kit,
    added: rune::Color,
    deleted: rune::Color,
    muted: rune::Color,
    ticks: HashMap<String, Tick>,
    query: String,
}

/// The column at `width`: the filter and, at its end, the funnel; then the tree. Its inner edge is OpenCode's 1 pt `border` (`ui.panelSidebar`: `session-review-v2-sidebar`), the full
/// height of the column, which takes its room from the contents (so the tree ends inside it); the rows stand 14 pt from it and 8 from the column's start (`border_layout`).
pub fn column<H: ReviewHost>(s: &H, v: &CV<H>, p: &'static Pal, space: &str, width: f32) -> El {
    let nk = kit(p);
    let top = row().key("change-tree-top").w_full().items_center().child(filter(s, p).grow(1.0).min_w(0.0)).child(funnel(s, v, p));
    line_end(col().key("chg-tree").w(width).h_full().fill(p.bg_base), p.border).child(top).child(rows(s, v, p, nk)).children(follow_mark::<H>(v, space))
}

/// What scrolls the tree to the file the diff is at. The follow itself (`TreeActs::change_tree_follow`) is state and takes no `Tx`, which the code view's report of the rows in view does not give; a scroll
/// is a request on a `Tx`. This is an element that stands for it: keyed by how many times the tree followed, so each follow mounts it, and asking when it mounts, in the commit that follow made. It has
/// no size and nothing in it. It mounts again with the tree's column (Walkthrough and back, a resize, the files landing) without a follow: `Pane::take_scroll` says the follow was asked for, and the person's
/// wheel in the tree is not fought. The write is to `scrolled`, which no view reads, so the handler is `live_only` and costs no second build.
fn follow_mark<H: ReviewHost>(v: &CV<H>, space: &str) -> Option<El> {
    let path = v.browse.tree.followed.clone().filter(|_| v.browse.tree.model.visible_len() > 0)?;
    let (follow, space) = (v.browse.tree.follows, space.to_owned());
    Some(el().key(format!("change-tree-follow-{follow}")).size(0.0, 0.0).on_mount(move |s: &mut H, tx: &mut Tx| {
        tx.live_only();
        if s.view_mut(&space).is_some_and(|v| v.browse.tree.take_scroll(follow)) {
            tx.scroll_into_view_in(rundr_change::tree::KEY.to_owned(), path.clone());
        }
    }))
}

/// The funnel, 24 x 24 at the filter's end (STUDY 4.4): it opens the menu of what the tree lists, the scope and the kinds. Lit while the tree is narrowed.
const FUNNEL: &str = "change-tree-funnel";

fn funnel<H: ReviewHost>(s: &H, v: &CV<H>, p: &'static Pal) -> El {
    let narrowed = v.browse.tree.scope != Scope::Changed || v.browse.tree.kind.is_some();
    let open = s.popup().open_at(FUNNEL);
    let b = el()
        .key(FUNNEL)
        .size(24.0, 24.0).radius(rundr_ui::tokens::radius::CONTROL)
        .center()
        .fill(if open { p.layer2 } else { rune::Color::TRANSPARENT })
        .hover(if open { p.layer2 } else { p.hover })
        .press(p.pressed)
        .hover_motion(opencode_ui::style::INSTANT, opencode_ui::style::INSTANT)
        .role("button")
        .label("Files shown")
        .help("Files shown")
        .expanded(open)
        .child(icon(&ic::SLIDERS, 16.0).color(if narrowed { p.text } else { p.icon }));
    row().key("change-tree-funnel-slot").w(32.0).h(28.0).pr(8.0).items_center().child(rundr_ui::buttons::member(b, p).menu_button(FUNNEL, |s: &mut H, tx: &mut Tx| open_funnel(s, tx)))
}

/// What the menu stands on: the scope, and while it is the changed files, the kind each of them has.
fn funnel_menu<V: ReviewViews>(v: &Change<V>) -> Menu {
    let mut menu = Menu::new("Files shown").align(Align::End).min_width(200.0);
    menu = menu.item(row_of("scope-changed", "Changed files", true).checked(v.browse.tree.scope == Scope::Changed)).item(row_of("scope-all", "All files", true).checked(v.browse.tree.scope == Scope::All));
    let counts = v.kind_counts();
    if v.browse.tree.scope == Scope::Changed && v.subject.index.is_some() && counts.iter().filter(|n| **n > 0).count() >= 2 {
        menu = menu.separator().group("Kind").item(row_of("kind-all", &format!("Every kind \u{b7} {}", counts.iter().sum::<usize>()), true).checked(v.browse.tree.kind.is_none()));
        for (kind, n) in Kind::ALL.into_iter().zip(counts).filter(|(_, n)| *n > 0) {
            let off = kind == Kind::Tests && v.kinds.hide_tests;
            let mut item = row_of(&format!("kind-{}", kind.word()), &format!("{} \u{b7} {n}", kind.label()), !off).checked(v.browse.tree.kind == Some(kind));
            if off {
                item = item.hint("Hidden by Hide test files");
            }
            menu = menu.item(item);
        }
    }
    menu
}

fn row_of(id: &str, title: &str, enabled: bool) -> opencode_ui::popup::Item {
    rundr_ui::menu::cmd(id, title, "", enabled)
}

fn open_funnel<H: ReviewHost>(s: &mut H, tx: &mut Tx) {
    let Some(id) = s.change_front().map(str::to_owned) else { return };
    let Some(v) = s.view(&id) else { return };
    let menu = funnel_menu(v);
    s.show_menu(menu, FUNNEL, tx, |s: &mut H, pick: Option<&str>, tx: &mut Tx| match pick {
        Some("scope-changed") => s.change_tree_scope(Scope::Changed, tx),
        Some("scope-all") => s.change_tree_scope(Scope::All, tx),
        Some("kind-all") => s.change_tree_kind(None, tx),
        Some(id) => {
            if let Some(kind) = Kind::ALL.into_iter().find(|k| id == format!("kind-{}", k.word())) {
                s.change_tree_kind(Some(kind), tx);
            }
        }
        None => {}
    });
}

/// The funnel's menu open, for a scene.
pub fn open_in_scene<H: ReviewHost>(s: &mut H) {
    open_funnel(s, &mut Tx::default());
}

/// The filter: 28 pt, no fill until hovered or focused, a magnifier and "Filter files".
fn filter<H: ReviewHost>(s: &H, p: &Pal) -> El {
    opencode_ui::panel_chrome::filter_field(
        p,
        FILTER,
        &s.review().tree_edit,
        "change-tree-filter-field",
        "Filter files",
        |s: &mut H| &mut s.review_mut().tree_edit,
        |_s: &mut H, tx: &mut Tx| tx.focus(rundr_change::tree::KEY, true),
        |s: &mut H, tx: &mut Tx| s.change_tree_filter_clear(tx),
        false,
        |s: &mut H, ev: &KeyEvent, tx: &mut Tx| match ev.key {
            Key::Escape => {
                s.change_tree_filter_clear(tx);
                true
            }
            // Down or Enter: on to the matches.
            Key::Enter | Key::Down => {
                tx.focus(rundr_change::tree::KEY, true);
                true
            }
            _ => false,
        },
    )
}

/// The tree, or what stands in for it while there is none to show.
fn rows<H: ReviewHost>(s: &H, v: &CV<H>, p: &'static Pal, nk: &'static Kit) -> El {
    let reading = v.browse.tree.scope == rundr_change::tree::Scope::All && v.browse.tree.model.is_empty();
    // The tree that landed a moment after its skeleton showed waits out the skeleton's hold (`rundr_ui::loading`).
    if rundr_ui::loading::held(&format!("change-tree-{}", v.subject.load_id), reading) || reading {
        return rundr_ui::skeleton::list(p, "change-tree-loading", 7, 28.0, 10.0, true);
    }
    if v.browse.tree.model.visible_len() == 0 {
        return rundr_ui::empty::state(p, "change-tree-empty", "No file matches", "Nothing in the tree matches the filter.", false, None);
    }
    let mut ticks = HashMap::new();
    for (f, file) in v.body.diff.files().iter().enumerate() {
        if let Some(tick) = v.tick(f) {
            ticks.insert(file.path().to_owned(), tick);
        }
    }
    let c = rundr_ui::tokens::colors(p.dark);
    let words = |hue| c.words_on(hue, Surface::Pressed, Ground::Base);
    let decor = Rc::new(Decor {
        dark: p.dark,
        shown: v.followed_path(),
        shown_wash: p.pressed,
        text: p.text,
        kit: nk,
        faint: c.faint,
        accent: p.accent,
        added: words(Hue::Success),
        deleted: words(Hue::Danger),
        muted: c.muted_on(Surface::Pressed, Ground::Base),
        ticks,
        query: v.browse.tree.query.clone(),
    });
    let mut style = rundr_ui::theme::tree_style(nk);
    style.row_height = ROW_H;
    // The kit washes the row its selection (which the arrows move with the cursor) is on: the wash is the shown file's, drawn by `file_item`, and the cursor's mark is `roving::cursor_row`.
    style.selected = rune::Color::TRANSPARENT;
    Tree::new(model_ref, model_mut, Node::label)
        .row(move |n, row| item(&decor, n, row.cursor.then_some(p)))
        .on_select(|s: &mut H, path: &str, tx: &mut Tx| s.change_tree_select(path, tx))
        .on_menu(|s: &mut H, path: &str, press, tx: &mut Tx| s.open_in_menu(OpenSpot::Path(path.to_owned()), [press.x, press.y], tx))
        .style(style)
        .scroll_bar_styled(rundr_ui::scrolls::pill(p))
        .name("Files")
        .build(s, nk)
        .grow(1.0)
        .min_h(0.0)
        // The rows stand 8 pt from the column's start and 14 from its end (8 and the bar's 6 pt gutter), as OpenCode's Pierre tree (`space::TREE_GUTTER`).
        .pl(rundr_ui::tokens::space::INSET)
        .pr(rundr_ui::tokens::space::INSET + rundr_ui::tokens::space::TREE_GUTTER)
        .no_focus_ring()
        // The kit's own handler is replaced: the arrows only move the row, Enter and a press select, and the leader keys work inside.
        .on_key(|s: &mut H, ev: &KeyEvent, tx: &mut Tx| s.change_tree_key(ev, tx))
}

/// One row: a folder is its name behind a chevron alone; a file its badge and name and a slot at the end for what is notable: the letter of a file added, deleted or renamed, the check of
/// one viewed, the caveat mark for one pushed to since. The counts are in the row's tooltip (`docs/window-features.md`, "The file tree"). A viewed file's name fades; the selected one's never does.
fn item(d: &Decor, n: &Node, cursor: Option<&'static Pal>) -> TreeItem {
    let item = file_item(d, n, !n.dir && d.shown.as_deref() == Some(n.path.as_str()));
    // The tree's cursor row, while the keyboard is on the tree: `row_active` and the inset ring (`rundr_ui::roving::cursor_row`).
    match cursor {
        Some(p) => item.trailing(rundr_ui::roving::cursor_row(p, rundr_change::tree::KEY)),
        None => item,
    }
}

fn file_item(d: &Decor, n: &Node, shown: bool) -> TreeItem {
    if n.dir {
        return tree_icons::item(&n.name, &n.path, true, false, d.dark);
    }
    let e = n.data.clone().unwrap_or_default();
    let viewed = d.ticks.get(&n.path) == Some(&Tick::Viewed);
    let mut item = tree_icons::item(&n.name, &n.path, false, false, d.dark);
    if let Some(word) = rundr_change::tree::mark_in(&n.name, &d.query) {
        item = item.highlight(word);
    }
    // Outside the totals (a lock file, a deleted or binary file), and viewed: the badge is faint (the viewed check and the letter say the rest).
    if viewed || e.dimmed {
        item = item.icon_color(d.faint);
    }
    if shown {
        item = item.trailing(el().key("shown-wash").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radius(rundr_ui::tokens::radius::CONTROL).fill(d.shown_wash).a11y_hidden()).label_color(d.text);
    } else if viewed {
        item = item.label_color(d.faint);
    }
    let (letter, ink) = match e.mark {
        Some(Mark::Added) => (Some("A"), d.added),
        Some(Mark::Deleted) => (Some("D"), d.deleted),
        Some(Mark::Renamed) => (Some("R"), d.muted),
        _ => (None, d.muted),
    };
    // A file that was viewed and has been pushed to since is not viewed: its slot says so (the one place a warning hue is for).
    let updated = d.ticks.get(&n.path) == Some(&Tick::Changed);
    let counts = rundr_change::words::counts(e.added, e.removed);
    let tip = match e.mark {
        _ if updated => "Updated since you viewed it".to_owned(),
        Some(mark) if counts.is_empty() => mark.word().to_owned(),
        Some(mark) => format!("{} \u{b7} {counts}", mark.word()),
        None => counts,
    };
    let slot = row().key("tail").size(16.0, 16.0).center();
    let slot = if viewed {
        slot.child(icon(&ic::CHECK, 14.0).color(d.accent).key("viewed-check"))
    } else if updated {
        slot.child(rundr_ui::caveat::mark(d.kit, "updated", "Updated since you viewed it"))
    } else if let Some(letter) = letter {
        slot.child(text(letter).font(ty::COUNT).color(ink).key("letter"))
    } else {
        slot.child(el().size(16.0, 16.0))
    };
    // The tooltip is on the whole row (the kit's row takes no tooltip, so a layer over it carries it): a modified file has an empty slot, and nobody finds a tooltip there. It is the pointer's alone and on the leading side, so it covers nothing of the diff beside the tree.
    item.trailing(rundr_ui::widgets::pointer_tip(&tip, Some(rune::Side::Left))).trailing(slot)
}

/// The filter's text, after a key: the tree narrows to it (the field cannot say it changed, so the window looks, see `Rundr::filter_sync`).
pub fn filter_changed<H: ReviewHost>(s: &H) -> bool {
    s.change_front().and_then(|id| s.view(id)).is_some_and(|v| v.browse.tree.query != s.review().tree_edit.text)
}
