//! The repository search (`space g`, the command `change.grep`, `Panel::Grep`) of the Changes view: a Large dialog (`dialog`, 680 wide, at most the window less
//! 64 high) with the search field pinned under its title (a 36 pt field on `layer2` with 6 pt corners, OpenCode's `popover::search_field` in it), the status line under
//! the field (muted 12; danger where the search failed; the `caveat-grep` mark where git stopped at its limit), and the results as rows of 32: a file's head (the grey badge,
//! its folder muted and its name in the medium weight, the count of its hits muted) and, under it, each hit with its line number (the code's face, 12, muted, right
//! aligned to the widest) and the matched line (the code's face, 12). The lit row is `row_active`. The footer is one ghost button, Close.
//!
//! What was typed, what Enter does (it searches, then opens the lit hit), the arrows and `ctrl-n` / `ctrl-p`, and what a press on a hit does are the panel's
//! (`Rundr::change_grep_key`, `change_grep_edited`, `change_grep_open`): only the drawing is new. The rows keep their keys `ids::grep_row_key(at)`.

use rundr_ui::caveat;
use rundr_change::files::GrepRow;
use rundr_change::ids::{self, GREP_INPUT};
use super::ChangeView;
use rundr_ui::dialog::{self, Spec, cancel};
use crate::state::Rundr;
use opencode_ui::dialog::DialogSize;
use opencode_ui::palette::{Pal, kit};
use opencode_ui::popover::{self, SLOT};
use opencode_ui::style::{UI_MED, UI_SMALL};
use rune::{Color, El, KeyEvent, TextStyle, Tx, col, icon, row, text};
use rune_theme_opencode::icons as ic;

/// A hit's line number and its text: the code's face at 12.
const CODE: TextStyle = TextStyle::new(12.0, 440.0).mono().lh(16.0);
/// The widths of the code's characters at 12: what a number column is counted in.
const ADVANCE: f32 = 7.2;
const ROW_H: f32 = 32.0;
/// A row's padding at each side, and the gap between its slots.
const PAD: f32 = 8.0;
const GAP: f32 = 8.0;

/// The dialog, over Review.
pub fn dialog(s: &Rundr, v: &ChangeView, p: &'static Pal, layer: &mut Vec<El>) {
    let g = &v.browse.grep;
    let nk = kit(p);
    let field = row()
        .key("grep-input-row")
        .w_full()
        .h(36.0)
        .px(8.0)
        .gap(6.0)
        .center_y().radius(rundr_ui::tokens::radius::CONTROL)
        .fill(p.layer2)
        .child(icon(&ic::MAGNIFYING_GLASS, SLOT).color(p.icon_muted).key("grep-glass").a11y_hidden())
        .child(
            popover::search_field(p, GREP_INPUT, &s.changes.grep_edit, "Search the repository\u{2026}  (re: for a regular expression)")
                .label("Search the repository")
                .on_edit(|s: &mut Rundr| &mut s.changes.grep_edit)
                .on_input_change(|s: &mut Rundr, _tx: &mut Tx| s.change_grep_edited())
                .on_input_key(|s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| s.change_grep_key(ev, tx)),
        );
    let ink = if g.error.is_some() { p.danger } else { p.muted };
    let cut = g.found.as_ref().filter(|f| f.truncated).map(|f| caveat::mark(nk, rundr_change::caveat::KEY_GREP, rundr_change::caveat::grep(f.matches.len())));
    let status = row()
        .key("grep-status")
        .w_full()
        .pt(8.0)
        .gap(6.0)
        .items_start()
        .child(text(g.status()).font(UI_SMALL.lh(16.0)).color(ink).wrap().grow(1.0).min_w(0.0).key("grep-status-text"))
        .children(cut);
    // The numbers are right aligned to the widest line number there is.
    let digits = g.found.as_ref().and_then(|f| f.matches.iter().map(|m| m.line).max()).map_or(1, |n| n.ilog10() + 1);
    let number_w = (digits as f32 * ADVANCE).ceil();
    let mut rows: Vec<El> = Vec::new();
    for (at, grouped) in g.rows().into_iter().enumerate() {
        match grouped {
            GrepRow::Head { path, count } => rows.push(head(p, at, &path, count)),
            GrepRow::Hit(n) => {
                let Some(hit) = g.hit(n) else { continue };
                rows.push(hit_row(p, at, n, n == g.active, &hit.path, hit.line, hit.text.trim(), number_w));
            }
        }
    }
    let spec = Spec::new("change-grep", "Search the repository", DialogSize::Large, Rundr::change_panel_close)
        .own_keys()
        .pinned(field)
        .pinned(status)
        .body(col().key("grep-list").w_full().pb(8.0).children(rows))
        .button(cancel(p, "grep-close", "Close", |s: &mut Rundr| s.change_panel_close()));
    layer.extend(dialog::layer(s, p, super::dialogs::window(s), spec));
}

/// A file's head: its grey badge, folder and name, and how many hits it has.
fn head(p: &Pal, at: usize, path: &str, count: usize) -> El {
    let (dir, name) = path.rsplit_once('/').map_or(("", path), |(d, n)| (&path[..d.len() + 1], n));
    row()
        .key(ids::grep_row_key(at))
        .w_full()
        .h(ROW_H)
        .px(PAD)
        .gap(GAP)
        .center_y()
        .label(format!("{path}, {count} {}", if count == 1 { "match" } else { "matches" }))
        .child(rundr_ui::icons::badge(path, SLOT, p.icon_muted).key("file-icon").a11y_hidden())
        .child(
            row()
                .key("path")
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(0.0)
                .center_y()
                .children((!dir.is_empty()).then(|| text(dir.to_owned()).key("dir").font(opencode_ui::style::UI).color(p.muted).shrink().min_w(0.0).truncate_head()))
                .child(text(name.to_owned()).key("name").font(UI_MED).color(p.text).single_line()),
        )
        .child(text(count.to_string()).key("count").font(UI_SMALL.lh(16.0)).color(p.muted).single_line())
}

/// One hit: the line number, and the line that matched, in the code's face. The lit row is the one the keys are on; a press opens it in the whole-file buffer.
#[allow(clippy::too_many_arguments)]
fn hit_row(p: &Pal, at: usize, n: usize, lit: bool, path: &str, line: u32, shown: &str, number_w: f32) -> El {
    row()
        .key(ids::grep_row_key(at))
        .w_full()
        .h(ROW_H)
        .pl(PAD + SLOT + GAP)
        .pr(PAD)
        .gap(GAP)
        .center_y().radius(rundr_ui::tokens::radius::CONTROL)
        .fill(if lit { p.row_active } else { Color::TRANSPARENT })
        .hover(p.row_active)
        .press(p.pressed)
        .role("button")
        .label(format!("{path} line {line}: {shown}"))
        .child(row().key("line-col").w(number_w).justify_end().child(text(line.to_string()).font(CODE).color(p.muted).single_line().key("line")))
        .child(text(shown.to_owned()).font(CODE).color(p.text).truncate().min_w(0.0).grow(1.0).key("text"))
        .on_press_tx(move |s: &mut Rundr, tx: &mut Tx| s.change_grep_open(n, tx))
}
