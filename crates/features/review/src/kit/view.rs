//! The kit's `DiffView` over the model's own `DiffState`, with rundr's file header, the cursor on a bar, the seen line's bar and the cards under lines on it.

use super::{drawn, drawn_mut, gaps, quiet, stamp};
use rundr_ui::kitdiff::diff_look;
use crate::cursor::CursorActs;
use crate::diff::DiffActs;
use crate::OpenSpot;
use crate::prelude::*;
use opencode_code_view::HEADER_H;
use opencode_ui::palette::{Pal, kit};
use rundr_change::codeview::DIFF_KEY;
use rundr_ui::tokens::ty;
use rune::memo::memo;
use rune::{El, Tx, col};
use rune_kit::diff::{DiffLabel, DiffState, DiffView, FoldRow};
use rune_kit::syntax::SyntaxTheme;

/// The kit's state of the view of `space`: the model's own diff; for a space with no view, one that is empty.
fn state<'a, H: ReviewHost>(s: &'a H, space: &str) -> &'a DiffState {
    s.view(space).map_or(&s.review().kit_none, |v| drawn(v))
}

/// The kit's handlers write its state through this and nothing else; each time is counted ([`super::stamp`]).
fn state_mut<'a, H: ReviewHost>(s: &'a mut H, space: &str) -> &'a mut DiffState {
    if s.view(space).is_none() {
        return &mut s.review_mut().kit_none;
    }
    let v = s.view_mut(space).expect("the view is there: checked above");
    v.views.review_mut().kit.writes += 1;
    drawn_mut(v)
}

/// The diff of the view of `space`, as the column of the code: the kit's view and the find bar floating over it. The view is built again only when an input of [`stamp`] changed (typing in the tree's
/// filter changes none of them), and in a state the stamp cannot name (cards under lines, the find's marks) at every build.
pub fn column<H: ReviewHost>(s: &H, v: &CV<H>, space: &str, p: &'static Pal) -> El {
    let content = match stamp::of(v, p) {
        Some(inputs) => memo(DIFF_KEY, inputs, || kit_view(s, v, space, p)),
        None => kit_view(s, v, space, p),
    };
    // The syntax colours the build asked for go to the worker, whose answer is the one redraw for them.
    if let Some(hl) = &v.views.review().kit.hl {
        hl.dispatch(s, state(s, space).files());
    }
    let find = crate::find::bar(s, v, space, p);
    // A right-click on the code opens "Open in" for the file and line it is on (a file's header has its own, for its file).
    col().key("chg-diff-col").w_full().grow(1.0).min_h(0.0).min_w(0.0).child(opencode_code_view::find_bar::over(content, find)).on_secondary_press(|s: &mut H, press, tx: &mut Tx| s.open_in_menu(OpenSpot::Pointer, [press.x, press.y], tx))
}

/// The kit's view of `space`, keyed `DIFF_KEY`.
fn kit_view<H: ReviewHost>(s: &H, v: &CV<H>, space: &str, p: &'static Pal) -> El {
    let quiet = rundr_ui::kitdiff::marks::without_outline(kit(p));
    let k = &*quiet;
    let sp = space.to_owned();
    let (sg, sm) = (sp.clone(), sp.clone());
    let mut dv = DiffView::new(move |s: &H| state(s, &sg), move |s: &mut H| state_mut(s, &sm))
        .key(DIFF_KEY)
        .look(diff_look(p, k))
        .syntax_theme(p.syntax.syntax(SyntaxTheme::from_kit(k), p.diff_add, p.diff_del))
        .code_font(ty::CODE_ROW)
        .fold_row(FoldRow::LineInfo)
        .header_height(HEADER_H)
        .labels(|label| match label {
            // The person's word (patch 0023), not OpenCode's "unmodified".
            DiffLabel::UnmodifiedLines(1) => Some("1 unchanged line".to_owned()),
            DiffLabel::UnmodifiedLines(n) => Some(format!("{n} unchanged lines")),
            _ => None,
        })
        .scroll_bar_styled(opencode_code_view::scroll_bar(p));
    dv = super::find::marks(dv, v, space);
    dv = dv.file_header({
        let sp = sp.clone();
        move |s: &H, f: usize, collapsed: bool| {
            let sp = sp.clone();
            let f = quiet::model_of(s, &sp, f);
            // The chevron, the model's fold and the kit's `collapsed` are one fact (`body.diff`); the press folds through the model, which moves its cursor to the header and flips it.
            // The kit names the header's list entry (a heading with the path and counts); this is the control inside it: a button, `Expand file` or `Collapse file`.
            crate::diff::file_header(s, &sp.clone(), p, f).role("button").label(if collapsed { "Expand file" } else { "Collapse file" }).expanded(!collapsed).on_press(move |s: &mut H, tx: &mut Tx| {
                if s.views_map().contains_key(&sp) {
                    s.change_fold(f, tx);
                }
            })
        }
    });
    dv = dv.on_visible_rows({
        let sp = sp.clone();
        move |s: &mut H, rows: std::ops::Range<usize>| s.rows_visible(&sp, rows)
    });
    dv = dv.on_fetch_text({
        let sp = sp.clone();
        move |s: &mut H, f: usize, tx: &mut Tx| gaps::fetch(s, &sp, f, tx)
    });
    dv = super::notes::wire(dv, v, space, p);
    dv = quiet::note(dv, s, space, p);
    dv.build(s, k)
}
