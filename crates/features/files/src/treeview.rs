//! The tree column of the Files pane, OpenCode's tree (the kit's `Tree` in `opencode-ui`'s style, as the Changes view's file tree is drawn): 28 pt rows,
//! 21.5 per level, a folder as its name behind a chevron, a grey badge for a file's type, the name in 12/500, the pressed overlay on the shown row. Above it a
//! 28 pt filter that has no fill until it is used, with the funnel (what the tree lists: ignored and hidden files), "Expand all" and "Collapse all".
//!
//! What a row says besides its name: **git's letter** at its end (`M`, `A`, `D`, `R`, `U`, `!`: modified blue, added and untracked green, deleted red, the hues of the
//! Changes view's tree; the same status the Changes view's uncommitted source reads) and its name in the base ink where the file changed, muted elsewhere; a folder that
//! has a change somewhere under it a small dot; an ignored file (when they are shown) dim; a link its arrow; something that is not a file (a socket, a
//! device) dim and never opened.

use super::list::Status;
use rundr_ui::tokens::ty;
use super::tree::{Dir, Index, Meta, Model, Node};
use super::{FilesPane, Focus};
use opencode_ui::panel_chrome::ROW_H;
use crate::*;
use rundr_ui::tokens::border::line_end;
use opencode_ui::palette::{Pal, kit};
use opencode_ui::popup::{Align, Menu, MenuButton as _};
use opencode_ui::style::{INSTANT, UI_SMALL};
use rune::{El, Key, KeyEvent, Tx, col, el, icon, row, text};
use rune_kit::{Kit, Tree, TreeItem};
use rune_theme_opencode::{icons as ic, tree_icons};
use rundr_explain::worktree::Letter;
use std::rc::Rc;

/// The key of the filter field's wrapper, and of the funnel.
pub const FILTER: &str = "files-filter";
const FUNNEL: &str = "files-tree-funnel";

fn model_ref<H: FilesView>(s: &H) -> &Model {
    files_front(s).and_then(|id| s.files().panes.get(id)).map_or(&s.files().none_tree, |p| &p.tree.model)
}

fn model_mut<H: FilesHost>(s: &mut H) -> &mut Model {
    let shown = files_front(s).map(str::to_owned).filter(|id| s.files().panes.contains_key(id));
    let files = s.files_mut();
    match shown {
        Some(id) => &mut files.panes.get_mut(&id).expect("checked").tree.model,
        None => &mut files.none_tree,
    }
}

/// What the rows know that the model does not.
struct Decor {
    status: Status,
    dark: bool,
    faint: rune::Color,
    text: rune::Color,
}

/// The column at `width`: the filter and its tools, then the tree.
pub fn column<H: FilesView>(s: &H, pane: &FilesPane, p: &'static Pal, space: &str, width: f32, narrow: bool) -> El {
    let nk = kit(p);
    let top = row().key("files-tree-top").w_full().h(40.0).px(8.0).pb(4.0).pt(8.0).gap(2.0).items_center().child(filter::<H>(pane, p, space).grow(1.0).min_w(0.0)).child(tools(s, pane, p, space));
    let mut c = col().key("files-tree-col").w(width).h_full().fill(p.bg_base).child(top).child(rows(s, pane, p, nk));
    if let Some(more) = more(pane, p) {
        c = c.child(more);
    }
    // Beside the file the column's inner edge is OpenCode's 1 pt `border` (`ui.panelSidebar`), the full height, taking its room from the contents.
    if narrow { c } else { line_end(c, p.border) }
}

/// The filter: 28 pt, no fill until hovered or focused, a magnifier and "Filter files".
fn filter<H: FilesView>(pane: &FilesPane, p: &Pal, space: &str) -> El {
    let (edit_sp, clear_sp, key_sp) = (space.to_owned(), space.to_owned(), space.to_owned());
    opencode_ui::panel_chrome::filter_field(
        p,
        FILTER,
        &pane.filter,
        "files-filter-field",
        "Filter files",
        move |s: &mut H| {
            let files = s.files_mut();
            match files.panes.get_mut(&edit_sp) {
                Some(pane) => &mut pane.filter,
                None => &mut files.none_edit,
            }
        },
        |_s: &mut H, tx: &mut Tx| tx.focus(super::tree::KEY, true),
        move |s: &mut H, tx: &mut Tx| files_filter_clear(s, &clear_sp, tx),
        false,
        move |s: &mut H, ev: &KeyEvent, tx: &mut Tx| match ev.key {
            Key::Escape => {
                files_filter_clear(s, &key_sp, tx);
                true
            }
            // Down or Enter: on to the matches.
            Key::Enter | Key::Down => {
                tx.focus(super::tree::KEY, true);
                true
            }
            _ => false,
        },
    )
}

/// The funnel, "Expand all" and "Collapse all", 24 x 24 each.
fn tools<H: FilesView>(s: &H, pane: &FilesPane, p: &'static Pal, space: &str) -> El {
    let open = s.menu_open_at(FUNNEL);
    let narrowed = pane.tree.show_ignored || pane.tree.show_hidden;
    let funnel = el()
        .key(FUNNEL)
        .size(24.0, 24.0).radius(rundr_ui::tokens::radius::CONTROL)
        .center()
        .fill(if open { p.layer2 } else { rune::Color::TRANSPARENT })
        .hover(if open { p.layer2 } else { p.hover })
        .press(p.pressed)
        .hover_motion(INSTANT, INSTANT)
        .role("button")
        .label("Files shown")
        .help("Files shown")
        .expanded(open)
        .child(icon(&ic::SLIDERS, 16.0).color(if narrowed { p.text } else { p.icon }));
    let sp = space.to_owned();
    let funnel = rundr_ui::buttons::leaves_keys(funnel).menu_button(FUNNEL, move |s: &mut H, tx: &mut Tx| open_funnel(s, &sp, tx));
    let (sp_in, sp_out) = (space.to_owned(), space.to_owned());
    let expand = super::view::tool(p, "files-expand-all", &ic::EXPAND, "Expand all folders", false).on_press_tx(move |s: &mut H, tx: &mut Tx| files_expand_all(s, &sp_in, tx));
    let collapse = super::view::tool(p, "files-collapse-all", &ic::COLLAPSE, "Collapse all folders", false).on_press_tx(move |s: &mut H, tx: &mut Tx| files_collapse_all(s, &sp_out, tx));
    row().key("files-tree-tools").gap(2.0).items_center().child(funnel).child(rundr_ui::widgets::tip(expand, "Expand all folders")).child(rundr_ui::widgets::tip(collapse, "Collapse all folders"))
}

fn open_funnel(s: &mut dyn FilesHost, space: &str, tx: &mut Tx) {
    let Some(pane) = s.files().panes.get(space) else { return };
    let menu = Menu::new("Files shown")
        .align(Align::End)
        .min_width(220.0)
        .item(rundr_ui::menu::cmd("show-ignored", "Show ignored files", "", true).checked(pane.tree.show_ignored))
        .item(rundr_ui::menu::cmd("show-hidden", "Show hidden files", "", true).checked(pane.tree.show_hidden));
    let space = space.to_owned();
    s.show_menu(
        menu,
        FUNNEL,
        tx,
        Box::new(move |s: &mut dyn FilesHost, pick: Option<&str>, tx: &mut Tx| match pick {
            Some("show-ignored") => {
                let on = !s.settings().files_show_ignored;
                files_set_shown(s, &space, Some(on), None, tx)
            }
            Some("show-hidden") => {
                let on = !s.settings().files_show_hidden;
                files_set_shown(s, &space, None, Some(on), tx)
            }
            _ => {}
        }),
    );
}

/// The funnel's menu open, for a scene.
pub fn open_in_scene(s: &mut dyn FilesHost, space: &str) {
    open_funnel(s, space, &mut Tx::default());
}

/// The tree, or what stands in for it while there is none to show.
fn rows<H: FilesView>(s: &H, pane: &FilesPane, p: &'static Pal, nk: &'static Kit) -> El {
    let said = |title: &str, detail: &str| rundr_ui::empty::state(p, "files-tree-empty", title, detail, false, None);
    let reading = matches!(pane.tree.dirs.get(""), None | Some(Dir::Loading(_)));
    // The folder that was read a moment after its skeleton showed waits out the skeleton's hold (`rundr_ui::loading`).
    let held = rundr_ui::loading::held(&format!("files-tree-{}", pane.root.display()), reading);
    match pane.tree.dirs.get("") {
        None | Some(Dir::Loading(_)) => return rundr_ui::skeleton::list(p, "files-tree-loading", 7, ROW_H, 10.0, true),
        Some(Dir::Ready(_)) if held => return rundr_ui::skeleton::list(p, "files-tree-loading", 7, ROW_H, 10.0, true),
        Some(Dir::Failed(why)) => return said("Can\u{2019}t read this folder", why),
        Some(Dir::Ready(_)) => {}
    }
    if pane.tree.model.visible_len() == 0 {
        let loading = pane.tree.filtering() && matches!(pane.tree.index, Index::Loading(_));
        if loading {
            return rundr_ui::problem::Waiting::<H>::new("files-tree-wait", "Looking through the folder\u{2026}").build(nk);
        }
        return if pane.tree.filtering() { said("No file matches", "Nothing in this folder matches the filter.") } else { said("This folder is empty", "There is nothing in it to open.") };
    }
    let decor = Rc::new(Decor { status: pane.status.clone(), dark: p.dark, faint: p.faint, text: p.text });
    let mut style = rundr_ui::theme::tree_style(nk);
    style.row_height = ROW_H;
    Tree::new(model_ref::<H>, model_mut::<H>, Node::label)
        .row(move |n, row| item(&decor, n, row.cursor.then_some(p)))
        .on_select(|s: &mut H, path: &str, tx: &mut Tx| files_tree_select(s, path, tx))
        .on_open(|s: &mut H, path: &str, tx: &mut Tx| files_tree_open(s, path, tx))
        .on_toggle(|s: &mut H, path: &str, open: bool, tx: &mut Tx| files_tree_toggled(s, path, open, tx))
        .on_menu(|s: &mut H, path: &str, press, tx: &mut Tx| super::menu::tree_row(s, path, [press.x, press.y], tx))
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
        .on_focus_within_change(|s: &mut H, within: bool, _tx: &mut Tx| {
            if within {
                cursor_on_shown(s);
            }
        })
        // The kit's own handler is replaced: the arrows only move the row, Enter and a press select, and the leader keys work inside.
        .on_key(|s: &mut H, ev: &KeyEvent, tx: &mut Tx| files_key(s, ev, tx, true))
}

/// The keyboard came to the tree: its cursor starts on the file shown (else the first row), where it has none yet (`docs/design-system.md`, "The focused row of a list or tree").
fn cursor_on_shown(s: &mut dyn FilesHost) {
    let Some(space) = files_front(s).map(str::to_owned) else { return };
    let Some(pane) = s.files_mut().panes.get_mut(&space) else { return };
    if pane.tree.model.cursor().is_some() {
        return;
    }
    // The file shown, else the first row: exactly one row has the cursor while the tree has the keyboard.
    let shown = pane.tabs.shown().map(|t| t.path.clone()).filter(|p| pane.tree.model.contains(p));
    if let Some(path) = shown.or_else(|| pane.tree.model.visible_id(0).map(str::to_owned)) {
        pane.tree.model.select(&path);
    }
}

/// One row.
fn item(d: &Decor, n: &Node, cursor: Option<&'static Pal>) -> TreeItem {
    let item = row_item(d, n);
    // The tree's cursor row, while the keyboard is on the tree: `row_active` and the inset ring (`rundr_ui::roving::cursor_row`).
    match cursor {
        Some(p) => item.trailing(rundr_ui::roving::cursor_row(p, super::tree::KEY)),
        None => item,
    }
}

fn row_item(d: &Decor, n: &Node) -> TreeItem {
    let meta: Meta = n.data.clone().unwrap_or_default();
    let mut item = tree_icons::item(&n.name, &n.path, n.dir, false, d.dark);
    let letter = d.status.letter(&n.path);
    if n.dir {
        // A folder is its name behind a chevron and nothing else: a dot that nothing explains says nothing.
        if meta.ignored {
            item = item.label_color(d.faint);
        }
        return item;
    }
    if meta.ignored || meta.special.is_some() || meta.link.as_ref().is_some_and(|l| l.broken) {
        item = item.label_color(d.faint).icon_color(d.faint);
    } else if letter.is_some() {
        item = item.label_color(d.text);
    }
    let tip = match (&meta.link, meta.special, letter) {
        (Some(l), _, _) if l.broken => format!("A broken link to {}", l.target),
        (Some(l), _, _) if l.outside => format!("A link to {}, outside this folder: it opens only after you say so", l.target),
        (Some(l), _, _) => format!("A link to {}", l.target),
        (None, Some(what), _) => format!("{what}: never opened here"),
        (None, None, Some(l)) => l.word().to_owned(),
        _ if meta.ignored => "Ignored by git".to_owned(),
        _ => String::new(),
    };
    let slot = row().key("tail").size(16.0, 16.0).center().help(tip);
    let slot = if let Some(l) = letter {
        slot.child(text(glyph_of(l)).font(ty::COUNT).color(if meta.ignored { d.faint } else { letter_ink_of(d.dark, l) }).key("letter"))
    } else if meta.link.is_some() {
        slot.child(icon(&ic::OUTLINE_ARROW_UP_RIGHT, 12.0).color(d.faint).key("link"))
    } else {
        slot.child(el().size(16.0, 16.0))
    };
    item.trailing(slot)
}

/// The letter a row ends with: git's own, but `U` for a file git does not track (`?` needs the manual).
fn glyph_of(l: Letter) -> &'static str {
    if l == Letter::Untracked { "U" } else { l.glyph() }
}

/// The ink of a letter: the same three hues as the Changes view's tree (added green, modified blue, deleted red), in the words form that reads 4.5:1 on the ground.
fn letter_ink_of(dark: bool, l: Letter) -> rune::Color {
    let c = rundr_ui::tokens::colors(dark);
    match l {
        Letter::Added | Letter::Untracked => c.success_text,
        Letter::Deleted | Letter::Conflict => c.danger_text,
        Letter::Modified | Letter::Renamed => c.info_text,
    }
}

/// How many the filter shows of how many it found, under the tree.
fn more(pane: &FilesPane, p: &Pal) -> Option<El> {
    let (shown, total) = pane.tree.counts();
    (total > shown).then(|| row().key("files-tree-more").w_full().h(28.0).px(12.0).center_y().child(text(format!("{shown} of {total} shown: type more to narrow it")).font(UI_SMALL).color(p.muted).key("files-tree-more-text").single_line()))
}

/// A press of a row: a file opens in the preview tab, a link that leaves the folder asks first, a folder only takes the cursor (the chevron opens it).
pub fn files_tree_select(s: &mut dyn FilesHost, path: &str, tx: &mut Tx) {
    let Some(space) = files_front(s).map(str::to_owned) else { return };
    let Some(pane) = s.files_mut().panes.get_mut(&space) else { return };
    pane.focus = Focus::Tree;
    let Some(node) = pane.tree.model.get(path) else { return };
    if node.dir {
        return;
    }
    if let Some(why) = node.data.as_ref().and_then(|m| m.special) {
        s.toast("Not opened", &format!("This is {why}, not a file."), false);
        return;
    }
    let broken = node.data.as_ref().and_then(|m| m.link.as_ref()).is_some_and(|l| l.broken);
    if broken {
        s.toast("Not opened", "This link points at nothing.", false);
        return;
    }
    let link_dir = node.data.as_ref().and_then(|m| m.link.as_ref()).is_some_and(|l| l.dir);
    if link_dir {
        s.toast("Not opened", "A link to a folder is not followed.", false);
        return;
    }
    if let Err(why) = files_open_path(s, &space, path, None, false, false, tx) {
        s.toast("Files", &why, false);
    }
    // A press of a row keeps the keys in the tree: j and k go on browsing.
    if let Some(pane) = s.files_mut().panes.get_mut(&space) {
        pane.focus = Focus::Tree;
    }
    tx.focus(super::tree::KEY, true);
}

/// A double press (or Return on a leaf): the file is opened and kept.
pub fn files_tree_open(s: &mut dyn FilesHost, path: &str, tx: &mut Tx) {
    let Some(space) = files_front(s).map(str::to_owned) else { return };
    if s.files().panes.get(&space).and_then(|p| p.tree.model.get(path)).is_some_and(|n| n.dir) {
        return;
    }
    if let Err(why) = files_open_path(s, &space, path, None, true, false, tx) {
        s.toast("Files", &why, false);
    }
}

/// A folder was opened or closed by a press of its chevron or a key.
pub fn files_tree_toggled(s: &mut dyn FilesHost, path: &str, open: bool, tx: &mut Tx) {
    let Some(space) = files_front(s).map(str::to_owned) else { return };
    let Some(pane) = s.files_mut().panes.get_mut(&space) else { return };
    if pane.tree.filtering() {
        return;
    }
    pane.tree.set_open(path, open);
    if open {
        files_ensure_dir(s, &space, path, tx);
    }
    if let Some(pane) = s.files_mut().panes.get_mut(&space) {
        pane.tree.rebuild();
    }
    files_remember(s, &space);
}

/// The filter's text changed: the tree narrows (and the index is read, the first time).
pub fn files_filter_changed(s: &mut dyn FilesHost, space: &str, tx: &mut Tx) {
    let Some(pane) = s.files_mut().panes.get_mut(space) else { return };
    pane.tree.query = pane.filter.text.clone();
    let filtering = pane.tree.filtering();
    pane.tree.rebuild();
    if filtering {
        files_ensure_index(s, space, tx);
    }
}

/// Escape in the filter, or its clear button: the filter is empty and the keys are the tree's.
pub fn files_filter_clear(s: &mut dyn FilesHost, space: &str, tx: &mut Tx) {
    if let Some(pane) = s.files_mut().panes.get_mut(space) {
        pane.filter = rune::TextEdit::new("");
        pane.tree.query.clear();
        pane.tree.rebuild();
    }
    tx.focus(super::tree::KEY, true);
}

/// "Expand all": every folder known is open, the ones not read are read (a few hundred, at most).
pub fn files_expand_all(s: &mut dyn FilesHost, space: &str, tx: &mut Tx) {
    let Some(pane) = s.files_mut().panes.get_mut(space) else { return };
    let need = pane.tree.expand_all();
    let capped = need.len() >= super::tree::EXPAND_FOLDERS;
    for dir in need {
        files_ensure_dir(s, space, &dir, tx);
    }
    if capped {
        s.toast("Expand all", &format!("Opened the first {} folders; the rest stay closed.", super::tree::EXPAND_FOLDERS), false);
    }
    files_remember(s, space);
}

pub fn files_collapse_all(s: &mut dyn FilesHost, space: &str, _tx: &mut Tx) {
    if let Some(pane) = s.files_mut().panes.get_mut(space) {
        pane.tree.collapse_all();
    }
    files_remember(s, space);
}

/// The funnel's switches: ignored files and hidden files shown or not (the settings; every pane is read again).
pub fn files_set_shown(s: &mut dyn FilesHost, _space: &str, ignored: Option<bool>, hidden: Option<bool>, tx: &mut Tx) {
    if let Some(v) = ignored {
        s.settings_mut().files_show_ignored = v;
    }
    if let Some(v) = hidden {
        s.settings_mut().files_show_hidden = v;
    }
    s.settings_changed();
    files_apply_settings(s, tx);
}

/// The settings that decide what the tree lists changed: every pane lists its folders again.
pub fn files_apply_settings(s: &mut dyn FilesHost, tx: &mut Tx) {
    let (ignored, hidden) = (s.settings().files_show_ignored, s.settings().files_show_hidden);
    let spaces: Vec<String> = s.files().panes.keys().cloned().collect();
    for space in spaces {
        let Some(pane) = s.files_mut().panes.get_mut(&space) else { continue };
        if (pane.tree.show_ignored, pane.tree.show_hidden) == (ignored, hidden) {
            continue;
        }
        pane.tree.show_ignored = ignored;
        pane.tree.show_hidden = hidden;
        // What was read is read again: the folders that are open, the root, and the filter's index.
        let open: Vec<String> = pane.tree.dirs.keys().cloned().collect();
        pane.tree.dirs.clear();
        pane.tree.index = Index::None;
        for rel in open {
            files_ensure_dir(s, &space, &rel, tx);
        }
        files_ensure_dir(s, &space, "", tx);
    }
}

