//! The whole-file buffer (what Enter in the file jump or a result of the repository search opens, `ChangeView.buffer`) in the Changes view: in place of the diff, the
//! file at the head of the change in `opencode_code_view::CodeViewer` over a [`CodeDocState`] that lives in [`super::State`] (24 pt rows, one number column, the
//! syntax colours, wrapped as `settings.change_next_wrap` says). The lines this change added carry the diff's tint, its green number and its 2 pt bar, and the model's
//! cursor line is marked as the diff marks its cursor (the hover fill and a 2 pt accent bar) and scrolled to when it moves.
//!
//! Above it a head of 32: the file's grey badge, its folder (muted) and name (medium), how many lines it has, the caveat mark where only the start of a long file is
//! shown, and at the right a ghost "Back to the diff" (`q` and Escape do the same). The keys are the model's (`change_buffer_act`: `j` `k` `gg` `G` `ctrl-d` `ctrl-u`,
//! `]c` and `[c` between the runs of added lines, Enter on an added line jumps to it in the diff, `q`); `/` is the code view's own find over the file (`find`).

use rundr_ui::caveat;
use super::ChangeView;
use rundr_ui::buttons::ghost_button;
use crate::state::Rundr;
use opencode_code_view::file::{CodeDocState, CodeViewer};
use opencode_ui::palette::{Pal, kit};
use opencode_ui::style::{UI, UI_SMALL};
use rune::{El, Tx, col, icon, row, text};
use rune_theme_opencode::tree_icons;

/// The key of the code view's root: its scroll area is `chg-file-scroll`, a line `cl<n>` (from 1).
pub const FILE_KEY: &str = "chg-file";
pub const SCROLL_KEY: &str = "chg-file-scroll";
/// The head's height.
pub const HEAD_H: f32 = 32.0;
/// Rows that stay in view between the cursor and the edge it is scrolled towards.
const MARGIN: u32 = 3;

const NAME: rune::TextStyle = rune::TextStyle::new(13.0, 530.0).lh(16.0).tracking(-0.04);

fn doc<'a>(s: &'a Rundr, space: &str) -> &'a CodeDocState {
    s.changes.get(space).map_or(&s.changes.file_jump.none, |v| &v.views.code.file)
}

fn doc_mut<'a>(s: &'a mut Rundr, space: &str) -> &'a mut CodeDocState {
    match s.changes.views.get_mut(space) {
        Some(v) => &mut v.views.code.file,
        None => &mut s.changes.file_jump.none,
    }
}

/// The buffer as the diff's column: the head, then the code view with the find bar floating over it.
pub fn column(s: &Rundr, v: &ChangeView, space: &str, p: &'static Pal) -> El {
    let sp = space.to_owned();
    let viewer = CodeViewer::<Rundr>::new(
        FILE_KEY,
        {
            let sp = sp.clone();
            move |s: &Rundr| doc(s, &sp)
        },
        move |s: &mut Rundr| doc_mut(s, &sp),
    );
    // Where the scroll area is (asked of the layout while the view is built, which is how the layout knows to keep it): what the keys count a page in.
    if let Some(r) = rune::memo::layout(SCROLL_KEY) {
        v.nav.scroll_box.set([r[2], r[3]]);
    }
    let content = viewer.build(s, p);
    let find = super::find::bar(s, v, space, p);
    // A right-click on the file opens "Open in" for the line it is on.
    col().key("chg-file-col").w_full().grow(1.0).min_w(0.0).min_h(0.0).child(head(v, p)).child(rune::rule(0.5, p.border).w_full().key("buffer-rule").a11y_hidden()).child(opencode_code_view::find_bar::over(content, find)).on_secondary_press(|_: &mut Rundr, press, tx: &mut Tx| crate::hosts::open_in::at_pointer([press.x, press.y], tx))
}

/// The head: what is open, and the way back.
fn head(v: &ChangeView, p: &Pal) -> El {
    let Some(b) = v.browse.buffer.as_ref() else { return row() };
    let path = b.path.as_str();
    let (dir, name) = path.rsplit_once('/').map_or(("", path), |(d, n)| (&path[..d.len() + 1], n));
    let n = b.len();
    let lines = if n == 1 { "1 line".to_owned() } else { format!("{n} lines") };
    let mut title = row().key("path").shrink().min_w(0.0).center_y().gap(0.0);
    if !dir.is_empty() {
        title = title.child(text(dir.to_owned()).key("dir").font(UI).color(p.muted).shrink().min_w(0.0).truncate_head());
    }
    title = title.child(text(name.to_owned()).key("name").font(NAME).color(p.text).single_line());
    let back = ghost_button(p, "buffer-back", "Back to the diff").help("Back to the diff (q)").on_press_tx(|s: &mut Rundr, tx: &mut Tx| {
        s.change_peel(tx);
    });
    row()
        .key("buffer-head")
        .role("group")
        .label(format!("{path}, {lines}"))
        .w_full()
        .h(HEAD_H)
        .pl(16.0)
        .pr(12.0)
        .gap(8.0)
        .center_y()
        .fill(p.bg_base)
        .child(icon(tree_icons::file(path).icon(), 16.0).key("file-icon").color(p.icon_muted).a11y_hidden())
        .child(title)
        .child(text(lines).key("buffer-said").font(UI_SMALL.lh(16.0)).color(p.muted).single_line())
        .children(b.truncated.then(|| caveat::mark(kit(p), rundr_change::caveat::KEY_BUFFER, rundr_change::caveat::buffer())))
        .child(row().key("space").grow(1.0).min_w(0.0).a11y_hidden())
        .child(back)
}
impl Rundr {
    /// The cursor's line of the open buffer is scrolled to once the code view is on the screen to be scrolled (it is built a frame after the buffer opens).
    pub fn buffer_follow(&mut self, space: &str, tx: &mut Tx) {
        let Some(v) = self.changes.get_mut(space) else { return };
        if v.browse.buffer.is_none() || v.nav.scroll_box.get()[1] <= 0.0 {
            return;
        }
        if let Some(line) = v.views.code.file_reveal.take() {
            v.views.code.file.reveal_line(line, tx);
        }
    }
}

/// The methods of the view the window keeps (they scroll it or touch the state only it has); the model's are `rundr_change::Change`'s.
pub trait BufferExt {
    /// Brings the code view's document up to date with the open buffer: a new buffer's text and its added lines, the wrapping, the cursor's line (which is then
    /// scrolled to: see [`Rundr::buffer_follow`]) and what the model's keys need of the viewport (how many rows are in view). True when something it draws changed.
    fn sync_buffer(&mut self) -> bool;
}

impl BufferExt for ChangeView {
    /// Brings the code view's document up to date with the open buffer: a new buffer's text and its added lines, the wrapping, the cursor's line (which is then
    /// scrolled to: see [`Rundr::buffer_follow`]) and what the model's keys need of the viewport (how many rows are in view). True when something it draws changed.
    fn sync_buffer(&mut self) -> bool {
        let Some(b) = &self.browse.buffer else {
            // A closed buffer lets go of its text.
            if self.views.code.file_serial != 0 {
                self.views.code.file = CodeDocState::default();
                (self.views.code.file_serial, self.views.code.file_reveal) = (0, None);
            }
            return false;
        };
        let mut changed = false;
        if self.views.code.file_serial != b.serial {
            let mut doc = CodeDocState::new(b.path.clone(), "");
            doc.set_text(b.text());
            doc.set_added(b.added());
            self.views.code.file = doc;
            self.views.code.file_serial = b.serial;
            self.views.code.file_reveal = None;
            changed = true;
        }
        self.views.code.file.set_wrap(self.body.wrap);
        let line = self.nav.cursor as u32 + 1;
        let before = self.views.code.file.mark();
        if self.views.code.file.set_mark(Some(line)) {
            // Towards where it went, with a margin: below the cursor when it moved down (or just arrived), above it when it moved up.
            self.views.code.file_reveal = Some(if before.is_none_or(|b| line >= b) { line + MARGIN } else { line.saturating_sub(MARGIN).max(1) });
            changed = true;
        }
        // What the keys count a page in: the rows the scroll area has room for.
        let h = self.nav.scroll_box.get()[1];
        if h > 0.0 {
            let rows = ((h / opencode_code_view::LINE_H).floor() as usize).max(2);
            if self.nav.visible.len() != rows {
                self.nav.visible = 0..rows;
            }
        }
        changed
    }
}
