//! The tree column of the Files pane, OpenCode's tree (the kit's `Tree` in `opencode-ui`'s style, as the Changes view's file tree is drawn): 28 pt rows,
//! 21.5 per level, a folder as its name behind a chevron, a grey badge for a file's type, the name in 12/500, the pressed overlay on the shown row. Above it a
//! 28 pt filter that has no fill until it is used, with the funnel (what the tree lists: ignored and hidden files), "Expand all" and "Collapse all".
//!
//! What a row says besides its name: **git's letter** at its end (`M`, `A`, `D`, `R`, `?`, `!`: added, untracked and deleted in their own inks, the
//! rest muted; the same status the Changes view's uncommitted source reads) and its name in the base ink where the file changed, muted elsewhere; a folder that
//! has a change somewhere under it a small dot; an ignored file (when they are shown) dim; a link its arrow; something that is not a file (a socket, a
//! device) dim and never opened.

use super::list::Status;
use super::tree::{Dir, Index, Meta, Model, Node};
use super::{FilesPane, Focus};
use crate::change::next::frame::ROW_H;
use crate::state::Rundr;
use opencode_ui::focus::FocusExt as _;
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

fn model_ref(s: &Rundr) -> &Model {
    s.files_front().and_then(|id| s.files.panes.get(id)).map_or(&s.files.none_tree, |p| &p.tree.model)
}

fn model_mut(s: &mut Rundr) -> &mut Model {
    match s.files_front().map(str::to_owned) {
        Some(id) if s.files.panes.contains_key(&id) => &mut s.files.panes.get_mut(&id).expect("checked").tree.model,
        _ => &mut s.files.none_tree,
    }
}

/// What the rows know that the model does not.
struct Decor {
    status: Status,
    dark: bool,
    faint: rune::Color,
    muted: rune::Color,
    text: rune::Color,
    success: rune::Color,
    danger: rune::Color,
    icon_muted: rune::Color,
}

/// The column at `width`: the filter and its tools, then the tree.
pub fn column(s: &Rundr, pane: &FilesPane, p: &'static Pal, space: &str, width: f32, narrow: bool) -> El {
    let nk = kit(p);
    let top = row().key("files-tree-top").w_full().h(40.0).px(8.0).pb(4.0).pt(8.0).gap(2.0).items_center().child(filter(pane, p, space).grow(1.0).min_w(0.0)).child(tools(s, pane, p, space));
    let mut c = col().key("files-tree-col").w(if narrow { width } else { width - 0.5 }).h_full().fill(p.bg_base).child(top).child(rows(s, pane, p, nk));
    if let Some(more) = more(pane, p) {
        c = c.child(more);
    }
    if narrow {
        return c;
    }
    row().key("files-tree-wrap").w(width).h_full().child(c).child(el().key("files-tree-rule").w(0.5).h_full().fill(p.border_muted).a11y_hidden())
}

/// The filter: 28 pt, no fill until hovered or focused, a magnifier and "Filter files".
fn filter(pane: &FilesPane, p: &Pal, space: &str) -> El {
    let (edit_sp, clear_sp, key_sp) = (space.to_owned(), space.to_owned(), space.to_owned());
    opencode_ui::panel_chrome::filter_field(
        p,
        FILTER,
        &pane.filter,
        "files-filter-field",
        "Filter files",
        move |s: &mut Rundr| match s.files.panes.get_mut(&edit_sp) {
            Some(pane) => &mut pane.filter,
            None => &mut s.files.none_edit,
        },
        |_s: &mut Rundr, tx: &mut Tx| tx.focus(super::tree::KEY, true),
        move |s: &mut Rundr, tx: &mut Tx| s.files_filter_clear(&clear_sp, tx),
        false,
        move |s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| match ev.key {
            Key::Escape => {
                s.files_filter_clear(&key_sp, tx);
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
fn tools(s: &Rundr, pane: &FilesPane, p: &'static Pal, space: &str) -> El {
    let open = s.oc.popup.open_at(FUNNEL);
    let narrowed = pane.tree.show_ignored || pane.tree.show_hidden;
    let funnel = el()
        .key(FUNNEL)
        .size(24.0, 24.0).radius(crate::tokens::radius::CONTROL)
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
    let funnel = crate::change::view::leaves_keys(funnel).menu_button(FUNNEL, move |s: &mut Rundr, tx: &mut Tx| open_funnel(s, &sp, tx));
    let (sp_in, sp_out) = (space.to_owned(), space.to_owned());
    let expand = super::view::tool(p, "files-expand-all", &ic::EXPAND, "Expand all folders", false).on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.files_expand_all(&sp_in, tx));
    let collapse = super::view::tool(p, "files-collapse-all", &ic::COLLAPSE, "Collapse all folders", false).on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.files_collapse_all(&sp_out, tx));
    row().key("files-tree-tools").gap(2.0).items_center().child(funnel).child(crate::views::tip(expand, "Expand all folders")).child(crate::views::tip(collapse, "Collapse all folders"))
}

fn open_funnel(s: &mut Rundr, space: &str, tx: &mut Tx) {
    let Some(pane) = s.files.panes.get(space) else { return };
    let menu = Menu::new("Files shown")
        .align(Align::End)
        .min_width(220.0)
        .item(crate::change::next::host::cmd("show-ignored", "Show ignored files", "", true).checked(pane.tree.show_ignored))
        .item(crate::change::next::host::cmd("show-hidden", "Show hidden files", "", true).checked(pane.tree.show_hidden));
    let space = space.to_owned();
    s.next_menu(menu, FUNNEL, tx, move |s: &mut Rundr, pick: Option<&str>, tx: &mut Tx| match pick {
        Some("show-ignored") => s.files_set_shown(&space, Some(!s.settings.files_show_ignored), None, tx),
        Some("show-hidden") => s.files_set_shown(&space, None, Some(!s.settings.files_show_hidden), tx),
        _ => {}
    });
}

/// The funnel's menu open, for a scene.
pub fn open_in_scene(s: &mut Rundr, space: &str) {
    open_funnel(s, space, &mut Tx::default());
}

/// The tree, or what stands in for it while there is none to show.
fn rows(s: &Rundr, pane: &FilesPane, p: &'static Pal, nk: &'static Kit) -> El {
    let said = |words: String| col().key("files-tree-empty").w_full().grow(1.0).min_h(0.0).items_center().px(10.0).pt(8.0).child(text(words).font(UI_SMALL).color(p.muted).wrap().key("files-tree-said"));
    match pane.tree.dirs.get("") {
        None | Some(Dir::Loading(_)) => return rundr_ui::skeleton::list(p, "files-tree-loading", 7, ROW_H, 10.0, true),
        Some(Dir::Failed(why)) => return said(format!("Can\u{2019}t read this folder: {why}")),
        Some(Dir::Ready(_)) => {}
    }
    if pane.tree.model.visible_len() == 0 {
        return said(if pane.tree.filtering() { if matches!(pane.tree.index, Index::Loading(_)) { "Reading the files\u{2026}" } else { "No file matches" } } else { "This folder is empty" }.to_owned());
    }
    let decor = Rc::new(Decor { status: pane.status.clone(), dark: p.dark, faint: p.faint, muted: p.muted, text: p.text, success: p.success, danger: p.danger, icon_muted: p.icon_muted });
    let mut style = tree_icons::style(nk);
    style.row_height = ROW_H;
    Tree::new(model_ref, model_mut, Node::label)
        .row(move |n, _| item(&decor, n))
        .on_select(|s: &mut Rundr, path: &str, tx: &mut Tx| s.files_tree_select(path, tx))
        .on_open(|s: &mut Rundr, path: &str, tx: &mut Tx| s.files_tree_open(path, tx))
        .on_toggle(|s: &mut Rundr, path: &str, open: bool, tx: &mut Tx| s.files_tree_toggled(path, open, tx))
        .on_menu(|s: &mut Rundr, path: &str, press, tx: &mut Tx| super::menu::tree_row(s, path, [press.x, press.y], tx))
        .style(style)
        .scroll_bar_styled(crate::scrolls::pill(p))
        .name("Files")
        .build(s, nk)
        .grow(1.0)
        .min_h(0.0)
        .focus_inset(p)
        // The kit's own handler is replaced: the arrows only move the row, Enter and a press select, and the leader keys work inside.
        .on_key(|s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| s.files_key(ev, tx, true))
}

/// One row.
fn item(d: &Decor, n: &Node) -> TreeItem {
    let meta: Meta = n.data.clone().unwrap_or_default();
    let mut item = tree_icons::item(&n.name, &n.path, n.dir, false, d.dark);
    let letter = d.status.letter(&n.path);
    if n.dir {
        // A folder is its name behind a chevron; one with a change somewhere under it has a dot where a file's letter would be.
        if meta.ignored {
            item = item.label_color(d.faint);
        }
        if d.status.under(&n.path) || letter.is_some() {
            item = item.trailing(el().key("tail").size(16.0, 16.0).center().help("Has changes").child(el().key("files-dirty").size(6.0, 6.0).radius(crate::tokens::radius::round(6.0)).fill(d.icon_muted)));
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
        slot.child(text(l.glyph()).font(rune::TextStyle::new(11.0, 530.0).lh(11.0).features("'tnum' 1")).color(if meta.ignored { d.faint } else { letter_ink_of(&PalInks { success: d.success, danger: d.danger, muted: d.muted }, l) }).key("letter"))
    } else if meta.link.is_some() {
        slot.child(icon(&ic::OUTLINE_ARROW_UP_RIGHT, 12.0).color(d.faint).key("link"))
    } else {
        slot.child(el().size(16.0, 16.0))
    };
    item.trailing(slot)
}

/// The three inks a letter is drawn in, for a row that has no `Pal` (a row is built from what [`Decor`] kept).
struct PalInks {
    success: rune::Color,
    danger: rune::Color,
    muted: rune::Color,
}

fn letter_ink_of(i: &PalInks, l: Letter) -> rune::Color {
    match l {
        Letter::Added | Letter::Untracked => i.success,
        Letter::Deleted | Letter::Conflict => i.danger,
        Letter::Modified | Letter::Renamed => i.muted,
    }
}

/// How many the filter shows of how many it found, under the tree.
fn more(pane: &FilesPane, p: &Pal) -> Option<El> {
    let (shown, total) = pane.tree.counts();
    (total > shown).then(|| row().key("files-tree-more").w_full().h(28.0).px(12.0).center_y().child(text(format!("{shown} of {total} shown: type more to narrow it")).font(UI_SMALL).color(p.muted).key("files-tree-more-text").single_line()))
}

impl Rundr {
    /// A press of a row: a file opens in the preview tab, a link that leaves the folder asks first, a folder only takes the cursor (the chevron opens it).
    pub fn files_tree_select(&mut self, path: &str, tx: &mut Tx) {
        let Some(space) = self.files_front().map(str::to_owned) else { return };
        let Some(pane) = self.files.panes.get_mut(&space) else { return };
        pane.focus = Focus::Tree;
        let Some(node) = pane.tree.model.get(path) else { return };
        if node.dir {
            return;
        }
        if let Some(why) = node.data.as_ref().and_then(|m| m.special) {
            self.toast("Not opened", format!("This is {why}, not a file."), false, None);
            return;
        }
        let broken = node.data.as_ref().and_then(|m| m.link.as_ref()).is_some_and(|l| l.broken);
        if broken {
            self.toast("Not opened", "This link points at nothing.", false, None);
            return;
        }
        let link_dir = node.data.as_ref().and_then(|m| m.link.as_ref()).is_some_and(|l| l.dir);
        if link_dir {
            self.toast("Not opened", "A link to a folder is not followed.", false, None);
            return;
        }
        if let Err(why) = self.files_open_path(&space, path, None, false, false, tx) {
            self.toast("Files", why, false, None);
        }
        // A press of a row keeps the keys in the tree: j and k go on browsing.
        if let Some(pane) = self.files.panes.get_mut(&space) {
            pane.focus = Focus::Tree;
        }
        tx.focus(super::tree::KEY, true);
    }

    /// A double press (or Return on a leaf): the file is opened and kept.
    pub fn files_tree_open(&mut self, path: &str, tx: &mut Tx) {
        let Some(space) = self.files_front().map(str::to_owned) else { return };
        if self.files.panes.get(&space).and_then(|p| p.tree.model.get(path)).is_some_and(|n| n.dir) {
            return;
        }
        if let Err(why) = self.files_open_path(&space, path, None, true, false, tx) {
            self.toast("Files", why, false, None);
        }
    }

    /// A folder was opened or closed by a press of its chevron or a key.
    pub fn files_tree_toggled(&mut self, path: &str, open: bool, tx: &mut Tx) {
        let Some(space) = self.files_front().map(str::to_owned) else { return };
        let Some(pane) = self.files.panes.get_mut(&space) else { return };
        if pane.tree.filtering() {
            return;
        }
        pane.tree.set_open(path, open);
        if open {
            self.files_ensure_dir(&space, path, tx);
        }
        if let Some(pane) = self.files.panes.get_mut(&space) {
            pane.tree.rebuild();
        }
        self.files_remember(&space);
    }

    /// The filter's text changed: the tree narrows (and the index is read, the first time).
    pub fn files_filter_changed(&mut self, space: &str, tx: &mut Tx) {
        let Some(pane) = self.files.panes.get_mut(space) else { return };
        pane.tree.query = pane.filter.text.clone();
        let filtering = pane.tree.filtering();
        pane.tree.rebuild();
        if filtering {
            self.files_ensure_index(space, tx);
        }
    }

    /// Escape in the filter, or its clear button: the filter is empty and the keys are the tree's.
    pub fn files_filter_clear(&mut self, space: &str, tx: &mut Tx) {
        if let Some(pane) = self.files.panes.get_mut(space) {
            pane.filter = rune::TextEdit::new("");
            pane.tree.query.clear();
            pane.tree.rebuild();
        }
        tx.focus(super::tree::KEY, true);
    }

    /// "Expand all": every folder known is open, the ones not read are read (a few hundred, at most).
    pub fn files_expand_all(&mut self, space: &str, tx: &mut Tx) {
        let Some(pane) = self.files.panes.get_mut(space) else { return };
        let need = pane.tree.expand_all();
        let capped = need.len() >= super::tree::EXPAND_FOLDERS;
        for dir in need {
            self.files_ensure_dir(space, &dir, tx);
        }
        if capped {
            self.toast("Expand all", format!("Opened the first {} folders; the rest stay closed.", super::tree::EXPAND_FOLDERS), false, None);
        }
        self.files_remember(space);
    }

    pub fn files_collapse_all(&mut self, space: &str, _tx: &mut Tx) {
        if let Some(pane) = self.files.panes.get_mut(space) {
            pane.tree.collapse_all();
        }
        self.files_remember(space);
    }

    /// The funnel's switches: ignored files and hidden files shown or not (the settings; every pane is read again).
    pub fn files_set_shown(&mut self, _space: &str, ignored: Option<bool>, hidden: Option<bool>, tx: &mut Tx) {
        if let Some(v) = ignored {
            self.settings.files_show_ignored = v;
        }
        if let Some(v) = hidden {
            self.settings.files_show_hidden = v;
        }
        self.settings_changed();
        self.files_apply_settings(tx);
    }

    /// The settings that decide what the tree lists changed: every pane lists its folders again.
    pub fn files_apply_settings(&mut self, tx: &mut Tx) {
        let (ignored, hidden) = (self.settings.files_show_ignored, self.settings.files_show_hidden);
        let spaces: Vec<String> = self.files.panes.keys().cloned().collect();
        for space in spaces {
            let Some(pane) = self.files.panes.get_mut(&space) else { continue };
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
                self.files_ensure_dir(&space, &rel, tx);
            }
            self.files_ensure_dir(&space, "", tx);
        }
    }
}
