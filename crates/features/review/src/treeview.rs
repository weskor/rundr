//! The file tree of the Changes view, as OpenCode draws its Review tree (`rune_theme_opencode::tree_icons`, the kit's `Tree` in its style): 28 pt rows,
//! 21.5 per level, folders as a chevron alone, a grey badge for the file's type, the name in 12/500, the pressed overlay on the selected row. Under
//! a 28 pt filter that has no fill until it is used. A file's row ends in its counts, `+N −M` in tabular figures (a side that is 0 is left out), and its status letter
//! (A, M, D, R) in Pierre's status colours (the theme's success, info and danger with Code colours "From the theme"); a viewed file has its badge faint and a check where the
//! letter would be (the name is `PIERRE`'s 12/500 in the muted ink).

use crate::OpenSpot;
use crate::prelude::*;
use rundr_change::tree::{Mark, Model, Node, Scope};
use opencode_ui::popup::{Align, Menu, MenuButton as _};
use rundr_explain::kinds::Kind;
use rundr_ui::layout::bar::ROW_H;
use opencode_ui::palette::{Pal, kit};
use opencode_ui::focus::FocusExt as _;
use rundr_ui::tokens::border::line_end;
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
    faint: rune::Color,
    success: rune::Color,
    warning: rune::Color,
    /// The folder dot's colour and the counts' (Pierre's, or the theme's), each made legible on the tree's ground.
    modified: rune::Color,
    /// The status letters' colours: the same, except that Pierre's light ones are the darker shades of the name.
    letters: rundr_ui::theme::FileMarks,
    adds: rune::Color,
    dels: rune::Color,
    /// The colours a file's name is tinted in by its status (Pierre's code colours only), as they are (Pierre's in dark, the darker shades in light).
    names: Option<rundr_ui::theme::FileMarks>,
    muted: rune::Color,
    ticks: HashMap<String, Tick>,
    query: String,
}

/// The column at `width`: the filter and, at its end, the funnel; then the tree. Its inner edge is OpenCode's 1 pt `border` (`ui.panelSidebar`: `session-review-v2-sidebar`), the full
/// height of the column, which takes its room from the contents (so the tree ends inside it); the rows stand 14 pt from it and 8 from the column's start (`border_layout`).
pub fn column<H: ReviewHost>(s: &H, v: &CV<H>, p: &'static Pal, width: f32) -> El {
    let nk = kit(p);
    let top = row().key("change-tree-top").w_full().items_center().child(filter(s, p).grow(1.0).min_w(0.0)).child(funnel(s, v, p));
    line_end(col().key("chg-tree").w(width).h_full().fill(p.bg_base), p.border).child(top).child(rows(s, v, p, nk))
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
    row().key("change-tree-funnel-slot").w(32.0).h(28.0).pr(8.0).items_center().child(rundr_ui::buttons::leaves_keys(b).menu_button(FUNNEL, |s: &mut H, tx: &mut Tx| open_funnel(s, tx)))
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
                item = item.hint("Hidden: turn off Hide test files (space h)");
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
    let said = |words: &str| col().key("change-tree-empty").w_full().grow(1.0).min_h(0.0).items_center().px(10.0).pt(8.0).child(text(words.to_owned()).font(opencode_ui::style::UI_SMALL).color(p.muted).wrap().key("tree-said"));
    let reading = v.browse.tree.scope == rundr_change::tree::Scope::All && v.browse.tree.model.is_empty();
    // The tree that landed a moment after its skeleton showed waits out the skeleton's hold (`rundr_ui::loading`).
    if rundr_ui::loading::held(&format!("change-tree-{}", v.subject.load_id), reading) || reading {
        return rundr_ui::skeleton::list(p, "change-tree-loading", 7, 28.0, 10.0, true);
    }
    if v.browse.tree.model.visible_len() == 0 {
        return said("No file matches");
    }
    let mut ticks = HashMap::new();
    for (f, file) in v.body.diff.files().iter().enumerate() {
        if let Some(tick) = v.tick(f) {
            ticks.insert(file.path().to_owned(), tick);
        }
    }
    let (marks, on) = (rundr_ui::theme::file_marks(p.dark), |c| rundr_ui::theme::legible(c, p.bg_base, p.dark, 3.0));
    // The letter is Pierre's colour made legible, except in the light appearance, where it is the name's darker shade (the same hue, 4.5:1 on the row and the selected row).
    let names = rundr_ui::theme::name_marks(p.dark);
    let letters = match names {
        Some(n) if !p.dark => n,
        _ => rundr_ui::theme::FileMarks { added: on(marks.added), modified: on(marks.modified), deleted: on(marks.deleted) },
    };
    let decor = Rc::new(Decor {
        dark: p.dark,
        faint: p.faint,
        success: p.success,
        warning: p.warning,
        modified: on(marks.modified),
        letters,
        adds: on(p.diff.add_text),
        dels: on(p.diff.del_text),
        names,
        muted: p.muted,
        ticks,
        query: v.browse.tree.query.clone(),
    });
    let mut style = tree_icons::style(nk);
    style.row_height = ROW_H;
    Tree::new(model_ref, model_mut, Node::label)
        .row(move |n, _| item(&decor, n))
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
        .focus_inset(p)
        // The kit's own handler is replaced: the arrows only move the row, Enter and a press select, and the leader keys work inside.
        .on_key(|s: &mut H, ev: &KeyEvent, tx: &mut Tx| s.change_tree_key(ev, tx))
}

/// One row: a folder is its name behind a chevron, a file its badge and name and a slot at the end for what is notable.
fn item(d: &Decor, n: &Node) -> TreeItem {
    if n.dir {
        let folder = tree_icons::item(&n.name, &n.path, true, false, d.dark);
        // A folder with changes in it has a dot at its end (Pierre's tree), in the modified colour.
        let changed = n.data.as_ref().map_or(0, |e| e.changed_files);
        let dot = el().key("changed-dot").size(6.0, 6.0).radius(rundr_ui::tokens::radius::round(6.0)).fill(d.modified);
        return if changed > 0 { folder.trailing(row().key("tail").size(16.0, 16.0).center().help(format!("{changed} changed")).child(dot)) } else { folder };
    }
    let e = n.data.clone().unwrap_or_default();
    let viewed = d.ticks.get(&n.path) == Some(&Tick::Viewed);
    let mut item = tree_icons::item(&n.name, &n.path, false, false, d.dark);
    if let Some(word) = rundr_change::tree::mark_in(&n.name, &d.query) {
        item = item.highlight(word);
    }
    // Outside the totals (a lock file, a deleted or binary file), and viewed: the badge is faint. The name keeps the muted ink, which is 4.5:1 or more on the
    // tree's fill in both appearances where the faint one is not (the viewed check and the letter say the rest).
    if viewed || e.dimmed {
        item = item.icon_color(d.faint);
    }
    // Pierre tints the file's NAME by its status as well as the letter, on a selected row too (a folder's name stays plain).
    if let Some(names) = &d.names {
        match e.mark {
            Some(Mark::Added) => item = item.label_color(names.added),
            Some(Mark::Modified) => item = item.label_color(names.modified),
            Some(Mark::Deleted) => item = item.label_color(names.deleted),
            _ => {}
        }
    }
    let counts = format!("+{} \u{2212}{}", e.added, e.removed);
    let (letter, ink) = match e.mark {
        Some(Mark::Added) => (Some("A"), d.letters.added),
        Some(Mark::Modified) => (Some("M"), d.letters.modified),
        Some(Mark::Deleted) => (Some("D"), d.letters.deleted),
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
    // The counts, `+N \u{2212}M` (a side that is 0 is left out), in tabular figures that end where the letter's slot begins: the same figures stand under each other.
    let figures = rune::TextStyle::new(11.0, 450.0).lh(14.0).features("'tnum' 1");
    let count = |key: &'static str, sign: &str, n: u32, ink: rune::Color| (n > 0).then(|| text(format!("{sign}{n}")).font(figures).color(ink).single_line().key(key));
    let tail = row().key("tail-counts").items_center().gap(6.0).children(count("adds", "+", e.added, d.adds)).children(count("dels", "\u{2212}", e.removed, d.dels)).child(slot);
    item.trailing(tail)
}

/// The filter's text, after a key: the tree narrows to it (the field cannot say it changed, so the window looks, see `Rundr::filter_sync`).
pub fn filter_changed<H: ReviewHost>(s: &H) -> bool {
    s.change_front().and_then(|id| s.view(id)).is_some_and(|v| v.browse.tree.query != s.review().tree_edit.text)
}
