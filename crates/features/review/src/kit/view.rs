//! The kit's `DiffView` over the model's own `DiffState`, with rundr's file header, the cursor on a bar, the seen line's bar and the cards under lines on it.

use super::{gaps, look::diff_look};
use crate::cards;
use crate::cursor::CursorActs;
use crate::diff::DiffActs;
use crate::OpenSpot;
use crate::prelude::*;
use opencode_code_view::HEADER_H;
use opencode_ui::palette::{Pal, kit};
use rundr_change::codeview::DIFF_KEY;
use rundr_change::rows::Row;
use rundr_ui::tokens::ty;
use rune::{El, Tx, col, el, row, text};
use rune_kit::diff::{Annotation, DiffLabel, DiffRowKind, DiffRowMeta, DiffState, DiffView, FoldRow, Side};
use rune_kit::syntax::SyntaxTheme;
use std::collections::{HashMap, HashSet};

/// The kit's state of the view of `space`: the model's own diff; for a space with no view, one that is empty.
fn state<'a, H: ReviewHost>(s: &'a H, space: &str) -> &'a DiffState {
    s.view(space).map_or(&s.review().kit_none, |v| &v.body.diff)
}

fn state_mut<'a, H: ReviewHost>(s: &'a mut H, space: &str) -> &'a mut DiffState {
    if s.view(space).is_none() {
        return &mut s.review_mut().kit_none;
    }
    &mut s.view_mut(space).expect("the view is there: checked above").body.diff
}

/// The diff of the view of `space`, as the column of the code: the kit's view and the find bar floating over it.
pub fn column<H: ReviewHost>(s: &H, v: &CV<H>, space: &str, p: &'static Pal) -> El {
    let k = kit(p);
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
        move |s: &H, f: usize, _collapsed: bool| {
            let sp = sp.clone();
            // The chevron, the model's fold and the kit's `collapsed` are one fact (`body.diff`); the press folds through the model, which moves its cursor to the header and flips it.
            crate::diff::file_header(s, &sp.clone(), p, f, false).on_press(move |s: &mut H, tx: &mut Tx| {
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
    // The cards under lines (a note, a thread, the composer): the kit's annotation rows, at the width of the gutter of their file.
    let doc = v.views.review().kit.as_deref();
    let files: HashSet<usize> = doc.map(|d| d.cards.iter().map(|(f, _)| *f).collect()).unwrap_or_default();
    let gutters: HashMap<usize, f32> = files.into_iter().map(|f| (f, dv.annotation_gutter_w(state(s, space), f))).collect();
    if !gutters.is_empty() {
        let sp = sp.clone();
        dv = dv.annotation(move |s: &H, a: &Annotation| {
            let Some(v) = s.view(&sp) else { return el() };
            let Some(&(f, at)) = a.id.parse::<usize>().ok().and_then(|id| v.views.review().kit.as_deref().and_then(|d| d.cards.get(id))) else { return el() };
            let gutter = gutters.get(&f).copied().unwrap_or(0.0);
            row().key(format!("kit-card-{}", a.id)).w_full().pl(gutter + 12.0).pr(12.0).py(6.0).items_stretch().child(cards::card(s, v, p, at))
        });
    }
    // What the kit has no place for: the cursor on a separator (the kit marks a line only), and the dimmer bar of a line that was seen.
    dv = dv.decorate_row({
        let sp = sp.clone();
        move |s: &H, meta: DiffRowMeta, row_el: El| {
            let Some(v) = s.view(&sp) else { return row_el };
            match meta.kind {
                DiffRowKind::Line => {
                    let Some(doc) = v.views.review().kit.as_deref() else { return row_el };
                    let seen = meta.old_line.is_some_and(|n| doc.seen.contains(&(meta.file, Side::Old, n))) || meta.new_line.is_some_and(|n| doc.seen.contains(&(meta.file, Side::New, n)));
                    // The bar of a changed line is 3 pt wide (the kit's `BAR`); a seen line's is the same colour at 40 %, as the vendored viewer drew it.
                    if seen { row_el.child(el().key("seen").absolute(0.0, 0.0).w(3.0).h_full().fill(p.code_bg.alpha(0.6)).a11y_hidden()) } else { row_el }
                }
                DiffRowKind::Gap(gap) => {
                    // The signature git found above the hunk below, at the right end of the separator (the kit's `LineInfo` row has no place for it).
                    let row_el = match v.fold_section(meta.file, gap) {
                        Some(sig) => row_el.child(row().key("signature").absolute(0.0, 0.0).w_full().h_full().justify_end().items_center().pr(16.0).inert().a11y_hidden().child(text(sig).font(ty::SMALL).color(p.faint).single_line().truncate_fade())),
                        None => row_el,
                    };
                    if v.row(v.nav.cursor) == Some(Row::Bar { f: meta.file as u32, gap: gap as u32 }) { row_el.child(el().key("cursor").absolute(0.0, 0.0).w(2.0).h_full().fill(p.accent).a11y_hidden()) } else { row_el }
                }
                _ => row_el,
            }
        }
    });
    let content = dv.build(s, k);
    // The syntax colours the build asked for go to the worker, whose answer is the one redraw for them.
    if let Some(doc) = doc {
        doc.hl.dispatch(s, space, state(s, space).files());
    }
    let find = crate::find::bar(s, v, space, p);
    // A right-click on the code opens "Open in" for the file and line it is on (a file's header has its own, for its file).
    col().key("chg-diff-col").w_full().grow(1.0).min_w(0.0).min_h(0.0).child(opencode_code_view::find_bar::over(content, find)).on_secondary_press(|s: &mut H, press, tx: &mut Tx| s.open_in_menu(OpenSpot::Pointer, [press.x, press.y], tx))
}
